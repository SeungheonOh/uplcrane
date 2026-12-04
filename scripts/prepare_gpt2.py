#!/usr/bin/env python3
"""Download official OpenAI GPT-2 (124M) safetensors, quantize to Q8/Q12 binary (gpt2_q8.bin),
optionally encode a custom prompt (prompt.bin), and run a NumPy fixed-point parity check.

Usage:
  uv run --with numpy scripts/prepare_gpt2.py
  uv run --with numpy scripts/prepare_gpt2.py --prompt "The meaning of life is" --max-tokens 32
"""

from __future__ import annotations

import argparse
import json
import os
import struct
import sys
import urllib.request
from pathlib import Path

import numpy as np

HF_BASE = "https://huggingface.co/openai-community/gpt2/resolve/main"
MODEL_DIR = Path("models/gpt2")

D_MODEL = 768
N_LAYERS = 12
N_HEADS = 12
H_DIM = 64
D_FF = 3072
VOCAB_SIZE = 50257
CTX_LEN = 1024

Q12 = 4096
Q24 = 16777216


def download_file(url: str, dst: Path) -> None:
    if dst.exists() and dst.stat().st_size > 0:
        return
    dst.parent.mkdir(parents=True, exist_ok=True)
    print(f"Downloading {url} -> {dst} ...", flush=True)
    tmp = dst.with_suffix(dst.suffix + ".tmp")
    with urllib.request.urlopen(url) as resp, open(tmp, "wb") as f:
        total = int(resp.headers.get("Content-Length", "0"))
        done = 0
        while True:
            chunk = resp.read(1 << 20)
            if not chunk:
                break
            f.write(chunk)
            done += len(chunk)
            if total > 0:
                pct = done * 100 // total
                print(f"\r  {done / (1 << 20):.1f} / {total / (1 << 20):.1f} MiB ({pct}%)", end="", flush=True)
    if done:
        print()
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
            assert meta["dtype"] == "F32", f"Unexpected dtype for {name}: {meta['dtype']}"
            s0, s1 = meta["data_offsets"]
            arr = raw[s0:s1].view(np.float32).reshape(meta["shape"])
            tensors[name] = np.array(arr, dtype=np.float32, copy=True)
        return tensors


def bytes_to_unicode() -> dict[int, str]:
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
    return {b: chr(c) for b, c in zip(bs, cs)}


def load_tokenizer(vocab_path: Path, merges_path: Path):
    vocab: dict[str, int] = json.loads(vocab_path.read_text("utf-8"))
    b2u = bytes_to_unicode()
    u2b = {u: b for b, u in b2u.items()}
    id_to_bytes: list[bytes] = [b""] * len(vocab)
    for tok_str, tid in vocab.items():
        id_to_bytes[tid] = bytes(u2b[ch] for ch in tok_str)

    merges_lines = merges_path.read_text("utf-8").splitlines()[1:]
    bpe_ranks = {tuple(line.split()): i for i, line in enumerate(merges_lines) if line}
    return vocab, bpe_ranks, b2u, id_to_bytes


def bpe_encode(text: str, vocab: dict[str, int], bpe_ranks: dict[tuple[str, str], int], b2u: dict[int, str]) -> list[int]:
    import re

    pat = re.compile(r"""'s|'t|'re|'ve|'m|'ll|'d| ?[A-Za-z]+| ?[0-9]+| ?[^\sA-Za-z0-9]+|\s+(?!\S)|\s+""")
    ids: list[int] = []
    for chunk in pat.findall(text):
        word = tuple(b2u[b] for b in chunk.encode("utf-8"))
        if len(word) == 1:
            ids.append(vocab[word[0]])
            continue
        while len(word) > 1:
            pairs = [(word[i], word[i + 1]) for i in range(len(word) - 1)]
            best = min(pairs, key=lambda p: bpe_ranks.get(p, 10**9))
            if best not in bpe_ranks:
                break
            a, b = best
            new_word: list[str] = []
            i = 0
            while i < len(word):
                if i < len(word) - 1 and word[i] == a and word[i + 1] == b:
                    new_word.append(a + b)
                    i += 2
                else:
                    new_word.append(word[i])
                    i += 1
            word = tuple(new_word)
        for sym in word:
            ids.append(vocab[sym])
    return ids


def quant_rows_i8(w_out_in: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Symmetric per-row int8 quantization; scale returned in Q24 i32."""
    max_abs = np.max(np.abs(w_out_in), axis=1)
    step = np.where(max_abs > 1e-8, max_abs / 127.0, 1e-8)
    q = np.clip(np.rint(w_out_in / step[:, None]), -127, 127).astype(np.int8)
    s_q24 = np.rint(step * Q24).astype(np.int32)
    return np.ascontiguousarray(q), np.ascontiguousarray(s_q24)


def quant_q12(arr: np.ndarray) -> np.ndarray:
    return np.ascontiguousarray(np.rint(arr * Q12).astype(np.int32))


def pad4(buf: bytearray) -> int:
    while len(buf) % 4 != 0:
        buf.append(0)
    return len(buf)


def append_arr(buf: bytearray, arr: np.ndarray) -> int:
    off = pad4(buf)
    buf.extend(arr.tobytes())
    return off


def build_weights_bin(tensors: dict[str, np.ndarray], id_to_bytes: list[bytes], out_path: Path) -> None:
    buf = bytearray(32 * 4)  # 32 i32 header words reserved

    # HF key helper (handles both `h.0...` and `transformer.h.0...`)
    prefix = "transformer." if "transformer.wte.weight" in tensors else ""

    def t(name: str) -> np.ndarray:
        return tensors[prefix + name]

    wte_q, wte_s = quant_rows_i8(t("wte.weight"))
    wpe_q12 = quant_q12(t("wpe.weight"))
    lnf_w = quant_q12(t("ln_f.weight"))
    lnf_b = quant_q12(t("ln_f.bias"))

    off_wte = append_arr(buf, wte_q)
    off_wte_s = append_arr(buf, wte_s)
    off_wpe = append_arr(buf, wpe_q12)
    off_lnf_w = append_arr(buf, lnf_w)
    off_lnf_b = append_arr(buf, lnf_b)

    # Token byte table
    tok_off = np.zeros(VOCAB_SIZE, dtype=np.int32)
    tok_len = np.zeros(VOCAB_SIZE, dtype=np.int32)
    tok_bytes = bytearray()
    for i, b in enumerate(id_to_bytes):
        tok_off[i] = len(tok_bytes)
        tok_len[i] = len(b)
        tok_bytes.extend(b)

    off_tok_off = append_arr(buf, tok_off)
    off_tok_len = append_arr(buf, tok_len)
    off_tok_str = pad4(buf)
    buf.extend(tok_bytes)
    pad4(buf)

    layers_base = len(buf)
    layer_stride = 0
    layer_rel_offs: list[int] = []

    for l in range(N_LAYERS):
        l_start = pad4(buf)
        # HF Conv1D weights have shape [in_dim, out_dim]; transpose -> [out_dim, in_dim]
        c_attn_w, c_attn_s = quant_rows_i8(t(f"h.{l}.attn.c_attn.weight").T)
        c_proj_w, c_proj_s = quant_rows_i8(t(f"h.{l}.attn.c_proj.weight").T)
        c_fc_w, c_fc_s = quant_rows_i8(t(f"h.{l}.mlp.c_fc.weight").T)
        mlp_proj_w, mlp_proj_s = quant_rows_i8(t(f"h.{l}.mlp.c_proj.weight").T)

        rels = [
            append_arr(buf, quant_q12(t(f"h.{l}.ln_1.weight"))) - l_start,     # 0
            append_arr(buf, quant_q12(t(f"h.{l}.ln_1.bias"))) - l_start,       # 1
            append_arr(buf, c_attn_w) - l_start,                               # 2
            append_arr(buf, c_attn_s) - l_start,                               # 3
            append_arr(buf, quant_q12(t(f"h.{l}.attn.c_attn.bias"))) - l_start,# 4
            append_arr(buf, c_proj_w) - l_start,                               # 5
            append_arr(buf, c_proj_s) - l_start,                               # 6
            append_arr(buf, quant_q12(t(f"h.{l}.attn.c_proj.bias"))) - l_start,# 7
            append_arr(buf, quant_q12(t(f"h.{l}.ln_2.weight"))) - l_start,     # 8
            append_arr(buf, quant_q12(t(f"h.{l}.ln_2.bias"))) - l_start,       # 9
            append_arr(buf, c_fc_w) - l_start,                                 # 10
            append_arr(buf, c_fc_s) - l_start,                                 # 11
            append_arr(buf, quant_q12(t(f"h.{l}.mlp.c_fc.bias"))) - l_start,   # 12
            append_arr(buf, mlp_proj_w) - l_start,                             # 13
            append_arr(buf, mlp_proj_s) - l_start,                             # 14
            append_arr(buf, quant_q12(t(f"h.{l}.mlp.c_proj.bias"))) - l_start, # 15
        ]
        stride = pad4(buf) - l_start
        if l == 0:
            layer_rel_offs = rels
            layer_stride = stride
        else:
            assert rels == layer_rel_offs and stride == layer_stride

    header = [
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
        *layer_rel_offs,
    ]
    while len(header) < 32:
        header.append(0)
    struct.pack_into("<32i", buf, 0, *header)
    out_path.write_bytes(buf)
    print(f"Wrote {out_path} ({len(buf) / (1 << 20):.2f} MiB)")


def isqrt_py(n: int) -> int:
    if n <= 0:
        return 0
    import math
    return math.isqrt(n)


def q12_exp(d: int) -> int:
    if d <= -45056:
        return 0
    k = (-d) // 2839
    r = d + k * 2839
    t3 = 4096 + int(r / 4)
    t2 = 4096 + int((r * t3) / (3 * 4096))
    t1 = 4096 + int((r * t2) / (2 * 4096))
    er = 4096 + int((r * t1) / 4096)
    return er >> k


def q12_gelu(v: int) -> int:
    if v <= -16384:
        return 0
    if v >= 16384:
        return v
    x2 = int((v * v) / 4096)
    x3 = int((x2 * v) / 4096)
    inner = v + int((183 * x3) / 4096)
    u = int((3268 * inner) / 4096)
    if u <= -12288:
        th = -4096
    elif u >= 12288:
        th = 4096
    else:
        u2 = int((u * u) / 4096)
        th = int((u * (110592 + u2)) / (110592 + 9 * u2))
        th = max(-4096, min(4096, th))
    return int((v * (4096 + th)) / 8192)


def trunc_quot(a: np.ndarray, b: int) -> np.ndarray:
    return np.trunc(a / b).astype(np.int64)


def numpy_reference_test(weights_path: Path, prompt_ids: list[int], max_gen: int, id_to_bytes: list[bytes]) -> list[int]:
    """Quick NumPy fixed-point verification using exact UPLC arithmetic rules."""
    raw = weights_path.read_bytes()
    hdr = struct.unpack_from("<32i", raw, 0)
    off_wte, off_wte_s, off_wpe, off_lnf_w, off_lnf_b = hdr[:5]
    layers_base, layer_stride = hdr[8], hdr[9]
    rels = hdr[10:26]

    wte = np.frombuffer(raw, dtype=np.int8, count=VOCAB_SIZE * D_MODEL, offset=off_wte).reshape(VOCAB_SIZE, D_MODEL).astype(np.int64)
    wte_s = np.frombuffer(raw, dtype=np.int32, count=VOCAB_SIZE, offset=off_wte_s).astype(np.int64)
    wpe = np.frombuffer(raw, dtype=np.int32, count=CTX_LEN * D_MODEL, offset=off_wpe).reshape(CTX_LEN, D_MODEL).astype(np.int64)
    lnf_w = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=off_lnf_w).astype(np.int64)
    lnf_b = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=off_lnf_b).astype(np.int64)

    def ln(x: np.ndarray, w: np.ndarray, b: np.ndarray) -> np.ndarray:
        m = int(x.sum()) // D_MODEL if x.sum() >= 0 else -((-int(x.sum())) // D_MODEL)
        diff = x - m
        var = int((diff * diff).sum()) // D_MODEL
        std = isqrt_py(var + 168)
        norm = trunc_quot(diff * 4096, std)
        return trunc_quot(norm * w, 4096) + b

    def matvec(x: np.ndarray, w_off: int, s_off: int, b_off: int | None, out_dim: int, in_dim: int) -> np.ndarray:
        w = np.frombuffer(raw, dtype=np.int8, count=out_dim * in_dim, offset=w_off).reshape(out_dim, in_dim).astype(np.int64)
        s = np.frombuffer(raw, dtype=np.int32, count=out_dim, offset=s_off).astype(np.int64)
        acc = w @ x
        out = trunc_quot(acc * s, Q24)
        if b_off is not None:
            bias = np.frombuffer(raw, dtype=np.int32, count=out_dim, offset=b_off).astype(np.int64)
            out = out + bias
        return out

    k_cache = np.zeros((N_LAYERS, 256, D_MODEL), dtype=np.int64)
    v_cache = np.zeros((N_LAYERS, 256, D_MODEL), dtype=np.int64)
    v_gelu = np.vectorize(q12_gelu)

    def forward(tok: int, pos: int) -> int:
        x = trunc_quot(wte[tok] * (4096 * wte_s[tok]), Q24) + wpe[pos]
        for l in range(N_LAYERS):
            lb = layers_base + l * layer_stride
            ln1_w = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=lb + rels[0]).astype(np.int64)
            ln1_b = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=lb + rels[1]).astype(np.int64)
            xb = ln(x, ln1_w, ln1_b)
            qkv = matvec(xb, lb + rels[2], lb + rels[3], lb + rels[4], 3 * D_MODEL, D_MODEL)
            q = qkv[:D_MODEL]
            k_cache[l, pos] = qkv[D_MODEL : 2 * D_MODEL]
            v_cache[l, pos] = qkv[2 * D_MODEL :]
            att = np.zeros(D_MODEL, dtype=np.int64)
            for h in range(N_HEADS):
                o = h * H_DIM
                qh = q[o : o + H_DIM]
                kh = k_cache[l, : pos + 1, o : o + H_DIM]
                vh = v_cache[l, : pos + 1, o : o + H_DIM]
                scores = trunc_quot(kh @ qh, 4096 * 8)
                mx = int(scores.max())
                exps = np.array([q12_exp(int(sc) - mx) for sc in scores], dtype=np.int64)
                s_e = int(exps.sum())
                probs = trunc_quot(exps * 4096, s_e)
                att[o : o + H_DIM] = trunc_quot(probs @ vh, 4096)
            x = x + matvec(att, lb + rels[5], lb + rels[6], lb + rels[7], D_MODEL, D_MODEL)

            ln2_w = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=lb + rels[8]).astype(np.int64)
            ln2_b = np.frombuffer(raw, dtype=np.int32, count=D_MODEL, offset=lb + rels[9]).astype(np.int64)
            xb = ln(x, ln2_w, ln2_b)
            hb = matvec(xb, lb + rels[10], lb + rels[11], lb + rels[12], D_FF, D_MODEL)
            hb = v_gelu(hb)
            x = x + matvec(hb, lb + rels[13], lb + rels[14], lb + rels[15], D_MODEL, D_FF)

        x = ln(x, lnf_w, lnf_b)
        logits = trunc_quot((wte @ x) * wte_s, Q24)
        return int(np.argmax(logits))

    next_tok = 0
    for pos, tok in enumerate(prompt_ids):
        next_tok = forward(tok, pos)

    out_ids = []
    pos = len(prompt_ids)
    for _ in range(max_gen):
        out_ids.append(next_tok)
        sys.stdout.buffer.write(id_to_bytes[next_tok])
        sys.stdout.flush()
        if pos >= 255:
            break
        next_tok = forward(next_tok, pos)
        pos += 1
    print()
    return out_ids


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--prompt", default="In a shocking finding, scientists discovered a herd of unicorns living in a remote")
    ap.add_argument("--max-tokens", type=int, default=16)
    ap.add_argument("--verify-tokens", type=int, default=8)
    ap.add_argument("--skip-verify", action="store_true")
    args = ap.parse_args()

    st_path = MODEL_DIR / "model.safetensors"
    vocab_path = MODEL_DIR / "vocab.json"
    merges_path = MODEL_DIR / "merges.txt"

    download_file(f"{HF_BASE}/vocab.json", vocab_path)
    download_file(f"{HF_BASE}/merges.txt", merges_path)
    download_file(f"{HF_BASE}/model.safetensors", st_path)

    vocab, bpe_ranks, b2u, id_to_bytes = load_tokenizer(vocab_path, merges_path)
    weights_out = Path("gpt2_q8.bin")
    if not weights_out.exists():
        print("Quantizing OpenAI GPT-2 (124M) to Q8/Q12...", flush=True)
        tensors = load_safetensors(st_path)
        build_weights_bin(tensors, id_to_bytes, weights_out)
    else:
        print(f"Using cached {weights_out}")

    prompt_ids = bpe_encode(args.prompt, vocab, bpe_ranks, b2u)
    prompt_out = Path("prompt.bin")
    prompt_arr = np.array([len(prompt_ids), args.max_tokens, *prompt_ids], dtype=np.int32)
    prompt_out.write_bytes(prompt_arr.tobytes())
    print(f"Wrote {prompt_out} ({len(prompt_ids)} prompt tokens, max_gen={args.max_tokens}): {prompt_ids}")

    if not args.skip_verify and args.verify_tokens > 0:
        print(f"\nNumPy Q8/Q12 parity check ({args.verify_tokens} tokens):")
        sys.stdout.write(args.prompt)
        sys.stdout.flush()
        gen_ids = numpy_reference_test(weights_out, prompt_ids, args.verify_tokens, id_to_bytes)
        print(f"Reference token IDs: {gen_ids}")


if __name__ == "__main__":
    main()
