#!/usr/bin/env python3
"""Packages quantized OpenAI GPT-2 Small (124M) directly inside a 100% pure,
zero-FFI UPLC 1.1.0 FLAT program (`gpt2_pure.flat`) exposing `(lam prompt ...)`.

Prerequisites: `gpt2_q8.bin` (generated once by `scripts/prepare_gpt2.py`).

Usage:
  uv run --offline --with numpy scripts/build_pure_gpt2.py
  ./target/release/uplcrane eval gpt2_pure.flat --engine fast --unbudgeted --apply-string "In a shocking finding, scientists discovered a herd of unicorns living in a remote" -v
"""

from __future__ import annotations

import struct
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Union

import numpy as np

D_MODEL = 768
N_LAYERS = 12
N_HEADS = 12
H_DIM = 64
D_FF = 3072
VOCAB_SIZE = 50257
T_MAX = 256
GEN_TOKS = 16
Q12 = 4096
Q24 = 16777216


# --- AST & Direct FLAT Encoder ---
@dataclass(frozen=True)
class Var:
    name: str


@dataclass(frozen=True)
class ConInt:
    val: int


@dataclass(frozen=True)
class ConBool:
    val: bool


@dataclass(frozen=True)
class ConBytes:
    val: bytes | bytearray | memoryview


@dataclass(frozen=True)
class ConEmptyIntList:
    pass


@dataclass(frozen=True)
class BuiltinNode:
    tag: int


@dataclass(frozen=True)
class Force:
    expr: "Node"


@dataclass(frozen=True)
class Delay:
    expr: "Node"


@dataclass(frozen=True)
class Lam:
    param: str
    body: "Node"


@dataclass(frozen=True)
class App:
    fn: "Node"
    arg: "Node"


@dataclass(frozen=True)
class ConstrNode:
    tag: int
    fields: tuple["Node", ...]


@dataclass(frozen=True)
class CaseNode:
    scrut: "Node"
    branches: tuple["Node", ...]


@dataclass(frozen=True)
class ErrorNode:
    pass


Node = Union[
    Var,
    ConInt,
    ConBool,
    ConBytes,
    ConEmptyIntList,
    BuiltinNode,
    Force,
    Delay,
    Lam,
    App,
    ConstrNode,
    CaseNode,
    ErrorNode,
]

# Exact flat tags matching src/ast.rs
BI_TAGS = {
    "addInteger": 0,
    "subtractInteger": 1,
    "multiplyInteger": 2,
    "quotientInteger": 4,
    "equalsInteger": 7,
    "lessThanInteger": 8,
    "lessThanEqualsInteger": 9,
    "appendByteString": 10,
    "consByteString": 11,
    "lengthOfByteString": 13,
    "indexByteString": 14,
    "encodeUtf8": 24,
    "decodeUtf8": 25,
    "ifThenElse": 26,
    "mkCons": 32,
    "listToArray": 90,
    "indexArray": 91,
}


def v(n: str) -> Node:
    return Var(n)


def ci(n: int) -> Node:
    return ConInt(n)


def cb(b: bool) -> Node:
    return ConBool(b)


def cbs(b: bytes | bytearray | memoryview) -> Node:
    return ConBytes(b)


def bi(name: str) -> Node:
    return BuiltinNode(BI_TAGS[name])


def lam(p: str, body: Node) -> Node:
    return Lam(p, body)


def lams(ps: list[str], body: Node) -> Node:
    c = body
    for p in reversed(ps):
        c = lam(p, c)
    return c


def app(f: Node, a: Node) -> Node:
    return App(f, a)


def apps(f: Node, *args: Node) -> Node:
    c = f
    for a in args:
        c = App(c, a)
    return c


def let(name: str, rhs: Node, body: Node) -> Node:
    return App(lam(name, body), rhs)


def let_many(bs: list[tuple[str, Node]], body: Node) -> Node:
    c = body
    for name, rhs in reversed(bs):
        c = let(name, rhs, c)
    return c


def constr(tag: int, *fs: Node) -> Node:
    return ConstrNode(tag, fs)


def case(s: Node, *bs: Node) -> Node:
    return CaseNode(s, bs)


def if_(cond: Node, t: Node, e: Node) -> Node:
    return Force(apps(Force(bi("ifThenElse")), cond, Delay(t), Delay(e)))


def add(a: Node, b: Node) -> Node:
    return apps(bi("addInteger"), a, b)


def sub(a: Node, b: Node) -> Node:
    return apps(bi("subtractInteger"), a, b)


def mul(a: Node, b: Node) -> Node:
    return apps(bi("multiplyInteger"), a, b)


def quot(a: Node, b: Node) -> Node:
    return apps(bi("quotientInteger"), a, b)


def eq(a: Node, b: Node) -> Node:
    return apps(bi("equalsInteger"), a, b)


def lt(a: Node, b: Node) -> Node:
    return apps(bi("lessThanInteger"), a, b)


def le(a: Node, b: Node) -> Node:
    return apps(bi("lessThanEqualsInteger"), a, b)


def and_(a: Node, b: Node) -> Node:
    return if_(a, b, cb(False))


def or_(a: Node, b: Node) -> Node:
    return if_(a, cb(True), b)


def idx_bs(off_expr: Node) -> Node:
    return apps(bi("indexByteString"), v("modelBS"), off_expr)


def w_i8(off_expr: Node) -> Node:
    return sub(idx_bs(off_expr), ci(128))


def mk_cons(hd: Node, tl: Node) -> Node:
    return apps(Force(bi("mkCons")), hd, tl)


def to_arr(xs: Node) -> Node:
    return app(Force(bi("listToArray")), xs)


def arr_idx(arr: Node, i: Node) -> Node:
    return apps(Force(bi("indexArray")), arr, i)


def clamp_range(expr: Node, lo: int, hi: int, tmp: str) -> Node:
    return let(tmp, expr, if_(lt(v(tmp), ci(lo)), ci(lo), if_(lt(ci(hi), v(tmp)), ci(hi), v(tmp))))


def z_comb() -> Node:
    inner = lam("x", app(v("f"), lam("v", apps(v("x"), v("x"), v("v")))))
    return lam("f", app(inner, inner))


def z_loop(self_name: str, params: list[str], body: Node, init_args: list[Node]) -> Node:
    assert 1 <= len(params) <= 6
    assert len(params) == len(init_args)
    return apps(app(v("z"), lam(self_name, lams(params, body))), *init_args)


NIL = constr(0)


def cons(h: Node, t: Node) -> Node:
    return constr(1, h, t)


def pair(a: Node, b: Node) -> Node:
    return constr(0, a, b)


# --- Vectorized Fast FLAT BitWriter (matches src/flat.rs 100%) ---
class FlatWriter:
    def __init__(self) -> None:
        self.chunks: list[bytes] = []
        self.buf = bytearray()
        self.cur = 0
        self.used = 0

    def _flush_byte(self) -> None:
        self.buf.append(self.cur)
        self.cur = 0
        self.used = 0

    def bit(self, b: bool) -> None:
        self.cur = (self.cur << 1) | (1 if b else 0)
        self.used += 1
        if self.used == 8:
            self._flush_byte()

    def bits(self, val: int, n: int) -> None:
        for i in range(n - 1, -1, -1):
            self.bit(((val >> i) & 1) != 0)

    def u8(self, b: int) -> None:
        self.bits(b, 8)

    def filler(self) -> None:
        zeros = 7 - self.used
        for _ in range(zeros):
            self.bit(False)
        self.bit(True)

    def varuint(self, val: int) -> None:
        while True:
            b = val & 0x7F
            val >>= 7
            if val != 0:
                b |= 0x80
            self.u8(b)
            if val == 0:
                break

    def zigzag_int(self, n: int) -> None:
        u = (n << 1) if n >= 0 else (((-n) << 1) - 1)
        self.varuint(u)

    def raw_bytes(self, data: bytes | bytearray | memoryview) -> None:
        self.filler()
        if self.buf:
            self.chunks.append(bytes(self.buf))
            self.buf.clear()
        mv = memoryview(data)
        total = len(mv)
        if total < 4096:
            tmp = bytearray()
            for i in range(0, total, 255):
                c = mv[i : i + 255]
                tmp.append(len(c))
                tmp.extend(c)
            tmp.append(0)
            self.chunks.append(bytes(tmp))
        else:
            # Fast vectorized framing for 122 MiB blob using NumPy
            full = total // 255
            rem_len = total % 255
            arr = np.frombuffer(mv[: full * 255], dtype=np.uint8).reshape(full, 255)
            framed = np.empty((full, 256), dtype=np.uint8)
            framed[:, 0] = 255
            framed[:, 1:] = arr
            self.chunks.append(framed.tobytes())
            if rem_len > 0:
                tail = bytearray([rem_len])
                tail.extend(mv[full * 255 :])
                tail.append(0)
                self.chunks.append(bytes(tail))
            else:
                self.chunks.append(b"\x00")

    def finish(self) -> bytes:
        self.filler()
        if self.buf:
            self.chunks.append(bytes(self.buf))
            self.buf.clear()
        return b"".join(self.chunks)


def encode_flat_program(root: Node, version: tuple[int, int, int] = (1, 1, 0)) -> bytes:
    w = FlatWriter()
    w.varuint(version[0])
    w.varuint(version[1])
    w.varuint(version[2])

    # Explicit stack avoids Python recursion limit on deep let-chains
    def encode(node: Node, env: dict[str, list[int]], depth: int) -> None:
        stack: list[tuple[str, object]] = [("term", (node, depth))]
        while stack:
            kind, payload = stack.pop()
            if kind == "bit0":
                w.bit(False)
            elif kind == "bit1":
                w.bit(True)
            elif kind == "pop_lam":
                pname = payload  # type: ignore[assignment]
                env[pname].pop()
                if not env[pname]:
                    del env[pname]
            elif kind == "term":
                cur, d = payload  # type: ignore[misc]
                if isinstance(cur, Var):
                    w.bits(0, 4)
                    idx = d - env[cur.name][-1]
                    w.varuint(idx)
                elif isinstance(cur, Delay):
                    w.bits(1, 4)
                    stack.append(("term", (cur.expr, d)))
                elif isinstance(cur, Lam):
                    w.bits(2, 4)
                    env.setdefault(cur.param, []).append(d)
                    stack.append(("pop_lam", cur.param))
                    stack.append(("term", (cur.body, d + 1)))
                elif isinstance(cur, App):
                    w.bits(3, 4)
                    stack.append(("term", (cur.arg, d)))
                    stack.append(("term", (cur.fn, d)))
                elif isinstance(cur, ConInt):
                    w.bits(4, 4)
                    w.bit(True)
                    w.bits(0, 4)
                    w.bit(False)
                    w.zigzag_int(cur.val)
                elif isinstance(cur, ConBool):
                    w.bits(4, 4)
                    w.bit(True)
                    w.bits(4, 4)
                    w.bit(False)
                    w.bit(cur.val)
                elif isinstance(cur, ConBytes):
                    w.bits(4, 4)
                    w.bit(True)
                    w.bits(1, 4)
                    w.bit(False)
                    w.raw_bytes(cur.val)
                elif isinstance(cur, ConEmptyIntList):
                    w.bits(4, 4)
                    for t in (7, 5, 0):
                        w.bit(True)
                        w.bits(t, 4)
                    w.bit(False)
                    w.bit(False)
                elif isinstance(cur, Force):
                    w.bits(5, 4)
                    stack.append(("term", (cur.expr, d)))
                elif isinstance(cur, ErrorNode):
                    w.bits(6, 4)
                elif isinstance(cur, BuiltinNode):
                    w.bits(7, 4)
                    w.bits(cur.tag, 7)
                elif isinstance(cur, ConstrNode):
                    w.bits(8, 4)
                    w.varuint(cur.tag)
                    stack.append(("bit0", None))
                    for f in reversed(cur.fields):
                        stack.append(("term", (f, d)))
                        stack.append(("bit1", None))
                elif isinstance(cur, CaseNode):
                    w.bits(9, 4)
                    stack.append(("bit0", None))
                    for b in reversed(cur.branches):
                        stack.append(("term", (b, d)))
                        stack.append(("bit1", None))
                    stack.append(("term", (cur.scrut, d)))
                else:
                    raise TypeError(cur)

    encode(root, {}, 0)
    return w.finish()


# --- Pure-UPLC 124M GPT-2 Architecture ---
def build_pure_gpt2_ast(model_blob: bytes, hdr: tuple[int, ...]) -> Node:
    (
        off_wte,
        off_wte_s,
        off_wpe,
        off_lnf_w,
        off_lnf_b,
        off_tok_off,
        off_tok_len,
        off_tok_str,
        layers_base,
        layer_stride,
        *rest,
    ) = hdr
    rels = rest[:16]

    # Signed i32 little-endian read at byte offset `byteOff` inside `modelBS`
    rd32_body = let_many(
        [
            ("b0", idx_bs(v("rOff"))),
            ("b1", idx_bs(add(v("rOff"), ci(1)))),
            ("b2", idx_bs(add(v("rOff"), ci(2)))),
            ("b3", idx_bs(add(v("rOff"), ci(3)))),
            ("raw", add(v("b0"), add(mul(v("b1"), ci(256)), add(mul(v("b2"), ci(65536)), mul(v("b3"), ci(16777216)))))),
        ],
        if_(le(ci(2147483648), v("raw")), sub(v("raw"), ci(4294967296)), v("raw")),
    )

    isqrt_body = if_(
        le(v("qn"), ci(0)),
        ci(0),
        let(
            "g0",
            if_(lt(v("qn"), ci(16384)), ci(128), if_(lt(v("qn"), ci(262144)), ci(512), if_(lt(v("qn"), ci(4194304)), ci(2048), if_(lt(v("qn"), ci(67108864)), ci(8192), ci(32768))))),
            z_loop(
                "sqL",
                ["sx", "sprev"],
                let(
                    "nx",
                    quot(add(v("sx"), quot(v("qn"), v("sx"))), ci(2)),
                    if_(eq(v("nx"), v("sx")), v("nx"), if_(eq(v("nx"), v("sprev")), if_(lt(v("nx"), v("sx")), v("nx"), v("sx")), apps(v("sqL"), v("nx"), v("sx")))),
                ),
                [v("g0"), ci(-1)],
            ),
        ),
    )

    exp_q12_body = if_(
        le(v("ed"), ci(-45056)),
        ci(0),
        let_many(
            [
                ("ek", quot(sub(ci(0), v("ed")), ci(2839))),
                ("eraw", add(v("ed"), mul(v("ek"), ci(2839)))),
                ("et3", add(ci(4096), quot(v("eraw"), ci(4)))),
                ("et2", add(ci(4096), quot(mul(v("eraw"), v("et3")), ci(3 * 4096)))),
                ("et1", add(ci(4096), quot(mul(v("eraw"), v("et2")), ci(2 * 4096)))),
                ("et0", add(ci(4096), quot(mul(v("eraw"), v("et1")), ci(4096)))),
                ("ediv", z_loop("p2L", ["pk", "pa"], if_(le(v("pk"), ci(0)), v("pa"), apps(v("p2L"), sub(v("pk"), ci(1)), mul(v("pa"), ci(2)))), [v("ek"), ci(1)])),
            ],
            quot(v("et0"), v("ediv")),
        ),
    )

    gelu_q12_body = if_(
        le(v("gv"), ci(-16384)),
        ci(0),
        if_(
            le(ci(16384), v("gv")),
            v("gv"),
            let_many(
                [
                    ("gx2", quot(mul(v("gv"), v("gv")), ci(4096))),
                    ("gx3", quot(mul(v("gx2"), v("gv")), ci(4096))),
                    ("gin", add(v("gv"), quot(mul(ci(183), v("gx3")), ci(4096)))),
                    ("gu", quot(mul(ci(3268), v("gin")), ci(4096))),
                    (
                        "gth",
                        if_(
                            le(v("gu"), ci(-12288)),
                            ci(-4096),
                            if_(
                                le(ci(12288), v("gu")),
                                ci(4096),
                                let("gu2", quot(mul(v("gu"), v("gu")), ci(4096)), clamp_range(quot(mul(v("gu"), add(ci(110592), v("gu2"))), add(ci(110592), mul(ci(9), v("gu2")))), -4096, 4096, "gtc")),
                            ),
                        ),
                    ),
                ],
                quot(mul(v("gv"), add(ci(4096), v("gth"))), ci(8192)),
            ),
        ),
    )

    # 4x-unrolled dot product between biased-i8 weight slice (at byteOff) and (array integer)
    def unrolled_dot4_arr(w_off_expr: Node, x_arr_expr: Node, dim: int | Node, loop_name: str) -> Node:
        dim_node = ci(dim) if isinstance(dim, int) else dim
        return z_loop(
            loop_name,
            ["c", "acc"],
            if_(
                le(dim_node, v("c")),
                v("acc"),
                let_many(
                    [
                        ("c1", add(v("c"), ci(1))),
                        ("c2", add(v("c"), ci(2))),
                        ("c3", add(v("c"), ci(3))),
                        ("w0", sub(idx_bs(add(w_off_expr, v("c"))), ci(128))),
                        ("w1", sub(idx_bs(add(w_off_expr, v("c1"))), ci(128))),
                        ("w2", sub(idx_bs(add(w_off_expr, v("c2"))), ci(128))),
                        ("w3", sub(idx_bs(add(w_off_expr, v("c3"))), ci(128))),
                        ("d4", add(add(mul(v("w0"), arr_idx(x_arr_expr, v("c"))), mul(v("w1"), arr_idx(x_arr_expr, v("c1")))), add(mul(v("w2"), arr_idx(x_arr_expr, v("c2"))), mul(v("w3"), arr_idx(x_arr_expr, v("c3")))))),
                    ],
                    apps(v(loop_name), add(v("c"), ci(4)), add(v("acc"), v("d4"))),
                ),
            ),
            [ci(0), ci(0)],
        )

    # Pure LayerNorm(xArr, wByteOff, bByteOff) -> Array Integer(768)
    layernorm_body = let_many(
        [
            (
                "lnSum",
                z_loop("ln1L", ["i", "acc"], if_(le(ci(D_MODEL), v("i")), v("acc"), apps(v("ln1L"), add(v("i"), ci(1)), add(v("acc"), arr_idx(v("lnX"), v("i"))))), [ci(0), ci(0)]),
            ),
            ("lnMean", quot(v("lnSum"), ci(D_MODEL))),
            (
                "lnVarSum",
                z_loop(
                    "ln2L",
                    ["i", "acc"],
                    if_(
                        le(ci(D_MODEL), v("i")),
                        v("acc"),
                        let("df", sub(arr_idx(v("lnX"), v("i")), v("lnMean")), apps(v("ln2L"), add(v("i"), ci(1)), add(v("acc"), mul(v("df"), v("df"))))),
                    ),
                    [ci(0), ci(0)],
                ),
            ),
            ("lnStd", app(v("isqrt"), add(quot(v("lnVarSum"), ci(D_MODEL)), ci(168)))),
        ],
        to_arr(
            z_loop(
                "ln3L",
                ["i", "accList"],
                if_(
                    lt(v("i"), ci(0)),
                    v("accList"),
                    let_many(
                        [
                            ("biOff", mul(v("i"), ci(4))),
                            ("norm", quot(mul(sub(arr_idx(v("lnX"), v("i")), v("lnMean")), ci(4096)), v("lnStd"))),
                            ("y", add(quot(mul(v("norm"), app(v("rd32"), add(v("lnW"), v("biOff")))), ci(4096)), app(v("rd32"), add(v("lnB"), v("biOff"))))),
                        ],
                        apps(v("ln3L"), sub(v("i"), ci(1)), mk_cons(v("y"), v("accList"))),
                    ),
                ),
                [ci(D_MODEL - 1), ConEmptyIntList()],
            )
        ),
    )

    # Pure MatVec: mv(xArr, wOff, sOff, bOff, outDim, inDim) -> Array Integer(outDim)
    matvec_body = to_arr(
        z_loop(
            "mvL",
            ["o", "wRow", "accList"],
            if_(
                lt(v("o"), ci(0)),
                v("accList"),
                let_many(
                    [
                        ("da", unrolled_dot4_arr(v("wRow"), v("mvX"), v("mvIn"), "mvDot")),
                        ("bo4", mul(v("o"), ci(4))),
                        ("y", add(quot(mul(v("da"), app(v("rd32"), add(v("mvS"), v("bo4")))), ci(Q24)), app(v("rd32"), add(v("mvB"), v("bo4"))))),
                    ],
                    apps(v("mvL"), sub(v("o"), ci(1)), sub(v("wRow"), v("mvIn")), mk_cons(v("y"), v("accList"))),
                ),
            ),
            [sub(v("mvOut"), ci(1)), add(v("mvW"), mul(sub(v("mvOut"), ci(1)), v("mvIn"))), ConEmptyIntList()],
        )
    )

    # Pure Vector Residual Add: vecAdd(aArr, bArr, dim) -> Array Integer(dim)
    vec_add_body = to_arr(
        z_loop(
            "vaL",
            ["i", "accList"],
            if_(lt(v("i"), ci(0)), v("accList"), apps(v("vaL"), sub(v("i"), ci(1)), mk_cons(add(arr_idx(v("vaA"), v("i")), arr_idx(v("vaB"), v("i"))), v("accList")))),
            [sub(v("vaDim"), ci(1)), ConEmptyIntList()],
        )
    )

    # Layer Attention over pure-functional (kList, vList): kList = [kArr_pos .. kArr_0] (len pos+1)
    # Computes all 12 heads * 64 dims in one reverse pass `i = 767 down to 0`, or head-by-head cleanly!
    # Head-by-head (`h` from 11 down to 0, each `i` from 63 down to 0) builds `attList` directly in forward order with 0 reversal!
    attn_body = to_arr(
        z_loop(
            "hdL",
            ["h", "accList"],
            if_(
                lt(v("h"), ci(0)),
                v("accList"),
                let(
                    "hOff",
                    mul(v("h"), ci(H_DIM)),
                    let_many(
                        [
                            # Walk kList (pos..0) -> scList (0..pos) + maxS
                            (
                                "scPair",
                                z_loop(
                                    "scL",
                                    ["ks", "scAcc", "mx"],
                                    case(
                                        v("ks"),
                                        pair(v("scAcc"), v("mx")),
                                        lams(
                                            ["kArr", "ktl"],
                                            let_many(
                                                [
                                                    (
                                                        "qkDot",
                                                        z_loop(
                                                            "qdL",
                                                            ["j", "acc"],
                                                            if_(
                                                                le(ci(H_DIM), v("j")),
                                                                v("acc"),
                                                                let(
                                                                    "hj",
                                                                    add(v("hOff"), v("j")),
                                                                    let_many(
                                                                        [
                                                                            ("hj1", add(v("hj"), ci(1))),
                                                                            ("hj2", add(v("hj"), ci(2))),
                                                                            ("hj3", add(v("hj"), ci(3))),
                                                                            ("p0", mul(arr_idx(v("atQkv"), v("hj")), arr_idx(v("kArr"), v("hj")))),
                                                                            ("p1", mul(arr_idx(v("atQkv"), v("hj1")), arr_idx(v("kArr"), v("hj1")))),
                                                                            ("p2", mul(arr_idx(v("atQkv"), v("hj2")), arr_idx(v("kArr"), v("hj2")))),
                                                                            ("p3", mul(arr_idx(v("atQkv"), v("hj3")), arr_idx(v("kArr"), v("hj3")))),
                                                                        ],
                                                                        apps(v("qdL"), add(v("j"), ci(4)), add(v("acc"), add(add(v("p0"), v("p1")), add(v("p2"), v("p3"))))),
                                                                    ),
                                                                ),
                                                            ),
                                                            [ci(0), ci(0)],
                                                        ),
                                                    ),
                                                    ("sc", quot(v("qkDot"), ci(4096 * 8))),
                                                    ("nmx", if_(lt(v("mx"), v("sc")), v("sc"), v("mx"))),
                                                ],
                                                apps(v("scL"), v("ktl"), cons(v("sc"), v("scAcc")), v("nmx")),
                                            ),
                                        ),
                                    ),
                                    [v("atKList"), NIL, ci(-1000000000)],
                                ),
                            ),
                        ],
                        case(
                            v("scPair"),
                            lams(
                                ["scList", "maxS"],
                                case(
                                    # Walk scList (0..pos) -> exList (pos..0, aligned with atVList!) + sumE
                                    z_loop(
                                        "exL",
                                        ["scs", "exAcc", "sumE"],
                                        case(
                                            v("scs"),
                                            pair(v("exAcc"), v("sumE")),
                                            lams(
                                                ["sh", "stl"],
                                                let("ev", app(v("expQ12"), sub(v("sh"), v("maxS"))), apps(v("exL"), v("stl"), cons(v("ev"), v("exAcc")), add(v("sumE"), v("ev")))),
                                            ),
                                        ),
                                        [v("scList"), NIL, ci(0)],
                                    ),
                                    lams(
                                        ["exList", "sumE"],
                                        let(
                                            # Build paired list [(prob_t, vArr_t)] (pos..0 or 0..pos)
                                            "pvPairs",
                                            z_loop(
                                                "prL",
                                                ["es", "vs", "pvAcc"],
                                                case(
                                                    v("es"),
                                                    v("pvAcc"),
                                                    lams(
                                                        ["eh", "etl"],
                                                        case(
                                                            v("vs"),
                                                            ErrorNode(),
                                                            lams(["vh", "vtl"], apps(v("prL"), v("etl"), v("vtl"), cons(pair(quot(mul(v("eh"), ci(4096)), v("sumE")), v("vh")), v("pvAcc")))),
                                                        ),
                                                    ),
                                                ),
                                                [v("exList"), v("atVList"), NIL],
                                            ),
                                            let(
                                                "headList",
                                                z_loop(
                                                    "hcL",
                                                    ["i", "hAcc"],
                                                    if_(
                                                        lt(v("i"), ci(0)),
                                                        v("hAcc"),
                                                        let(
                                                            "colIdx",
                                                            add(v("hOff"), v("i")),
                                                            let(
                                                                "vSum",
                                                                z_loop(
                                                                    "vsL",
                                                                    ["pvs", "acc"],
                                                                    case(
                                                                        v("pvs"),
                                                                        v("acc"),
                                                                        lams(
                                                                            ["pv", "pvtl"],
                                                                            case(
                                                                                v("pv"),
                                                                                lams(["prb", "varr"], apps(v("vsL"), v("pvtl"), add(v("acc"), mul(v("prb"), arr_idx(v("varr"), v("colIdx")))))),
                                                                            ),
                                                                        ),
                                                                    ),
                                                                    [v("pvPairs"), ci(0)],
                                                                ),
                                                                apps(v("hcL"), sub(v("i"), ci(1)), mk_cons(quot(v("vSum"), ci(4096)), v("hAcc"))),
                                                            ),
                                                        ),
                                                    ),
                                                    [ci(H_DIM - 1), v("accList")],
                                                ),
                                                apps(v("hdL"), sub(v("h"), ci(1)), v("headList")),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
            [ci(N_HEADS - 1), ConEmptyIntList()],
        )
    )

    # Extract K slice (768..1535) and V slice (1536..2303) from qkvArr into pure Array Integer(768)
    slice_arr768 = to_arr(
        z_loop(
            "saL",
            ["i", "accList"],
            if_(lt(v("i"), ci(0)), v("accList"), apps(v("saL"), sub(v("i"), ci(1)), mk_cons(arr_idx(v("saSrc"), add(v("saBase"), v("i"))), v("accList")))),
            [ci(D_MODEL - 1), ConEmptyIntList()],
        )
    )

    # Single transformer layer step(xArr, kList, vList, lBaseOff) -> Pair nextX (Pair newKList newVList)
    block_step_body = let_many(
        [
            ("ln1W", add(v("bkLOff"), ci(rels[0]))),
            ("ln1B", add(v("bkLOff"), ci(rels[1]))),
            ("attnW", add(v("bkLOff"), ci(rels[2]))),
            ("attnS", add(v("bkLOff"), ci(rels[3]))),
            ("attnB", add(v("bkLOff"), ci(rels[4]))),
            ("projW", add(v("bkLOff"), ci(rels[5]))),
            ("projS", add(v("bkLOff"), ci(rels[6]))),
            ("projB", add(v("bkLOff"), ci(rels[7]))),
            ("ln2W", add(v("bkLOff"), ci(rels[8]))),
            ("ln2B", add(v("bkLOff"), ci(rels[9]))),
            ("fcW", add(v("bkLOff"), ci(rels[10]))),
            ("fcS", add(v("bkLOff"), ci(rels[11]))),
            ("fcB", add(v("bkLOff"), ci(rels[12]))),
            ("mlpW", add(v("bkLOff"), ci(rels[13]))),
            ("mlpS", add(v("bkLOff"), ci(rels[14]))),
            ("mlpB", add(v("bkLOff"), ci(rels[15]))),
            ("xb1", apps(v("layerNorm"), v("bkX"), v("ln1W"), v("ln1B"))),
            ("qkv", apps(v("matvec"), v("xb1"), v("attnW"), v("attnS"), v("attnB"), ci(3 * D_MODEL), ci(D_MODEL))),
            ("kArr", apps(v("slice768"), v("qkv"), ci(D_MODEL))),
            ("vArr", apps(v("slice768"), v("qkv"), ci(2 * D_MODEL))),
            ("nkList", cons(v("kArr"), v("bkKList"))),
            ("nvList", cons(v("vArr"), v("bkVList"))),
            ("attArr", apps(v("attn"), v("qkv"), v("nkList"), v("nvList"))),
            ("projArr", apps(v("matvec"), v("attArr"), v("projW"), v("projS"), v("projB"), ci(D_MODEL), ci(D_MODEL))),
            ("x1", apps(v("vecAdd"), v("bkX"), v("projArr"), ci(D_MODEL))),
            ("xb2", apps(v("layerNorm"), v("x1"), v("ln2W"), v("ln2B"))),
            ("hbRaw", apps(v("matvec"), v("xb2"), v("fcW"), v("fcS"), v("fcB"), ci(D_FF), ci(D_MODEL))),
            (
                "hbGelu",
                to_arr(
                    z_loop(
                        "glL",
                        ["i", "accList"],
                        if_(lt(v("i"), ci(0)), v("accList"), apps(v("glL"), sub(v("i"), ci(1)), mk_cons(app(v("geluQ12"), arr_idx(v("hbRaw"), v("i"))), v("accList")))),
                        [ci(D_FF - 1), ConEmptyIntList()],
                    )
                ),
            ),
            ("mlpOut", apps(v("matvec"), v("hbGelu"), v("mlpW"), v("mlpS"), v("mlpB"), ci(D_MODEL), ci(D_FF))),
            ("x2", apps(v("vecAdd"), v("x1"), v("mlpOut"), ci(D_MODEL))),
        ],
        pair(v("x2"), pair(v("nkList"), v("nvList"))),
    )

    # Reverse list of layer KV pairs
    rev_list_body = z_loop(
        "rvL",
        ["xs", "acc"],
        case(v("xs"), v("acc"), lams(["hd", "tl"], apps(v("rvL"), v("tl"), cons(v("hd"), v("acc"))))),
        [v("rvXs"), NIL],
    )

    # Token + pos embedding -> Array Integer(768)
    embed_body = let_many(
        [
            ("wteTokOff", add(ci(off_wte), mul(v("emTok"), ci(D_MODEL)))),
            ("wteSc", app(v("rd32"), add(ci(off_wte_s), mul(v("emTok"), ci(4))))),
            ("wpeTokOff", add(ci(off_wpe), mul(v("emPos"), mul(ci(D_MODEL), ci(4))))),
        ],
        to_arr(
            z_loop(
                "emL",
                ["c", "accList"],
                if_(
                    lt(v("c"), ci(0)),
                    v("accList"),
                    let(
                        "eVal",
                        add(
                            quot(mul(mul(w_i8(add(v("wteTokOff"), v("c"))), ci(4096)), v("wteSc")), ci(Q24)),
                            app(v("rd32"), add(v("wpeTokOff"), mul(v("c"), ci(4)))),
                        ),
                        apps(v("emL"), sub(v("c"), ci(1)), mk_cons(v("eVal"), v("accList"))),
                    ),
                ),
                [ci(D_MODEL - 1), ConEmptyIntList()],
            )
        ),
    )

    # Initial 12 empty layer caches [(Nil, Nil), ...]
    init_caches = NIL
    for _ in range(N_LAYERS):
        init_caches = cons(pair(NIL, NIL), init_caches)

    # Full forward(tok, pos, layerCaches) -> Pair nextTok nextLayerCaches
    forward_body = let(
        "x0",
        apps(v("embed"), v("fwTok"), v("fwPos")),
        case(
            z_loop(
                "layL",
                ["lOff", "xCur", "remCaches", "accCaches"],
                case(
                    v("remCaches"),
                    pair(v("xCur"), app(v("revList"), v("accCaches"))),
                    lams(
                        ["kvPair", "tlCaches"],
                        case(
                            v("kvPair"),
                            lams(
                                ["kL", "vL"],
                                case(
                                    apps(v("blockStep"), v("xCur"), v("kL"), v("vL"), v("lOff")),
                                    lams(
                                        ["nx", "nKV"],
                                        apps(v("layL"), add(v("lOff"), ci(layer_stride)), v("nx"), v("tlCaches"), cons(v("nKV"), v("accCaches"))),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
                [ci(layers_base), v("x0"), v("fwCaches"), NIL],
            ),
            lams(
                ["xfRaw", "nCaches"],
                let(
                    "xf",
                    apps(v("layerNorm"), v("xfRaw"), ci(off_lnf_w), ci(off_lnf_b)),
                    let(
                        "nextTok",
                        z_loop(
                            "lmL",
                            ["tok", "wOff", "bestT", "bestL"],
                            if_(
                                le(ci(VOCAB_SIZE), v("tok")),
                                v("bestT"),
                                let_many(
                                    [
                                        ("lmAcc", unrolled_dot4_arr(v("wOff"), v("xf"), D_MODEL, "lmDot")),
                                        ("logit", quot(mul(v("lmAcc"), app(v("rd32"), add(ci(off_wte_s), mul(v("tok"), ci(4))))), ci(Q24))),
                                        ("bt", lt(v("bestL"), v("logit"))),
                                    ],
                                    apps(v("lmL"), add(v("tok"), ci(1)), add(v("wOff"), ci(D_MODEL)), if_(v("bt"), v("tok"), v("bestT")), if_(v("bt"), v("logit"), v("bestL"))),
                                ),
                            ),
                            [ci(0), ci(off_wte), ci(0), ci(-1000000000)],
                        ),
                        pair(v("nextTok"), v("nCaches")),
                    ),
                ),
            ),
        ),
    )

    # Pure-UPLC greedy longest-match tokenizer over embedded vocab[0..50256] -> Pair nextTokPair(tok, caches) -> actually returns list of tok IDs!
    tokenize_body = app(
        v("revList"),
        z_loop(
            "tpL",
            ["tpos", "accToks"],
            if_(
                le(v("tkLen"), v("tpos")),
                v("accToks"),
                let(
                    "firstB",
                    apps(bi("indexByteString"), v("tkBytes"), v("tpos")),
                    let(
                        "bestTok",
                        z_loop(
                            "tsL",
                            ["vid", "btok", "blen"],
                            if_(
                                le(ci(VOCAB_SIZE), v("vid")),
                                v("btok"),
                                let(
                                    "vlen",
                                    app(v("rd32"), add(ci(off_tok_len), mul(v("vid"), ci(4)))),
                                    if_(
                                        and_(lt(v("blen"), v("vlen")), le(add(v("tpos"), v("vlen")), v("tkLen"))),
                                        let(
                                            "voff",
                                            add(ci(off_tok_str), app(v("rd32"), add(ci(off_tok_off), mul(v("vid"), ci(4))))),
                                            if_(
                                                eq(idx_bs(v("voff")), v("firstB")),
                                                let(
                                                    "matched",
                                                    z_loop(
                                                        "mtL",
                                                        ["mj"],
                                                        if_(
                                                            le(v("vlen"), v("mj")),
                                                            cb(True),
                                                            if_(
                                                                eq(apps(bi("indexByteString"), v("tkBytes"), add(v("tpos"), v("mj"))), idx_bs(add(v("voff"), v("mj")))),
                                                                apps(v("mtL"), add(v("mj"), ci(1))),
                                                                cb(False),
                                                            ),
                                                        ),
                                                        [ci(1)],
                                                    ),
                                                    if_(
                                                        v("matched"),
                                                        apps(v("tsL"), add(v("vid"), ci(1)), v("vid"), v("vlen")),
                                                        apps(v("tsL"), add(v("vid"), ci(1)), v("btok"), v("blen")),
                                                    ),
                                                ),
                                                apps(v("tsL"), add(v("vid"), ci(1)), v("btok"), v("blen")),
                                            ),
                                        ),
                                        apps(v("tsL"), add(v("vid"), ci(1)), v("btok"), v("blen")),
                                    ),
                                ),
                            ),
                            [ci(0), ci(0), ci(0)],
                        ),
                        let(
                            "winLen",
                            app(v("rd32"), add(ci(off_tok_len), mul(v("bestTok"), ci(4)))),
                            apps(v("tpL"), add(v("tpos"), v("winLen")), cons(v("bestTok"), v("accToks"))),
                        ),
                    ),
                ),
            ),
            [ci(0), NIL],
        ),
    )

    # Top-level (lam prompt ...)
    main_body = let_many(
        [
            ("pbytes", app(bi("encodeUtf8"), v("prompt"))),
            ("plen", app(bi("lengthOfByteString"), v("pbytes"))),
            ("pToks", if_(le(v("plen"), ci(0)), cons(ci(50256), NIL), apps(v("tokenize"), v("pbytes"), v("plen")))),
            (
                "pfState",
                z_loop(
                    "pfL",
                    ["ts", "pos", "predT", "caches"],
                    case(
                        v("ts"),
                        constr(0, v("pos"), v("predT"), v("caches")),
                        lams(
                            ["tk", "ttl"],
                            case(
                                apps(v("forward"), v("tk"), v("pos"), v("caches")),
                                lams(["nt", "nc"], apps(v("pfL"), v("ttl"), add(v("pos"), ci(1)), v("nt"), v("nc"))),
                            ),
                        ),
                    ),
                    [v("pToks"), ci(0), ci(0), init_caches],
                ),
            ),
        ],
        case(
            v("pfState"),
            lams(
                ["initPos", "firstTok", "initCaches"],
                let(
                    "genToksRev",
                    z_loop(
                        "gnL",
                        ["gstep", "gtok", "gpos", "gcaches", "gacc"],
                        let(
                            "nacc",
                            cons(v("gtok"), v("gacc")),
                            if_(
                                lt(ci(GEN_TOKS - 2), v("gstep")),
                                v("nacc"),
                                if_(
                                    le(ci(T_MAX - 1), v("gpos")),
                                    v("nacc"),
                                    case(
                                        apps(v("forward"), v("gtok"), v("gpos"), v("gcaches")),
                                        lams(["nt", "nc"], apps(v("gnL"), add(v("gstep"), ci(1)), v("nt"), add(v("gpos"), ci(1)), v("nc"), v("nacc"))),
                                    ),
                                ),
                            ),
                        ),
                        [ci(0), v("firstTok"), v("initPos"), v("initCaches"), NIL],
                    ),
                    let(
                        "genBS",
                        z_loop(
                            "gbL",
                            ["gts", "bsAcc"],
                            case(
                                v("gts"),
                                v("bsAcc"),
                                lams(
                                    ["gt", "gtl"],
                                    let_many(
                                        [
                                            ("tOff", add(ci(off_tok_str), app(v("rd32"), add(ci(off_tok_off), mul(v("gt"), ci(4)))))),
                                            ("tLen", app(v("rd32"), add(ci(off_tok_len), mul(v("gt"), ci(4))))),
                                            (
                                                "nextBsAcc",
                                                z_loop(
                                                    "cbL",
                                                    ["j", "bAcc"],
                                                    if_(lt(v("j"), ci(0)), v("bAcc"), apps(v("cbL"), sub(v("j"), ci(1)), apps(bi("consByteString"), idx_bs(add(v("tOff"), v("j"))), v("bAcc")))),
                                                    [sub(v("tLen"), ci(1)), v("bsAcc")],
                                                ),
                                            ),
                                        ],
                                        apps(v("gbL"), v("gtl"), v("nextBsAcc")),
                                    ),
                                ),
                            ),
                            [v("genToksRev"), cbs(b"")],
                        ),
                        app(bi("decodeUtf8"), apps(bi("appendByteString"), v("pbytes"), v("genBS"))),
                    ),
                ),
            ),
        ),
    )

    return lam(
        "prompt",
        let_many(
            [
                ("modelBS", cbs(model_blob)),
                ("z", z_comb()),
                ("rd32", lam("rOff", rd32_body)),
                ("revList", lam("rvXs", rev_list_body)),
                ("isqrt", lam("qn", isqrt_body)),
                ("expQ12", lam("ed", exp_q12_body)),
                ("geluQ12", lam("gv", gelu_q12_body)),
                ("layerNorm", lams(["lnX", "lnW", "lnB"], layernorm_body)),
                ("matvec", lams(["mvX", "mvW", "mvS", "mvB", "mvOut", "mvIn"], matvec_body)),
                ("vecAdd", lams(["vaA", "vaB", "vaDim"], vec_add_body)),
                ("slice768", lams(["saSrc", "saBase"], slice_arr768)),
                ("attn", lams(["atQkv", "atKList", "atVList"], attn_body)),
                ("blockStep", lams(["bkX", "bkKList", "bkVList", "bkLOff"], block_step_body)),
                ("embed", lams(["emTok", "emPos"], embed_body)),
                ("forward", lams(["fwTok", "fwPos", "fwCaches"], forward_body)),
                ("tokenize", lams(["tkBytes", "tkLen"], tokenize_body)),
            ],
            main_body,
        ),
    )


def bias_weight_slices(blob: bytearray, hdr: tuple[int, ...]) -> None:
    """XOR 0x80 on all int8 weight matrices so pure UPLC computes w_i8 = indexByteString - 128."""
    off_wte = hdr[0]
    layers_base, layer_stride = hdr[8], hdr[9]
    rels = hdr[10:26]

    def xor80(start: int, count: int) -> None:
        view = np.frombuffer(blob, dtype=np.uint8, count=count, offset=start)
        view ^= 0x80

    xor80(off_wte, VOCAB_SIZE * D_MODEL)
    for l in range(N_LAYERS):
        lb = layers_base + l * layer_stride
        xor80(lb + rels[2], 3 * D_MODEL * D_MODEL)
        xor80(lb + rels[5], D_MODEL * D_MODEL)
        xor80(lb + rels[10], D_FF * D_MODEL)
        xor80(lb + rels[13], D_MODEL * D_FF)


def main() -> None:
    t0 = time.time()
    src = Path("gpt2_q8.bin")
    if not src.exists():
        raise SystemExit("gpt2_q8.bin not found — run `uv run --with numpy scripts/prepare_gpt2.py --skip-verify` first.")
    blob = bytearray(src.read_bytes())
    hdr = struct.unpack_from("<32i", blob, 0)
    bias_weight_slices(blob, hdr)

    ast = build_pure_gpt2_ast(bytes(blob), hdr)
    flat_bytes = encode_flat_program(ast, (1, 1, 0))
    dst = Path("gpt2_pure.flat")
    dst.write_bytes(flat_bytes)
    print(f"Wrote {dst} ({len(flat_bytes) / (1 << 20):.2f} MiB) in {time.time() - t0:.2f}s")


if __name__ == "__main__":
    main()
