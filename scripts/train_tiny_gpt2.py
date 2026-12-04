#!/usr/bin/env python3
"""Train a small GPT-2 (D=32, 2L, 4H, FF=128, V=65, T=64) on Tiny Shakespeare
and emit a 100% pure, zero-FFI UPLC 1.1.0 function (lam prompt ...) with
all quantized weights embedded directly as ByteString constants.

Usage:
  uv run --offline --with torch --with numpy scripts/train_tiny_gpt2.py
"""

from __future__ import annotations

import math
import struct
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Union

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

DATA_URL = "https://raw.githubusercontent.com/karpathy/char-rnn/master/data/tinyshakespeare/input.txt"
DATA_PATH = Path("models/tinyshakespeare.txt")

D_MODEL = 32
N_LAYERS = 2
N_HEADS = 4
H_DIM = 8
D_FF = 128
CTX_LEN = 64
MAX_PROMPT = 32
GEN_CHARS = 48

Q12 = 4096
Q24 = 16777216


# --- Tiny-Shakespeare GPT-2 PyTorch Model ---
class Block(nn.Module):
    def __init__(self) -> None:
        super().__init__()
        self.ln1 = nn.LayerNorm(D_MODEL)
        self.c_attn = nn.Linear(D_MODEL, 3 * D_MODEL)
        self.c_proj = nn.Linear(D_MODEL, D_MODEL)
        self.ln2 = nn.LayerNorm(D_MODEL)
        self.c_fc = nn.Linear(D_MODEL, D_FF)
        self.mlp_proj = nn.Linear(D_FF, D_MODEL)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        B, T, C = x.shape
        h = self.ln1(x)
        q, k, v = self.c_attn(h).split(C, dim=-1)
        q = q.view(B, T, N_HEADS, H_DIM).transpose(1, 2)
        k = k.view(B, T, N_HEADS, H_DIM).transpose(1, 2)
        v = v.view(B, T, N_HEADS, H_DIM).transpose(1, 2)
        att = (q @ k.transpose(-2, -1)) * (1.0 / math.sqrt(H_DIM))
        mask = torch.tril(torch.ones(T, T, device=x.device, dtype=torch.bool))
        att = att.masked_fill(~mask, float("-inf"))
        att = F.softmax(att, dim=-1)
        y = (att @ v).transpose(1, 2).contiguous().view(B, T, C)
        x = x + self.c_proj(y)
        h2 = self.ln2(x)
        x = x + self.mlp_proj(F.gelu(self.c_fc(h2), approximate="tanh"))
        return x


class TinyGPT2(nn.Module):
    def __init__(self, vocab_size: int) -> None:
        super().__init__()
        self.wte = nn.Embedding(vocab_size, D_MODEL)
        self.wpe = nn.Embedding(CTX_LEN, D_MODEL)
        self.blocks = nn.ModuleList([Block() for _ in range(N_LAYERS)])
        self.ln_f = nn.LayerNorm(D_MODEL)

    def forward(self, idx: torch.Tensor, targets: torch.Tensor | None = None):
        B, T = idx.shape
        pos = torch.arange(T, device=idx.device)
        x = self.wte(idx) + self.wpe(pos)
        for blk in self.blocks:
            x = blk(x)
        x = self.ln_f(x)
        logits = x @ self.wte.weight.t()
        loss = None
        if targets is not None:
            loss = F.cross_entropy(logits.view(-1, logits.size(-1)), targets.view(-1))
        return logits, loss


def train_model() -> tuple[TinyGPT2, str]:
    if not DATA_PATH.exists():
        DATA_PATH.parent.mkdir(parents=True, exist_ok=True)
        print(f"Downloading {DATA_URL} -> {DATA_PATH}...", flush=True)
        urllib.request.urlretrieve(DATA_URL, DATA_PATH)

    text = DATA_PATH.read_text("utf-8")
    chars = "".join(sorted(set(text)))
    assert len(chars) == 65 and chars[1] == " ", f"Unexpected TinyShakespeare vocab: {chars!r}"
    stoi = {c: i for i, c in enumerate(chars)}
    data = torch.tensor([stoi[c] for c in text], dtype=torch.long)
    n = int(0.9 * len(data))
    train_data, val_data = data[:n], data[n:]

    torch.manual_seed(42)
    device = torch.device("mps" if torch.backends.mps.is_available() else "cpu")
    model = TinyGPT2(len(chars)).to(device)
    opt = torch.optim.AdamW(model.parameters(), lr=5e-3, weight_decay=0.01)

    steps = 3000
    batch_size = 64
    t0 = time.time()
    for step in range(1, steps + 1):
        ix = torch.randint(len(train_data) - CTX_LEN - 1, (batch_size,))
        xb = torch.stack([train_data[i : i + CTX_LEN] for i in ix]).to(device)
        yb = torch.stack([train_data[i + 1 : i + 1 + CTX_LEN] for i in ix]).to(device)
        lr = 5e-4 + 0.5 * (5e-3 - 5e-4) * (1.0 + math.cos(math.pi * step / steps))
        for g in opt.param_groups:
            g["lr"] = lr
        _, loss = model(xb, yb)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
        opt.step()
        if step % 600 == 0 or step == 1:
            model.eval()
            with torch.no_grad():
                vix = torch.randint(len(val_data) - CTX_LEN - 1, (batch_size,))
                vx = torch.stack([val_data[i : i + CTX_LEN] for i in vix]).to(device)
                vy = torch.stack([val_data[i + 1 : i + 1 + CTX_LEN] for i in vix]).to(device)
                _, vloss = model(vx, vy)
            model.train()
            print(f"  step {step:4d}/{steps}: train={loss.item():.4f} val={vloss.item():.4f} ({time.time() - t0:.1f}s)", flush=True)

    model.eval().cpu()
    return model, chars


# --- Quantization into Compact Plutus ByteStrings ---
def quant_rows_u8(arr: np.ndarray) -> tuple[bytes, np.ndarray]:
    """Per-row symmetric int8 stored biased by +128 (u8) so UPLC uses indexByteString - 128."""
    max_abs = np.max(np.abs(arr), axis=1)
    step = np.where(max_abs > 1e-8, max_abs / 127.0, 1e-8)
    q = np.clip(np.rint(arr / step[:, None]), -127, 127).astype(np.int32)
    u = (q + 128).astype(np.uint8).tobytes()
    s_q24 = np.rint(step * Q24).astype(np.int32)
    return u, s_q24


def quant_q12(arr: np.ndarray) -> np.ndarray:
    return np.rint(arr * Q12).astype(np.int32)


def pack_tensors(model: TinyGPT2) -> tuple[bytes, bytes, dict[str, int]]:
    sd = {k: v.detach().numpy().astype(np.float32) for k, v in model.state_dict().items()}
    wbuf = bytearray()
    p_ints: list[int] = []
    offs: dict[str, int] = {}

    def add_w(name: str, arr: np.ndarray) -> None:
        ub, s = quant_rows_u8(arr)
        offs[f"{name}_w"] = len(wbuf)
        wbuf.extend(ub)
        offs[f"{name}_s"] = len(p_ints)
        p_ints.extend(s.tolist())

    def add_p(name: str, arr: np.ndarray) -> None:
        offs[name] = len(p_ints)
        p_ints.extend(quant_q12(arr).tolist())

    add_w("wte", sd["wte.weight"])
    add_w("wpe", sd["wpe.weight"])
    for l in range(N_LAYERS):
        add_p(f"l{l}_ln1_w", sd[f"blocks.{l}.ln1.weight"])
        add_p(f"l{l}_ln1_b", sd[f"blocks.{l}.ln1.bias"])
        add_w(f"l{l}_attn", sd[f"blocks.{l}.c_attn.weight"])
        add_p(f"l{l}_attn_b", sd[f"blocks.{l}.c_attn.bias"])
        add_w(f"l{l}_proj", sd[f"blocks.{l}.c_proj.weight"])
        add_p(f"l{l}_proj_b", sd[f"blocks.{l}.c_proj.bias"])
        add_p(f"l{l}_ln2_w", sd[f"blocks.{l}.ln2.weight"])
        add_p(f"l{l}_ln2_b", sd[f"blocks.{l}.ln2.bias"])
        add_w(f"l{l}_fc", sd[f"blocks.{l}.c_fc.weight"])
        add_p(f"l{l}_fc_b", sd[f"blocks.{l}.c_fc.bias"])
        add_w(f"l{l}_mlp", sd[f"blocks.{l}.mlp_proj.weight"])
        add_p(f"l{l}_mlp_b", sd[f"blocks.{l}.mlp_proj.bias"])
    add_p("lnf_w", sd["ln_f.weight"])
    add_p("lnf_b", sd["ln_f.bias"])

    # Big-endian signed i32 param ByteString
    pbuf = struct.pack(f">{len(p_ints)}i", *p_ints)
    return bytes(wbuf), pbuf, offs


# --- UPLC 1.1.0 AST Builder ---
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
class ConUnit:
    pass


@dataclass(frozen=True)
class BuiltinNode:
    name: str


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


Node = Union[Var, ConInt, ConBool, ConBytes, ConUnit, BuiltinNode, Force, Delay, Lam, App, ConstrNode, CaseNode, ErrorNode]


def v(n: str) -> Node:
    return Var(n)


def ci(n: int) -> Node:
    return ConInt(n)


def cb(b: bool) -> Node:
    return ConBool(b)


def cbs(b: bytes) -> Node:
    return ConBytes(b)


def bi(n: str) -> Node:
    return BuiltinNode(n)


def lam(p: str, body: Node) -> Node:
    assert p[0].isalpha(), p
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


def idx_bs(bs: Node, i: Node) -> Node:
    return apps(bi("indexByteString"), bs, i)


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


def build_tiny_gpt2_uplc(wbuf: bytes, pbuf: bytes, chars: str, offs: dict[str, int]) -> Node:
    V = len(chars)
    layer_stride_w = offs["l1_attn_w"] - offs["l0_attn_w"]
    layer_stride_p = offs["l1_ln1_w"] - offs["l0_ln1_w"]

    # Read biased-i8 weight from embedded weightsBS
    def w_i8(off_expr: Node) -> Node:
        return sub(idx_bs(v("weightsBS"), off_expr), ci(128))

    # Read big-endian i32 from embedded paramsBS at index idx
    read_p32_body = let_many(
        [
            ("pb", mul(v("pi"), ci(4))),
            ("b0", idx_bs(v("paramsBS"), v("pb"))),
            ("b1", idx_bs(v("paramsBS"), add(v("pb"), ci(1)))),
            ("b2", idx_bs(v("paramsBS"), add(v("pb"), ci(2)))),
            ("b3", idx_bs(v("paramsBS"), add(v("pb"), ci(3)))),
            ("raw", add(mul(add(mul(add(mul(v("b0"), ci(256)), v("b1")), ci(256)), v("b2")), ci(256)), v("b3"))),
        ],
        if_(le(ci(2147483648), v("raw")), sub(v("raw"), ci(4294967296)), v("raw")),
    )

    isqrt_body = if_(
        le(v("qn"), ci(0)),
        ci(0),
        let(
            "g0",
            if_(lt(v("qn"), ci(16384)), ci(128), if_(lt(v("qn"), ci(262144)), ci(512), if_(lt(v("qn"), ci(4194304)), ci(2048), ci(16384)))),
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

    # Pure-list helpers
    # vecAdd(xs, ys)
    vec_add_body = z_loop(
        "vaL",
        ["xs", "ys", "acc"],
        case(v("xs"), apps(v("listRev"), v("acc"), NIL), lams(["xh", "xt"], case(v("ys"), ErrorNode(), lams(["yh", "yt"], apps(v("vaL"), v("xt"), v("yt"), cons(add(v("xh"), v("yh")), v("acc"))))))),
        [v("vaA"), v("vaB"), NIL],
    )

    list_rev_body = z_loop(
        "lrL",
        ["xs", "acc"],
        case(v("xs"), v("acc"), lams(["hd", "tl"], apps(v("lrL"), v("tl"), cons(v("hd"), v("acc"))))),
        [v("lrXs"), v("lrAcc")],
    )

    # LayerNorm(xList, wPIdx, bPIdx) -> List Int (length 32)
    layernorm_body = let_many(
        [
            (
                "lnSum",
                z_loop("lsL", ["xs", "acc"], case(v("xs"), v("acc"), lams(["hd", "tl"], apps(v("lsL"), v("tl"), add(v("acc"), v("hd"))))), [v("lnX"), ci(0)]),
            ),
            ("lnMean", quot(v("lnSum"), ci(D_MODEL))),
            (
                "lnVarSum",
                z_loop(
                    "lvL",
                    ["xs", "acc"],
                    case(v("xs"), v("acc"), lams(["hd", "tl"], let("df", sub(v("hd"), v("lnMean")), apps(v("lvL"), v("tl"), add(v("acc"), mul(v("df"), v("df"))))))),
                    [v("lnX"), ci(0)],
                ),
            ),
            ("lnStd", app(v("isqrt"), add(quot(v("lnVarSum"), ci(D_MODEL)), ci(168)))),
            ("rx", apps(v("listRev"), v("lnX"), NIL)),
        ],
        # Walk reversed input from c = D_MODEL-1 down to 0 and cons directly in forward order!
        z_loop(
            "lnOutL",
            ["xs", "ciIdx", "acc"],
            case(
                v("xs"),
                v("acc"),
                lams(
                    ["hd", "tl"],
                    let_many(
                        [
                            ("norm", quot(mul(sub(v("hd"), v("lnMean")), ci(4096)), v("lnStd"))),
                            ("lw", app(v("p32"), add(v("lnW"), v("ciIdx")))),
                            ("lb", app(v("p32"), add(v("lnB"), v("ciIdx")))),
                            ("y", add(quot(mul(v("norm"), v("lw")), ci(4096)), v("lb"))),
                        ],
                        apps(v("lnOutL"), v("tl"), sub(v("ciIdx"), ci(1)), cons(v("y"), v("acc"))),
                    ),
                ),
            ),
            [v("rx"), ci(D_MODEL - 1), NIL],
        ),
    )

    # Pure dot product between weight slice at wOff and list xs
    dot_w_body = z_loop(
        "dwL",
        ["xs", "wo", "acc"],
        case(v("xs"), v("acc"), lams(["hd", "tl"], apps(v("dwL"), v("tl"), add(v("wo"), ci(1)), add(v("acc"), mul(w_i8(v("wo")), v("hd")))))),
        [v("dwX"), v("dwOff"), ci(0)],
    )

    # MatVec(xList, wOff, sIdx, bIdx, outDim, inDim) -> builds list backwards from o=outDim-1..0
    matvec_body = z_loop(
        "mvL",
        ["o", "wRow", "acc"],
        if_(
            lt(v("o"), ci(0)),
            v("acc"),
            let_many(
                [
                    ("da", apps(v("dotW"), v("mvX"), v("wRow"))),
                    ("sc", app(v("p32"), add(v("mvS"), v("o")))),
                    ("biVal", app(v("p32"), add(v("mvB"), v("o")))),
                    ("y", add(quot(mul(v("da"), v("sc")), ci(Q24)), v("biVal"))),
                ],
                apps(v("mvL"), sub(v("o"), ci(1)), sub(v("wRow"), v("mvIn")), cons(v("y"), v("acc"))),
            ),
        ),
        [sub(v("mvOut"), ci(1)), add(v("mvW"), mul(sub(v("mvOut"), ci(1)), v("mvIn"))), NIL],
    )

    # Split list of 96 into Pair (List 32 Q, Pair (List 32 K, List 32 V)) cleanly via takeN
    take_rev_body = z_loop(
        "trL",
        ["xs", "k", "acc"],
        if_(
            le(v("k"), ci(0)),
            pair(apps(v("listRev"), v("acc"), NIL), v("xs")),
            case(v("xs"), ErrorNode(), lams(["hd", "tl"], apps(v("trL"), v("tl"), sub(v("k"), ci(1)), cons(v("hd"), v("acc"))))),
        ),
        [v("trXs"), v("trN"), NIL],
    )

    # Split a 32-elem list into Constr 0 h0 h1 h2 h3 (4 lists of 8)
    split4_body = case(
        apps(v("takeSplit"), v("sp32"), ci(8)),
        lams(
            ["h0", "r1"],
            case(
                apps(v("takeSplit"), v("r1"), ci(8)),
                lams(
                    ["h1", "r2"],
                    case(apps(v("takeSplit"), v("r2"), ci(8)), lams(["h2", "h3"], constr(0, v("h0"), v("h1"), v("h2"), v("h3")))),
                ),
            ),
        ),
    )

    # Dot product of two 8-elem lists
    dot_vecs_body = z_loop(
        "dvL",
        ["xs", "ys", "acc"],
        case(v("xs"), v("acc"), lams(["xh", "xt"], case(v("ys"), ErrorNode(), lams(["yh", "yt"], apps(v("dvL"), v("xt"), v("yt"), add(v("acc"), mul(v("xh"), v("yh")))))))),
        [v("dvA"), v("dvB"), ci(0)],
    )

    # Accumulate accVec += w * valVec (both 8-elem lists)
    add_scaled_body = z_loop(
        "asL",
        ["axs", "vxs", "acc"],
        case(v("axs"), apps(v("listRev"), v("acc"), NIL), lams(["ah", "at"], case(v("vxs"), ErrorNode(), lams(["vh", "vt"], apps(v("asL"), v("at"), v("vt"), cons(add(v("ah"), mul(v("asW"), v("vh"))), v("acc"))))))),
        [v("asAcc"), v("asV"), NIL],
    )

    zeros8 = NIL
    for _ in range(8):
        zeros8 = cons(ci(0), zeros8)

    # Single-head causal attention over cached head-lists (list of 8-elem K, list of 8-elem V) -> 8-elem output list
    def attn_head_fn() -> Node:
        return lams(
            ["qh", "khList", "vhList"],
            let_many(
                [
                    # 1) Scores & max (scaled by 1 / (4096 * sqrt(8)) -> 11585)
                    (
                        "scRes",
                        z_loop(
                            "ahScL",
                            ["ks", "scAcc", "mx"],
                            case(
                                v("ks"),
                                pair(apps(v("listRev"), v("scAcc"), NIL), v("mx")),
                                lams(
                                    ["kh", "ktl"],
                                    let_many(
                                        [
                                            ("sval", quot(apps(v("dotVecs"), v("qh"), v("kh")), ci(11585))),
                                            ("nmx", if_(lt(v("mx"), v("sval")), v("sval"), v("mx"))),
                                        ],
                                        apps(v("ahScL"), v("ktl"), cons(v("sval"), v("scAcc")), v("nmx")),
                                    ),
                                ),
                            ),
                            [v("khList"), NIL, ci(-1000000000)],
                        ),
                    ),
                ],
                case(
                    v("scRes"),
                    lams(
                        ["scores", "maxS"],
                        case(
                            z_loop(
                                "ahExL",
                                ["scs", "eAcc", "sumE"],
                                case(
                                    v("scs"),
                                    pair(apps(v("listRev"), v("eAcc"), NIL), v("sumE")),
                                    lams(
                                        ["sh", "stl"],
                                        let("ev", app(v("expQ12"), sub(v("sh"), v("maxS"))), apps(v("ahExL"), v("stl"), cons(v("ev"), v("eAcc")), add(v("sumE"), v("ev")))),
                                    ),
                                ),
                                [v("scores"), NIL, ci(0)],
                            ),
                            lams(
                                ["exps", "sumE"],
                                let(
                                    "rawOut",
                                    z_loop(
                                        "ahSumL",
                                        ["es", "vs", "oAcc"],
                                        case(
                                            v("es"),
                                            v("oAcc"),
                                            lams(
                                                ["eh", "etl"],
                                                case(
                                                    v("vs"),
                                                    ErrorNode(),
                                                    lams(
                                                        ["vh", "vtl"],
                                                        let("pw", quot(mul(v("eh"), ci(4096)), v("sumE")), apps(v("ahSumL"), v("etl"), v("vtl"), apps(v("addScaled"), v("oAcc"), v("vh"), v("pw")))),
                                                    ),
                                                ),
                                            ),
                                        ),
                                        [v("exps"), v("vhList"), zeros8],
                                    ),
                                    z_loop(
                                        "ahDvL",
                                        ["xs", "acc"],
                                        case(v("xs"), apps(v("listRev"), v("acc"), NIL), lams(["xh", "xt"], apps(v("ahDvL"), v("xt"), cons(quot(v("xh"), ci(4096)), v("acc"))))),
                                        [v("rawOut"), NIL],
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        )

    # Concatenate list4 (a, b, c, d) -> single list
    concat2_body = z_loop(
        "c2L",
        ["rxs", "acc"],
        case(v("rxs"), v("acc"), lams(["hd", "tl"], apps(v("c2L"), v("tl"), cons(v("hd"), v("acc"))))),
        [apps(v("listRev"), v("c2A"), NIL), v("c2B")],
    )

    # Extract h-th element (0..3) from a 4-field Constr 0
    def get_h4(c_expr: Node, h_idx: int) -> Node:
        names = ["g0", "g1", "g2", "g3"]
        return case(c_expr, lams(names, v(names[h_idx])))

    # Build list of head `h` from cache of Constr 0 entries `[k4, v4, ...]`
    # Actually let each layer's KV cache entry be `Pair k4 v4` (`List (Pair k4 v4)`).
    # One pass splits into Pair (list of k_h, list of v_h) for head `h`!
    def extract_hv_list(cache_var: str, h_idx: int) -> Node:
        return z_loop(
            f"ehL{h_idx}",
            ["cs", "kAcc", "vAcc"],
            case(
                v("cs"),
                pair(apps(v("listRev"), v("kAcc"), NIL), apps(v("listRev"), v("vAcc"), NIL)),
                lams(
                    ["entry", "ctl"],
                    case(
                        v("entry"),
                        lams(
                            ["k4", "v4"],
                            apps(v(f"ehL{h_idx}"), v("ctl"), cons(get_h4(v("k4"), h_idx), v("kAcc")), cons(get_h4(v("v4"), h_idx), v("vAcc"))),
                        ),
                    ),
                ),
            ),
            [v(cache_var), NIL, NIL],
        )

    # Block forward: blockStep(x, kvCache, wBase, pBase) -> Pair nextX nextKvCache
    block_step_body = let_many(
        [
            ("ln1W", v("bkP")),
            ("ln1B", add(v("bkP"), ci(D_MODEL))),
            ("attnS", add(v("bkP"), ci(2 * D_MODEL))),
            ("attnB", add(v("bkP"), ci(2 * D_MODEL + 3 * D_MODEL))),
            ("projS", add(v("bkP"), ci(2 * D_MODEL + 6 * D_MODEL))),
            ("projB", add(v("bkP"), ci(2 * D_MODEL + 6 * D_MODEL + D_MODEL))),
            ("ln2W", add(v("bkP"), ci(2 * D_MODEL + 8 * D_MODEL))),
            ("ln2B", add(v("bkP"), ci(3 * D_MODEL + 8 * D_MODEL))),
            ("fcS", add(v("bkP"), ci(4 * D_MODEL + 8 * D_MODEL))),
            ("fcB", add(v("bkP"), ci(4 * D_MODEL + 8 * D_MODEL + D_FF))),
            ("mlpS", add(v("bkP"), ci(4 * D_MODEL + 8 * D_MODEL + 2 * D_FF))),
            ("mlpB", add(v("bkP"), ci(5 * D_MODEL + 8 * D_MODEL + 2 * D_FF))),
            ("attnW", v("bkW")),
            ("projW", add(v("bkW"), ci(3 * D_MODEL * D_MODEL))),
            ("fcW", add(v("bkW"), ci(4 * D_MODEL * D_MODEL))),
            ("mlpW", add(v("bkW"), ci(4 * D_MODEL * D_MODEL + D_FF * D_MODEL))),
            ("xb1", apps(v("layerNorm"), v("bkX"), v("ln1W"), v("ln1B"))),
            ("qkv", apps(v("matvec"), v("xb1"), v("attnW"), v("attnS"), v("attnB"), ci(3 * D_MODEL), ci(D_MODEL))),
        ],
        case(
            apps(v("takeSplit"), v("qkv"), ci(D_MODEL)),
            lams(
                ["qVec", "kvRest"],
                case(
                    apps(v("takeSplit"), v("kvRest"), ci(D_MODEL)),
                    lams(
                        ["kVec", "vVec"],
                        let_many(
                            [
                                ("q4", app(v("split4"), v("qVec"))),
                                ("k4", app(v("split4"), v("kVec"))),
                                ("v4", app(v("split4"), v("vVec"))),
                                ("nCache", cons(pair(v("k4"), v("v4")), v("bkCache"))),
                                ("o0", case(extract_hv_list("nCache", 0), lams(["kl", "vl"], apps(v("attnHead"), get_h4(v("q4"), 0), v("kl"), v("vl"))))),
                                ("o1", case(extract_hv_list("nCache", 1), lams(["kl", "vl"], apps(v("attnHead"), get_h4(v("q4"), 1), v("kl"), v("vl"))))),
                                ("o2", case(extract_hv_list("nCache", 2), lams(["kl", "vl"], apps(v("attnHead"), get_h4(v("q4"), 2), v("kl"), v("vl"))))),
                                ("o3", case(extract_hv_list("nCache", 3), lams(["kl", "vl"], apps(v("attnHead"), get_h4(v("q4"), 3), v("kl"), v("vl"))))),
                                ("attVec", apps(v("concat2"), v("o0"), apps(v("concat2"), v("o1"), apps(v("concat2"), v("o2"), v("o3"))))),
                                ("x1", apps(v("vecAdd"), v("bkX"), apps(v("matvec"), v("attVec"), v("projW"), v("projS"), v("projB"), ci(D_MODEL), ci(D_MODEL)))),
                                ("xb2", apps(v("layerNorm"), v("x1"), v("ln2W"), v("ln2B"))),
                                ("hbRaw", apps(v("matvec"), v("xb2"), v("fcW"), v("fcS"), v("fcB"), ci(D_FF), ci(D_MODEL))),
                                (
                                    "hbGelu",
                                    z_loop(
                                        "glMap",
                                        ["xs", "acc"],
                                        case(v("xs"), apps(v("listRev"), v("acc"), NIL), lams(["xh", "xt"], apps(v("glMap"), v("xt"), cons(app(v("geluQ12"), v("xh")), v("acc"))))),
                                        [v("hbRaw"), NIL],
                                    ),
                                ),
                                ("x2", apps(v("vecAdd"), v("x1"), apps(v("matvec"), v("hbGelu"), v("mlpW"), v("mlpS"), v("mlpB"), ci(D_MODEL), ci(D_FF)))),
                            ],
                            pair(v("x2"), v("nCache")),
                        ),
                    ),
                ),
            ),
        ),
    )

    # Token embedding at (tok, pos) -> List Int (length 32)
    embed_body = let_many(
        [
            ("teWOff", add(ci(offs["wte_w"]), mul(v("emTok"), ci(D_MODEL)))),
            ("teSc", app(v("p32"), add(ci(offs["wte_s"]), v("emTok")))),
            ("peWOff", add(ci(offs["wpe_w"]), mul(v("emPos"), ci(D_MODEL)))),
            ("peSc", app(v("p32"), add(ci(offs["wpe_s"]), v("emPos")))),
        ],
        z_loop(
            "emL",
            ["c", "acc"],
            if_(
                lt(v("c"), ci(0)),
                v("acc"),
                let_many(
                    [
                        ("tv", quot(mul(mul(w_i8(add(v("teWOff"), v("c"))), ci(4096)), v("teSc")), ci(Q24))),
                        ("pv", quot(mul(mul(w_i8(add(v("peWOff"), v("c"))), ci(4096)), v("peSc")), ci(Q24))),
                    ],
                    apps(v("emL"), sub(v("c"), ci(1)), cons(add(v("tv"), v("pv")), v("acc"))),
                ),
            ),
            [ci(D_MODEL - 1), NIL],
        ),
    )

    # Full forward step(tok, pos, cachesPair) -> Pair nextTok nextCachesPair
    step_body = let(
        "x0",
        apps(v("embed"), v("stTok"), v("stPos")),
        case(
            v("stCaches"),
            lams(
                ["c0", "c1"],
                case(
                    apps(v("blockStep"), v("x0"), v("c0"), ci(offs["l0_attn_w"]), ci(offs["l0_ln1_w"])),
                    lams(
                        ["x1", "nc0"],
                        case(
                            apps(v("blockStep"), v("x1"), v("c1"), ci(offs["l1_attn_w"]), ci(offs["l1_ln1_w"])),
                            lams(
                                ["x2", "nc1"],
                                let(
                                    "xf",
                                    apps(v("layerNorm"), v("x2"), ci(offs["lnf_w"]), ci(offs["lnf_b"])),
                                    let(
                                        "nextTok",
                                        z_loop(
                                            "lmL",
                                            ["tok", "bestT", "bestL"],
                                            if_(
                                                le(ci(V), v("tok")),
                                                v("bestT"),
                                                let_many(
                                                    [
                                                        ("da", apps(v("dotW"), v("xf"), add(ci(offs["wte_w"]), mul(v("tok"), ci(D_MODEL))))),
                                                        ("logit", quot(mul(v("da"), app(v("p32"), add(ci(offs["wte_s"]), v("tok")))), ci(Q24))),
                                                        ("bt", lt(v("bestL"), v("logit"))),
                                                    ],
                                                    apps(v("lmL"), add(v("tok"), ci(1)), if_(v("bt"), v("tok"), v("bestT")), if_(v("bt"), v("logit"), v("bestL"))),
                                                ),
                                            ),
                                            [ci(0), ci(0), ci(-1000000000)],
                                        ),
                                        pair(v("nextTok"), pair(v("nc0"), v("nc1"))),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )

    # Encode ASCII byte -> vocab index (fallback 1 = ' ')
    byte_to_tok_body = z_loop(
        "btL",
        ["vi"],
        if_(
            le(ci(V), v("vi")),
            ci(1),
            if_(eq(idx_bs(v("vocabBS"), v("vi")), v("btByte")), v("vi"), apps(v("btL"), add(v("vi"), ci(1)))),
        ),
        [ci(0)],
    )

    # Top-level (lam prompt ...)
    prompt_bs = app(bi("encodeUtf8"), v("prompt"))
    main_body = let_many(
        [
            ("pbytes", prompt_bs),
            ("plenFull", app(bi("lengthOfByteString"), v("pbytes"))),
            ("pStart", if_(lt(ci(MAX_PROMPT), v("plenFull")), sub(v("plenFull"), ci(MAX_PROMPT)), ci(0))),
            (
                "pfState",
                if_(
                    le(v("plenFull"), ci(0)),
                    apps(v("step"), ci(0), ci(0), pair(NIL, NIL)),
                    z_loop(
                        "pfL",
                        ["biIdx", "pos", "predT", "caches"],
                        if_(
                            le(v("plenFull"), v("biIdx")),
                            pair(v("predT"), v("caches")),
                            let(
                                "ptok",
                                app(v("byteToTok"), idx_bs(v("pbytes"), v("biIdx"))),
                                case(
                                    apps(v("step"), v("ptok"), v("pos"), v("caches")),
                                    lams(["nt", "nc"], apps(v("pfL"), add(v("biIdx"), ci(1)), add(v("pos"), ci(1)), v("nt"), v("nc"))),
                                ),
                            ),
                        ),
                        [v("pStart"), ci(0), ci(0), pair(NIL, NIL)],
                    ),
                ),
            ),
        ],
        case(
            v("pfState"),
            lams(
                ["firstTok", "initCaches"],
                let(
                    "initPos",
                    sub(v("plenFull"), v("pStart")),
                    let(
                        "genRev",
                        z_loop(
                            "genL",
                            ["gstep", "gtok", "gpos", "gcaches", "gacc"],
                            let(
                                "gbyte",
                                idx_bs(v("vocabBS"), v("gtok")),
                                let(
                                    "nacc",
                                    cons(v("gbyte"), v("gacc")),
                                    if_(
                                        lt(ci(GEN_CHARS - 2), v("gstep")),
                                        v("nacc"),
                                        if_(
                                            le(ci(CTX_LEN - 1), v("gpos")),
                                            v("nacc"),
                                            case(
                                                apps(v("step"), v("gtok"), v("gpos"), v("gcaches")),
                                                lams(["nt", "nc"], apps(v("genL"), add(v("gstep"), ci(1)), v("nt"), add(v("gpos"), ci(1)), v("nc"), v("nacc"))),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                            [ci(0), v("firstTok"), if_(eq(v("initPos"), ci(0)), ci(1), v("initPos")), v("initCaches"), NIL],
                        ),
                        let(
                            "genBS",
                            z_loop(
                                "bsL",
                                ["xs", "acc"],
                                case(v("xs"), v("acc"), lams(["bh", "bt"], apps(v("bsL"), v("bt"), apps(bi("consByteString"), v("bh"), v("acc"))))),
                                [v("genRev"), cbs(b"")],
                            ),
                            app(bi("decodeUtf8"), apps(bi("appendByteString"), v("pbytes"), v("genBS"))),
                        ),
                    ),
                ),
            ),
        ),
    )

    return lam(
        "prompt",
        let_many(
            [
                ("weightsBS", cbs(wbuf)),
                ("paramsBS", cbs(pbuf)),
                ("vocabBS", cbs(chars.encode("ascii"))),
                ("z", z_comb()),
                ("p32", lam("pi", read_p32_body)),
                ("listRev", lams(["lrXs", "lrAcc"], list_rev_body)),
                ("isqrt", lam("qn", isqrt_body)),
                ("expQ12", lam("ed", exp_q12_body)),
                ("geluQ12", lam("gv", gelu_q12_body)),
                ("vecAdd", lams(["vaA", "vaB"], vec_add_body)),
                ("layerNorm", lams(["lnX", "lnW", "lnB"], layernorm_body)),
                ("dotW", lams(["dwX", "dwOff"], dot_w_body)),
                ("matvec", lams(["mvX", "mvW", "mvS", "mvB", "mvOut", "mvIn"], matvec_body)),
                ("takeSplit", lams(["trXs", "trN"], take_rev_body)),
                ("split4", lam("sp32", split4_body)),
                ("dotVecs", lams(["dvA", "dvB"], dot_vecs_body)),
                ("addScaled", lams(["asAcc", "asV", "asW"], add_scaled_body)),
                ("attnHead", attn_head_fn()),
                ("concat2", lams(["c2A", "c2B"], concat2_body)),
                ("blockStep", lams(["bkX", "bkCache", "bkW", "bkP"], block_step_body)),
                ("embed", lams(["emTok", "emPos"], embed_body)),
                ("step", lams(["stTok", "stPos", "stCaches"], step_body)),
                ("byteToTok", lam("btByte", byte_to_tok_body)),
            ],
            main_body,
        ),
    )


# --- UPLC Pretty-Printer ---
def inline_str(n: Node) -> str:
    if isinstance(n, Var):
        return n.name
    if isinstance(n, ConInt):
        return f"(con integer {n.val})"
    if isinstance(n, ConBool):
        return f"(con bool {'True' if n.val else 'False'})"
    if isinstance(n, ConUnit):
        return "(con unit ())"
    if isinstance(n, ConBytes):
        return f"(con bytestring #{n.val.hex()})"
    if isinstance(n, BuiltinNode):
        return f"(builtin {n.name})"
    if isinstance(n, ErrorNode):
        return "(error)"
    if isinstance(n, Force):
        return f"(force {inline_str(n.expr)})"
    if isinstance(n, Delay):
        return f"(delay {inline_str(n.expr)})"
    if isinstance(n, Lam):
        return f"(lam {n.param} {inline_str(n.body)})"
    if isinstance(n, App):
        return f"[{inline_str(n.fn)} {inline_str(n.arg)}]"
    if isinstance(n, ConstrNode):
        parts = " ".join([str(n.tag), *(inline_str(f) for f in n.fields)])
        return f"(constr {parts})"
    if isinstance(n, CaseNode):
        parts = " ".join([inline_str(n.scrut), *(inline_str(b) for b in n.branches)])
        return f"(case {parts})"
    raise TypeError(n)


def inline_len(n: Node, limit: int) -> int | None:
    if isinstance(n, Var):
        l = len(n.name)
    elif isinstance(n, ConInt):
        l = 15 + len(str(n.val))
    elif isinstance(n, ConBool):
        l = 16
    elif isinstance(n, ConUnit):
        l = 13
    elif isinstance(n, ConBytes):
        l = 18 + len(n.val) * 2
    elif isinstance(n, BuiltinNode):
        l = 11 + len(n.name)
    elif isinstance(n, ErrorNode):
        l = 7
    elif isinstance(n, (Force, Delay)):
        sub_l = inline_len(n.expr, limit - 8)
        if sub_l is None:
            return None
        l = 8 + sub_l
    elif isinstance(n, Lam):
        sub_l = inline_len(n.body, limit - 7 - len(n.param))
        if sub_l is None:
            return None
        l = 7 + len(n.param) + sub_l
    elif isinstance(n, App):
        fl = inline_len(n.fn, limit - 3)
        if fl is None:
            return None
        al = inline_len(n.arg, limit - 3 - fl)
        if al is None:
            return None
        l = 3 + fl + al
    elif isinstance(n, ConstrNode):
        l = 10 + len(str(n.tag))
        for f in n.fields:
            fl = inline_len(f, limit - l - 1)
            if fl is None:
                return None
            l += 1 + fl
    elif isinstance(n, CaseNode):
        sl = inline_len(n.scrut, limit - 8)
        if sl is None:
            return None
        l = 7 + sl
        for b in n.branches:
            bl = inline_len(b, limit - l - 1)
            if bl is None:
                return None
            l += 1 + bl
    else:
        return None
    return l if l <= limit else None


def pretty(n: Node, out: list[str], indent: int = 2) -> None:
    if inline_len(n, 84) is not None:
        out.append(inline_str(n))
        return
    pad = " " * indent
    pad_in = " " * (indent + 2)
    if isinstance(n, App) and isinstance(n.fn, Lam):
        out.append(f"[(lam {n.fn.param}\n{pad_in}")
        pretty(n.fn.body, out, indent + 2)
        out.append(f")\n{pad}")
        pretty(n.arg, out, indent)
        out.append("]")
        return
    if isinstance(n, Lam):
        out.append(f"(lam {n.param}\n{pad_in}")
        pretty(n.body, out, indent + 2)
        out.append(")")
        return
    if isinstance(n, Force):
        out.append("(force ")
        pretty(n.expr, out, indent + 2)
        out.append(")")
        return
    if isinstance(n, Delay):
        out.append(f"(delay\n{pad_in}")
        pretty(n.expr, out, indent + 2)
        out.append(")")
        return
    if isinstance(n, App):
        chain: list[Node] = []
        cur: Node = n
        while isinstance(cur, App) and not isinstance(cur.fn, Lam):
            chain.append(cur.arg)
            cur = cur.fn
        chain.reverse()
        for _ in chain:
            out.append("[")
        pretty(cur, out, indent)
        for arg in chain:
            if inline_len(arg, 56) is not None:
                out.append(" ")
                out.append(inline_str(arg))
            else:
                out.append(f"\n{pad_in}")
                pretty(arg, out, indent + 2)
            out.append("]")
        return
    if isinstance(n, ConstrNode):
        out.append(f"(constr {n.tag}")
        for f in n.fields:
            out.append(f"\n{pad_in}")
            pretty(f, out, indent + 2)
        out.append(")")
        return
    if isinstance(n, CaseNode):
        out.append("(case ")
        pretty(n.scrut, out, indent + 2)
        for b in n.branches:
            out.append(f"\n{pad_in}")
            pretty(b, out, indent + 2)
        out.append(")")
        return
    out.append(inline_str(n))


# --- Python Fixed-Point Reference Check ---
def py_q12_verify(wbuf: bytes, pbuf: bytes, chars: str, offs: dict[str, int], prompt: str) -> str:
    params = struct.unpack(f">{len(pbuf) // 4}i", pbuf)

    def trunc(a: int, b: int) -> int:
        return int(a / b)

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

    def ln(x: list[int], wp: int, bp: int) -> list[int]:
        m = trunc(sum(x), D_MODEL)
        vsum = sum((v - m) * (v - m) for v in x)
        std = math.isqrt(trunc(vsum, D_MODEL) + 168)
        return [trunc(trunc((x[i] - m) * 4096, std) * params[wp + i], 4096) + params[bp + i] for i in range(D_MODEL)]

    def matvec(x: list[int], w_off: int, s_p: int, b_p: int, out_d: int, in_d: int) -> list[int]:
        res = []
        for o in range(out_d):
            row = w_off + o * in_d
            acc = sum((wbuf[row + c] - 128) * x[c] for c in range(in_d))
            res.append(trunc(acc * params[s_p + o], Q24) + params[b_p + o])
        return res

    caches = [[[], []], [[], []]]

    def step(tok: int, pos: int) -> int:
        x = [
            trunc((wbuf[offs["wte_w"] + tok * D_MODEL + c] - 128) * 4096 * params[offs["wte_s"] + tok], Q24)
            + trunc((wbuf[offs["wpe_w"] + pos * D_MODEL + c] - 128) * 4096 * params[offs["wpe_s"] + pos], Q24)
            for c in range(D_MODEL)
        ]
        for l in range(N_LAYERS):
            xb = ln(x, offs[f"l{l}_ln1_w"], offs[f"l{l}_ln1_b"])
            qkv = matvec(xb, offs[f"l{l}_attn_w"], offs[f"l{l}_attn_s"], offs[f"l{l}_attn_b"], 3 * D_MODEL, D_MODEL)
            q, k, vv = qkv[:D_MODEL], qkv[D_MODEL : 2 * D_MODEL], qkv[2 * D_MODEL :]
            caches[l][0].append(k)
            caches[l][1].append(vv)
            att = [0] * D_MODEL
            for h in range(N_HEADS):
                o = h * H_DIM
                qh = q[o : o + H_DIM]
                sc = [trunc(sum(qh[i] * kt[o + i] for i in range(H_DIM)), 11585) for kt in caches[l][0]]
                mx = max(sc)
                ex = [exp12(s - mx) for s in sc]
                se = sum(ex)
                out_h = [0] * H_DIM
                for t_idx in range(len(ex)):
                    pw = trunc(ex[t_idx] * 4096, se)
                    for i in range(H_DIM):
                        out_h[i] += pw * caches[l][1][t_idx][o + i]
                for i in range(H_DIM):
                    att[o + i] = trunc(out_h[i], 4096)
            proj = matvec(att, offs[f"l{l}_proj_w"], offs[f"l{l}_proj_s"], offs[f"l{l}_proj_b"], D_MODEL, D_MODEL)
            x = [x[i] + proj[i] for i in range(D_MODEL)]
            xb2 = ln(x, offs[f"l{l}_ln2_w"], offs[f"l{l}_ln2_b"])
            hb = [gelu12(v) for v in matvec(xb2, offs[f"l{l}_fc_w"], offs[f"l{l}_fc_s"], offs[f"l{l}_fc_b"], D_FF, D_MODEL)]
            mp = matvec(hb, offs[f"l{l}_mlp_w"], offs[f"l{l}_mlp_s"], offs[f"l{l}_mlp_b"], D_MODEL, D_FF)
            x = [x[i] + mp[i] for i in range(D_MODEL)]
        xf = ln(x, offs["lnf_w"], offs["lnf_b"])
        best_t, best_l = 0, -10**9
        for t in range(len(chars)):
            row = offs["wte_w"] + t * D_MODEL
            da = sum((wbuf[row + c] - 128) * xf[c] for c in range(D_MODEL))
            lg = trunc(da * params[offs["wte_s"] + t], Q24)
            if lg > best_l:
                best_t, best_l = t, lg
        return best_t

    pb = prompt.encode("utf-8")
    start = max(0, len(pb) - MAX_PROMPT)
    nt = 0
    for pos, b in enumerate(pb[start:]):
        ti = chars.find(chr(b)) if b < 128 else -1
        nt = step(ti if ti >= 0 else 1, pos)
    pos = max(1, len(pb) - start)
    out = bytearray()
    for g in range(GEN_CHARS):
        out.append(ord(chars[nt]))
        if g >= GEN_CHARS - 1 or pos >= CTX_LEN - 1:
            break
        nt = step(nt, pos)
        pos += 1
    return prompt + out.decode("utf-8")


def main() -> None:
    print("Training Tiny-Shakespeare GPT-2 (32D / 2L / 4H / 65V)...", flush=True)
    model, chars = train_model()
    wbuf, pbuf, offs = pack_tensors(model)
    print(f"Packed embedded weights: weightsBS={len(wbuf):,} B, paramsBS={len(pbuf):,} B, vocabBS={len(chars)} B")

    ref_out = py_q12_verify(wbuf, pbuf, chars, offs, "ROMEO:\n")
    print(f"Python Q12 parity sample:\n---\n{ref_out}\n---")

    ast = build_tiny_gpt2_uplc(wbuf, pbuf, chars, offs)
    out: list[str] = ["(program 1.1.0\n  "]
    pretty(ast, out, 2)
    out.append("\n)\n")
    text = "".join(out)
    dst = Path("/Users/sho/fun/uplcane/examples/tiny_gpt2.uplc")
    dst.write_text(text, "utf-8")
    print(f"Wrote {dst} ({len(text):,} bytes, {text.count(chr(10)):,} lines)")


if __name__ == "__main__":
    main()
