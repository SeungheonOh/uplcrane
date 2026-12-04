#!/usr/bin/env python3
"""Quantizes OpenAI GPT-2 Small (124M) directly from FP32 safetensors to Q4_0
(group-32, 4-bit weights) and packages it into a 100% pure, zero-FFI UPLC 1.1.0
FLAT program `examples/gpt2_q4.flat` (~68 MiB, under GitHub's 100 MiB file cap)
exposing `(lam prompt ...)` (`String -> String`).

Prerequisites: `models/gpt2/{model.safetensors,vocab.json,merges.txt}`
(downloaded automatically from HuggingFace if missing).

Usage:
  uv run --offline --with numpy scripts/build_pure_gpt2_q4.py
  ./target/release/uplcrane eval examples/gpt2_q4.flat --engine fast --unbudgeted \
    --apply-string "In a shocking finding, scientists discovered a herd of unicorns living in a remote" -v
"""

from __future__ import annotations

import json
import math
import struct
import sys
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Union

import numpy as np

HF_BASE = "https://huggingface.co/openai-community/gpt2/resolve/main"
MODEL_DIR = Path("models/gpt2")

D_MODEL = 768
N_LAYERS = 12
N_HEADS = 12
H_DIM = 64
D_FF = 3072
VOCAB_SIZE = 50257
T_MAX = 256
GEN_TOKS = 16
Q12 = 4096
Q15 = 32768
BLK_SIZE = 32
BLK_BYTES = 18  # 2-byte u16 scale (Q15) + 16 packed nibble bytes


# --- HuggingFace Download & Tokenizer Helpers ---
def download_file(url: str, dst: Path) -> None:
    if dst.exists() and dst.stat().st_size > 0:
        return
    dst.parent.mkdir(parents=True, exist_ok=True)
    print(f"Downloading {url} -> {dst} ...", flush=True)
    tmp = dst.with_suffix(dst.suffix + ".tmp")
    with urllib.request.urlopen(url) as resp, open(tmp, "wb") as f:
        while chunk := resp.read(1 << 20):
            f.write(chunk)
    tmp.replace(dst)


def load_safetensors(path: Path) -> dict[str, np.ndarray]:
    with open(path, "rb") as f:
        hdr_len = struct.unpack("<Q", f.read(8))[0]
        hdr = json.loads(f.read(hdr_len).decode("utf-8"))
        data_start = 8 + hdr_len
        raw = np.memmap(path, dtype=np.uint8, mode="r", offset=data_start)
        tensors: dict[str, np.ndarray] = {}
        for name, meta in hdr.items():
            if name == "__metadata__":
                continue
            s0, s1 = meta["data_offsets"]
            arr = raw[s0:s1].view(np.float32).reshape(meta["shape"])
            tensors[name] = np.array(arr, dtype=np.float32, copy=True)
        return tensors


def load_id_to_bytes(vocab_path: Path) -> list[bytes]:
    vocab: dict[str, int] = json.loads(vocab_path.read_text("utf-8"))
    bs = (
        list(range(ord("!"), ord("~") + 1))
        + list(range(ord("¡"), ord("¬") + 1))
        + list(range(ord("®"), ord("ÿ") + 1))
    )
    cs = bs[:]
    n = 0
    for b in range(256):
        if b not in bs:
            bs.append(b)
            cs.append(256 + n)
            n += 1
    u2b = {chr(c): b for b, c in zip(bs, cs)}
    out: list[bytes] = [b""] * len(vocab)
    for tok_str, tid in vocab.items():
        out[tid] = bytes(u2b[ch] for ch in tok_str)
    return out


# --- Vectorized Q4_0 Quantization ---
def quant_q4_0(w_out_in: np.ndarray) -> bytes:
    """Quantize [out_dim, in_dim] float32 into blocks of 32 weights x 18 bytes."""
    out_dim, in_dim = w_out_in.shape
    assert in_dim % BLK_SIZE == 0
    n_blocks = (out_dim * in_dim) // BLK_SIZE
    blocks = np.ascontiguousarray(w_out_in, dtype=np.float32).reshape(n_blocks, BLK_SIZE)

    max_abs = np.max(np.abs(blocks), axis=1)
    step = np.where(max_abs > 1e-8, max_abs / 7.0, 1e-8)
    s_q15 = np.clip(np.rint(step * Q15), 1, 65535).astype(np.uint16)
    actual_step = s_q15.astype(np.float32) / float(Q15)

    q = np.clip(np.rint(blocks / actual_step[:, None]), -7, 7).astype(np.int32)
    u = (q + 8).astype(np.uint8)  # [n_blocks, 32] in [1..15]
    packed_nibbles = u[:, 0::2] | (u[:, 1::2] << 4)  # [n_blocks, 16]

    out = np.empty((n_blocks, BLK_BYTES), dtype=np.uint8)
    out[:, :2] = s_q15.view(np.uint8).reshape(n_blocks, 2)  # little-endian u16
    out[:, 2:] = packed_nibbles
    return out.tobytes()


def quant_wte_q8(wte: np.ndarray) -> tuple[bytes, bytes]:
    """Symmetric per-row int8 (biased +128) + Q24 scale for tied wte/lm_head."""
    max_abs = np.max(np.abs(wte), axis=1)
    step = np.where(max_abs > 1e-8, max_abs / 127.0, 1e-8)
    q = np.clip(np.rint(wte / step[:, None]), -127, 127).astype(np.int32)
    u = (q + 128).astype(np.uint8).tobytes()
    s_q24 = np.rint(step * (1 << 24)).astype("<i4").tobytes()
    return u, s_q24


def quant_q12(arr: np.ndarray) -> bytes:
    return np.ascontiguousarray(np.rint(arr * Q12).astype("<i4")).tobytes()


def pad4(buf: bytearray) -> int:
    while len(buf) % 4 != 0:
        buf.append(0)
    return len(buf)


def append_bytes(buf: bytearray, data: bytes) -> int:
    off = pad4(buf)
    buf.extend(data)
    return off


def pack_q4_blob(tensors: dict[str, np.ndarray], id_to_bytes: list[bytes]) -> tuple[bytes, tuple[int, ...]]:
    buf = bytearray(32 * 4)
    prefix = "transformer." if "transformer.wte.weight" in tensors else ""

    def t(name: str) -> np.ndarray:
        return tensors[prefix + name]

    wte_u8, wte_s = quant_wte_q8(t("wte.weight"))
    off_wte = append_bytes(buf, wte_u8)
    off_wte_s = append_bytes(buf, wte_s)
    off_wpe = append_bytes(buf, quant_q12(t("wpe.weight")[:T_MAX]))
    off_lnf_w = append_bytes(buf, quant_q12(t("ln_f.weight")))
    off_lnf_b = append_bytes(buf, quant_q12(t("ln_f.bias")))

    tok_off = np.zeros(VOCAB_SIZE, dtype="<i4")
    tok_len = np.zeros(VOCAB_SIZE, dtype="<i4")
    tok_bytes = bytearray()
    for i, b in enumerate(id_to_bytes):
        tok_off[i] = len(tok_bytes)
        tok_len[i] = len(b)
        tok_bytes.extend(b)

    off_tok_off = append_bytes(buf, tok_off.tobytes())
    off_tok_len = append_bytes(buf, tok_len.tobytes())
    off_tok_str = append_bytes(buf, bytes(tok_bytes))

    layers_base = pad4(buf)
    layer_stride = 0
    layer_rels: list[int] = []
    for l in range(N_LAYERS):
        ls = pad4(buf)
        rels = [
            append_bytes(buf, quant_q12(t(f"h.{l}.ln_1.weight"))) - ls,       # 0
            append_bytes(buf, quant_q12(t(f"h.{l}.ln_1.bias"))) - ls,         # 1
            append_bytes(buf, quant_q4_0(t(f"h.{l}.attn.c_attn.weight").T)) - ls,  # 2
            append_bytes(buf, quant_q12(t(f"h.{l}.attn.c_attn.bias"))) - ls,  # 3
            append_bytes(buf, quant_q4_0(t(f"h.{l}.attn.c_proj.weight").T)) - ls,  # 4
            append_bytes(buf, quant_q12(t(f"h.{l}.attn.c_proj.bias"))) - ls,  # 5
            append_bytes(buf, quant_q12(t(f"h.{l}.ln_2.weight"))) - ls,       # 6
            append_bytes(buf, quant_q12(t(f"h.{l}.ln_2.bias"))) - ls,         # 7
            append_bytes(buf, quant_q4_0(t(f"h.{l}.mlp.c_fc.weight").T)) - ls,# 8
            append_bytes(buf, quant_q12(t(f"h.{l}.mlp.c_fc.bias"))) - ls,     # 9
            append_bytes(buf, quant_q4_0(t(f"h.{l}.mlp.c_proj.weight").T)) - ls,  # 10
            append_bytes(buf, quant_q12(t(f"h.{l}.mlp.c_proj.bias"))) - ls,   # 11
        ]
        stride = pad4(buf) - ls
        if l == 0:
            layer_rels = rels
            layer_stride = stride
        else:
            assert rels == layer_rels and stride == layer_stride

    hdr = (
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
        *layer_rels,
    )
    struct.pack_into(f"<{len(hdr)}i", buf, 0, *hdr)
    return bytes(buf), hdr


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
    val: bytes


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


Node = Union[Var, ConInt, ConBool, ConBytes, ConEmptyIntList, BuiltinNode, Force, Delay, Lam, App, ConstrNode, CaseNode, ErrorNode]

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


def cbs(b: bytes) -> Node:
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


def idx_bs(off_expr: Node) -> Node:
    return apps(bi("indexByteString"), v("modelBS"), off_expr)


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

    def raw_bytes(self, data: bytes) -> None:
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

    env: dict[str, list[int]] = {}
    stack: list[tuple[str, object]] = [("term", (root, 0))]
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
                w.varuint(d - env[cur.name][-1])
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

    return w.finish()


# --- Pure-UPLC Q4_0 GPT-2 124M Architecture ---
def build_pure_gpt2_q4_ast(model_blob: bytes, hdr: tuple[int, ...]) -> Node:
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
        *rels,
    ) = hdr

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

    # Q4_0 dot product helper: dotQ4(wRowOff, xArr, nBlocks) -> scalar Q12
    # Each block: u16 scale_q15 at bOff+0..1, 16 nibble bytes at bOff+2..17 (2 bytes = 4 weights/step)
    dot_q4_body = quot(
        z_loop(
            "dqBlk",
            ["g", "bOff", "cBase", "rowAcc"],
            if_(
                le(v("dqBlks"), v("g")),
                v("rowAcc"),
                let_many(
                    [
                        ("sc", add(idx_bs(v("bOff")), mul(idx_bs(add(v("bOff"), ci(1))), ci(256)))),
                        ("pOff", add(v("bOff"), ci(2))),
                        (
                            "blkAcc",
                            z_loop(
                                "dqNib",
                                ["k", "acc"],
                                if_(
                                    le(ci(16), v("k")),
                                    v("acc"),
                                    let_many(
                                        [
                                            ("nb0", idx_bs(add(v("pOff"), v("k")))),
                                            ("nb1", idx_bs(add(v("pOff"), add(v("k"), ci(1))))),
                                            ("h0", quot(v("nb0"), ci(16))),
                                            ("l0", sub(v("nb0"), mul(v("h0"), ci(16)))),
                                            ("h1", quot(v("nb1"), ci(16))),
                                            ("l1", sub(v("nb1"), mul(v("h1"), ci(16)))),
                                            ("c0", add(v("cBase"), mul(v("k"), ci(2)))),
                                            ("d0", mul(sub(v("l0"), ci(8)), arr_idx(v("dqX"), v("c0")))),
                                            ("d1", mul(sub(v("h0"), ci(8)), arr_idx(v("dqX"), add(v("c0"), ci(1))))),
                                            ("d2", mul(sub(v("l1"), ci(8)), arr_idx(v("dqX"), add(v("c0"), ci(2))))),
                                            ("d3", mul(sub(v("h1"), ci(8)), arr_idx(v("dqX"), add(v("c0"), ci(3))))),
                                        ],
                                        apps(v("dqNib"), add(v("k"), ci(2)), add(v("acc"), add(add(v("d0"), v("d1")), add(v("d2"), v("d3"))))),
                                    ),
                                ),
                                [ci(0), ci(0)],
                            ),
                        ),
                    ],
                    apps(
                        v("dqBlk"),
                        add(v("g"), ci(1)),
                        add(v("bOff"), ci(BLK_BYTES)),
                        add(v("cBase"), ci(BLK_SIZE)),
                        add(v("rowAcc"), mul(v("blkAcc"), v("sc"))),
                    ),
                ),
            ),
            [ci(0), v("dqW"), ci(0), ci(0)],
        ),
        ci(Q15),
    )

    layernorm_body = let_many(
        [
            ("lnSum", z_loop("ln1L", ["i", "acc"], if_(le(ci(D_MODEL), v("i")), v("acc"), apps(v("ln1L"), add(v("i"), ci(1)), add(v("acc"), arr_idx(v("lnX"), v("i"))))), [ci(0), ci(0)])),
            ("lnMean", quot(v("lnSum"), ci(D_MODEL))),
            ("lnVarSum", z_loop("ln2L", ["i", "acc"], if_(le(ci(D_MODEL), v("i")), v("acc"), let("df", sub(arr_idx(v("lnX"), v("i")), v("lnMean")), apps(v("ln2L"), add(v("i"), ci(1)), add(v("acc"), mul(v("df"), v("df")))))), [ci(0), ci(0)])),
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

    # Pure Q4_0 MatVec: mv(xArr, wOff, bOff, outDim, nBlocks) -> Array Integer(outDim)
    matvec_body = let(
        "rowStride",
        mul(v("mvBlks"), ci(BLK_BYTES)),
        to_arr(
            z_loop(
                "mvL",
                ["o", "wRow", "accList"],
                if_(
                    lt(v("o"), ci(0)),
                    v("accList"),
                    let(
                        "y",
                        add(apps(v("dotQ4"), v("wRow"), v("mvX"), v("mvBlks")), app(v("rd32"), add(v("mvB"), mul(v("o"), ci(4))))),
                        apps(v("mvL"), sub(v("o"), ci(1)), sub(v("wRow"), v("rowStride")), mk_cons(v("y"), v("accList"))),
                    ),
                ),
                [sub(v("mvOut"), ci(1)), add(v("mvW"), mul(sub(v("mvOut"), ci(1)), v("rowStride"))), ConEmptyIntList()],
            )
        ),
    )

    vec_add_body = to_arr(
        z_loop(
            "vaL",
            ["i", "accList"],
            if_(lt(v("i"), ci(0)), v("accList"), apps(v("vaL"), sub(v("i"), ci(1)), mk_cons(add(arr_idx(v("vaA"), v("i")), arr_idx(v("vaB"), v("i"))), v("accList")))),
            [sub(v("vaDim"), ci(1)), ConEmptyIntList()],
        )
    )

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
                    let(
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
                                                                    ("p0", mul(arr_idx(v("atQkv"), v("hj")), arr_idx(v("kArr"), v("hj")))),
                                                                    ("p1", mul(arr_idx(v("atQkv"), add(v("hj"), ci(1))), arr_idx(v("kArr"), add(v("hj"), ci(1))))),
                                                                    ("p2", mul(arr_idx(v("atQkv"), add(v("hj"), ci(2))), arr_idx(v("kArr"), add(v("hj"), ci(2))))),
                                                                    ("p3", mul(arr_idx(v("atQkv"), add(v("hj"), ci(3))), arr_idx(v("kArr"), add(v("hj"), ci(3))))),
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
                        case(
                            v("scPair"),
                            lams(
                                ["scList", "maxS"],
                                case(
                                    z_loop(
                                        "exL",
                                        ["scs", "exAcc", "sumE"],
                                        case(
                                            v("scs"),
                                            pair(v("exAcc"), v("sumE")),
                                            lams(["sh", "stl"], let("ev", app(v("expQ12"), sub(v("sh"), v("maxS"))), apps(v("exL"), v("stl"), cons(v("ev"), v("exAcc")), add(v("sumE"), v("ev"))))),
                                        ),
                                        [v("scList"), NIL, ci(0)],
                                    ),
                                    lams(
                                        ["exList", "sumE"],
                                        let(
                                            "pvPairs",
                                            z_loop(
                                                "prL",
                                                ["es", "vs", "pvAcc"],
                                                case(
                                                    v("es"),
                                                    v("pvAcc"),
                                                    lams(["eh", "etl"], case(v("vs"), ErrorNode(), lams(["vh", "vtl"], apps(v("prL"), v("etl"), v("vtl"), cons(pair(quot(mul(v("eh"), ci(4096)), v("sumE")), v("vh")), v("pvAcc")))))),
                                                ),
                                                [v("exList"), v("atVList"), NIL],
                                            ),
                                            apps(
                                                v("hdL"),
                                                sub(v("h"), ci(1)),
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
                                                                        lams(["pv", "pvtl"], case(v("pv"), lams(["prb", "varr"], apps(v("vsL"), v("pvtl"), add(v("acc"), mul(v("prb"), arr_idx(v("varr"), v("colIdx")))))))),
                                                                    ),
                                                                    [v("pvPairs"), ci(0)],
                                                                ),
                                                                apps(v("hcL"), sub(v("i"), ci(1)), mk_cons(quot(v("vSum"), ci(4096)), v("hAcc"))),
                                                            ),
                                                        ),
                                                    ),
                                                    [ci(H_DIM - 1), v("accList")],
                                                ),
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

    slice_arr768 = to_arr(
        z_loop(
            "saL",
            ["i", "accList"],
            if_(lt(v("i"), ci(0)), v("accList"), apps(v("saL"), sub(v("i"), ci(1)), mk_cons(arr_idx(v("saSrc"), add(v("saBase"), v("i"))), v("accList")))),
            [ci(D_MODEL - 1), ConEmptyIntList()],
        )
    )

    block_step_body = let_many(
        [
            ("ln1W", add(v("bkLOff"), ci(rels[0]))),
            ("ln1B", add(v("bkLOff"), ci(rels[1]))),
            ("attnW", add(v("bkLOff"), ci(rels[2]))),
            ("attnB", add(v("bkLOff"), ci(rels[3]))),
            ("projW", add(v("bkLOff"), ci(rels[4]))),
            ("projB", add(v("bkLOff"), ci(rels[5]))),
            ("ln2W", add(v("bkLOff"), ci(rels[6]))),
            ("ln2B", add(v("bkLOff"), ci(rels[7]))),
            ("fcW", add(v("bkLOff"), ci(rels[8]))),
            ("fcB", add(v("bkLOff"), ci(rels[9]))),
            ("mlpW", add(v("bkLOff"), ci(rels[10]))),
            ("mlpB", add(v("bkLOff"), ci(rels[11]))),
            ("xb1", apps(v("layerNorm"), v("bkX"), v("ln1W"), v("ln1B"))),
            ("qkv", apps(v("matvec"), v("xb1"), v("attnW"), v("attnB"), ci(3 * D_MODEL), ci(D_MODEL // BLK_SIZE))),
            ("kArr", apps(v("slice768"), v("qkv"), ci(D_MODEL))),
            ("vArr", apps(v("slice768"), v("qkv"), ci(2 * D_MODEL))),
            ("nkList", cons(v("kArr"), v("bkKList"))),
            ("nvList", cons(v("vArr"), v("bkVList"))),
            ("attArr", apps(v("attn"), v("qkv"), v("nkList"), v("nvList"))),
            ("projArr", apps(v("matvec"), v("attArr"), v("projW"), v("projB"), ci(D_MODEL), ci(D_MODEL // BLK_SIZE))),
            ("x1", apps(v("vecAdd"), v("bkX"), v("projArr"), ci(D_MODEL))),
            ("xb2", apps(v("layerNorm"), v("x1"), v("ln2W"), v("ln2B"))),
            ("hbRaw", apps(v("matvec"), v("xb2"), v("fcW"), v("fcB"), ci(D_FF), ci(D_MODEL // BLK_SIZE))),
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
            ("mlpOut", apps(v("matvec"), v("hbGelu"), v("mlpW"), v("mlpB"), ci(D_MODEL), ci(D_FF // BLK_SIZE))),
            ("x2", apps(v("vecAdd"), v("x1"), v("mlpOut"), ci(D_MODEL))),
        ],
        pair(v("x2"), pair(v("nkList"), v("nvList"))),
    )

    rev_list_body = z_loop(
        "rvL",
        ["xs", "acc"],
        case(v("xs"), v("acc"), lams(["hd", "tl"], apps(v("rvL"), v("tl"), cons(v("hd"), v("acc"))))),
        [v("rvXs"), NIL],
    )

    # Token + pos embedding (wte in Q8, wpe in Q12) -> Array Integer(768)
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
                            quot(mul(mul(sub(idx_bs(add(v("wteTokOff"), v("c"))), ci(128)), ci(4096)), v("wteSc")), ci(1 << 24)),
                            app(v("rd32"), add(v("wpeTokOff"), mul(v("c"), ci(4)))),
                        ),
                        apps(v("emL"), sub(v("c"), ci(1)), mk_cons(v("eVal"), v("accList"))),
                    ),
                ),
                [ci(D_MODEL - 1), ConEmptyIntList()],
            )
        ),
    )

    init_caches = NIL
    for _ in range(N_LAYERS):
        init_caches = cons(pair(NIL, NIL), init_caches)

    def dot_q8_wte(w_off_expr: Node, x_arr_expr: Node) -> Node:
        return z_loop(
            "lmDot",
            ["c", "acc"],
            if_(
                le(ci(D_MODEL), v("c")),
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
                    apps(v("lmDot"), add(v("c"), ci(4)), add(v("acc"), v("d4"))),
                ),
            ),
            [ci(0), ci(0)],
        )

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
                                    lams(["nx", "nKV"], apps(v("layL"), add(v("lOff"), ci(layer_stride)), v("nx"), v("tlCaches"), cons(v("nKV"), v("accCaches")))),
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
                                        ("da", dot_q8_wte(v("wOff"), v("xf"))),
                                        ("logit", quot(mul(v("da"), app(v("rd32"), add(ci(off_wte_s), mul(v("tok"), ci(4))))), ci(1 << 24))),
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
                            case(apps(v("forward"), v("tk"), v("pos"), v("caches")), lams(["nt", "nc"], apps(v("pfL"), v("ttl"), add(v("pos"), ci(1)), v("nt"), v("nc")))),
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
                                    case(apps(v("forward"), v("gtok"), v("gpos"), v("gcaches")), lams(["nt", "nc"], apps(v("gnL"), add(v("gstep"), ci(1)), v("nt"), add(v("gpos"), ci(1)), v("nc"), v("nacc")))),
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
                ("dotQ4", lams(["dqW", "dqX", "dqBlks"], dot_q4_body)),
                ("layerNorm", lams(["lnX", "lnW", "lnB"], layernorm_body)),
                ("matvec", lams(["mvX", "mvW", "mvB", "mvOut", "mvBlks"], matvec_body)),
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


def py_q4_verify(blob: bytes, hdr: tuple[int, ...], id_to_bytes: list[bytes], prompt: str) -> str:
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
        *rels,
    ) = hdr

    def trunc(a: int, b: int) -> int:
        return int(a / b)

    def rd_i32_arr(off: int, cnt: int) -> np.ndarray:
        return np.frombuffer(blob, dtype="<i4", count=cnt, offset=off).astype(np.int64)

    def dot_q4_mat(w_off: int, x: np.ndarray, out_dim: int, in_dim: int) -> np.ndarray:
        nb = in_dim // BLK_SIZE
        raw = np.frombuffer(blob, dtype=np.uint8, count=out_dim * nb * BLK_BYTES, offset=w_off).reshape(out_dim, nb, BLK_BYTES)
        sc = (raw[:, :, 0].astype(np.int64) + raw[:, :, 1].astype(np.int64) * 256)
        nib = raw[:, :, 2:]
        lo = (nib & 0xF).astype(np.int64) - 8
        hi = (nib >> 4).astype(np.int64) - 8
        w = np.empty((out_dim, nb, BLK_SIZE), dtype=np.int64)
        w[:, :, 0::2] = lo
        w[:, :, 1::2] = hi
        xr = x.reshape(1, nb, BLK_SIZE)
        blk_acc = np.sum(w * xr, axis=2)
        row_acc = np.sum(blk_acc * sc, axis=1)
        return np.trunc(row_acc / Q15).astype(np.int64)

    def ln(x: np.ndarray, wo: int, bo: int) -> np.ndarray:
        m = trunc(int(x.sum()), D_MODEL)
        df = x - m
        std = math.isqrt(trunc(int((df * df).sum()), D_MODEL) + 168)
        norm = np.trunc((df * 4096) / std).astype(np.int64)
        return np.trunc((norm * rd_i32_arr(wo, D_MODEL)) / 4096).astype(np.int64) + rd_i32_arr(bo, D_MODEL)

    def exp12(d: int) -> int:
        if d <= -45056:
            return 0
        k = (-d) // 2839
        r = d + k * 2839
        t3 = 4096 + trunc(r, 4)
        t2 = 4096 + trunc(r * t3, 3 * 4096)
        t1 = 4096 + trunc(r * t2, 2 * 4096)
        er = 4096 + trunc(r * t1, 4096)
        return er >> k

    def gelu12(gv: int) -> int:
        if gv <= -16384:
            return 0
        if gv >= 16384:
            return gv
        x2 = trunc(gv * gv, 4096)
        x3 = trunc(x2 * gv, 4096)
        u = trunc(3268 * (gv + trunc(183 * x3, 4096)), 4096)
        if u <= -12288:
            th = -4096
        elif u >= 12288:
            th = 4096
        else:
            u2 = trunc(u * u, 4096)
            th = max(-4096, min(4096, trunc(u * (110592 + u2), 110592 + 9 * u2)))
        return trunc(gv * (4096 + th), 8192)

    v_gelu = np.vectorize(gelu12)
    caches = [[[], []] for _ in range(N_LAYERS)]
    wte_u8 = np.frombuffer(blob, dtype=np.uint8, count=VOCAB_SIZE * D_MODEL, offset=off_wte).reshape(VOCAB_SIZE, D_MODEL).astype(np.int64) - 128
    wte_s = rd_i32_arr(off_wte_s, VOCAB_SIZE)

    def fwd(tok: int, pos: int) -> int:
        x = np.trunc((wte_u8[tok] * 4096 * wte_s[tok]) / (1 << 24)).astype(np.int64) + rd_i32_arr(off_wpe + pos * D_MODEL * 4, D_MODEL)

        for l in range(N_LAYERS):
            lb = layers_base + l * layer_stride
            xb = ln(x, lb + rels[0], lb + rels[1])
            qkv = dot_q4_mat(lb + rels[2], xb, 3 * D_MODEL, D_MODEL) + rd_i32_arr(lb + rels[3], 3 * D_MODEL)
            q, k, vv = qkv[:D_MODEL], qkv[D_MODEL : 2 * D_MODEL], qkv[2 * D_MODEL :]
            caches[l][0].append(k)
            caches[l][1].append(vv)
            att = np.zeros(D_MODEL, dtype=np.int64)
            for h in range(N_HEADS):
                o = h * H_DIM
                qh = q[o : o + H_DIM]
                ks = np.stack([kt[o : o + H_DIM] for kt in caches[l][0]])
                vs = np.stack([vt[o : o + H_DIM] for vt in caches[l][1]])
                sc_arr = np.trunc((ks @ qh) / 32768).astype(np.int64)
                mx = int(sc_arr.max())
                ex = np.array([exp12(int(s) - mx) for s in sc_arr], dtype=np.int64)
                pr = np.trunc((ex * 4096) / int(ex.sum())).astype(np.int64)
                att[o : o + H_DIM] = np.trunc((pr @ vs) / 4096).astype(np.int64)
            x = x + dot_q4_mat(lb + rels[4], att, D_MODEL, D_MODEL) + rd_i32_arr(lb + rels[5], D_MODEL)
            xb2 = ln(x, lb + rels[6], lb + rels[7])
            hb = v_gelu(dot_q4_mat(lb + rels[8], xb2, D_FF, D_MODEL) + rd_i32_arr(lb + rels[9], D_FF))
            x = x + dot_q4_mat(lb + rels[10], hb, D_MODEL, D_FF) + rd_i32_arr(lb + rels[11], D_MODEL)
        xf = ln(x, off_lnf_w, off_lnf_b)
        logits = np.trunc(((wte_u8 @ xf) * wte_s) / (1 << 24)).astype(np.int64)
        return int(np.argmax(logits))

    pb = prompt.encode("utf-8")
    p = 0
    toks = []
    while p < len(pb):
        best_t, best_l = 0, 0
        for tid, tb in enumerate(id_to_bytes):
            if len(tb) > best_l and pb[p : p + len(tb)] == tb:
                best_t, best_l = tid, len(tb)
        toks.append(best_t)
        p += best_l
    nt = 0
    for pos, tk in enumerate(toks):
        nt = fwd(tk, pos)
    out_bytes = bytearray()
    pos = len(toks)
    for g in range(GEN_TOKS):
        out_bytes.extend(id_to_bytes[nt])
        if g >= GEN_TOKS - 1 or pos >= T_MAX - 1:
            break
        nt = fwd(nt, pos)
        pos += 1
    return (pb + out_bytes).decode("utf-8")


def main() -> None:
    st_path = MODEL_DIR / "model.safetensors"
    vocab_path = MODEL_DIR / "vocab.json"
    download_file(f"{HF_BASE}/vocab.json", vocab_path)
    download_file(f"{HF_BASE}/model.safetensors", st_path)

    t0 = time.time()
    print("Quantizing OpenAI GPT-2 (124M) -> Q4_0 (group-32, 4-bit)...", flush=True)
    tensors = load_safetensors(st_path)
    id_to_bytes = load_id_to_bytes(vocab_path)
    blob, hdr = pack_q4_blob(tensors, id_to_bytes)
    print(f"Packed Q4_0 modelBS: {len(blob) / (1 << 20):.2f} MiB ({time.time() - t0:.2f}s)")

    ast = build_pure_gpt2_q4_ast(blob, hdr)
    flat_bytes = encode_flat_program(ast, (1, 1, 0))
    dst = Path("examples/gpt2_q4.flat")
    dst.write_bytes(flat_bytes)
    print(f"Wrote {dst} ({len(flat_bytes) / (1 << 20):.2f} MiB)")

    print("Running NumPy Q4_0 parity check (16 tokens)...", flush=True)
    ref = py_q4_verify(blob, hdr, id_to_bytes, "In a shocking finding, scientists discovered a herd of unicorns living in a remote")
    print(f"NumPy Q4_0 reference:\n  {ref!r}")


if __name__ == "__main__":
    main()
