# uplcrane

Pure-JIT 2-tier runtime for **Untyped Plutus Core (UPLC 1.0.0 & 1.1.0)** in Rust—no bytecode or CEK interpreter—supporting official Plutus conformance (with exact `ExBudget` tracking).

- **Tier-1 Baseline JIT**: Decodes FLAT directly into a contiguous arena `FlatAst` and emits native machine code (`aarch64` / `x86_64`) in a single linear pass, compiling closures and delays lazily on first execution.
- **Tier-2 Cranelift JIT**: Lowers `Z1`/`Z2` tail recursion into native Cranelift register loops with **0 bytes/iteration** of heap churn, inlines 63-bit fixnum ops and `ifThenElse` / `chooseList`, and compiles non-tail calls via `CallConv::Tail`.
- **Tiered Execution (`TieredProgram`)**: Starts in Tier-1 for sub-millisecond cold start and promotes to Tier-2 on repeated runs.

## Node Validation Cold-Start (2-Tier Pure JIT)

Geometric mean across **89/89** real-world `plutus_use_cases` validator scripts (**0 ExBudget mismatches**, Apple M4 Max, `--release`):

| Engine / Mode | Eval Only | Decode + Compile + Exec | Notes |
| :--- | ---: | ---: | :--- |
| **Tier-1 Baseline Cold 1-Shot** | `416.23 us` | **`416.05 us`** | Decode `37.54 us` + Compile `337.70 us` + Exec (`86.62 us`–`1.21 ms`) |
| **Tier-1 Baseline Warm** | `78.53 us` | `119.89 us` | Cached native Baseline JIT |
| **Tier-2 Lazy Cold 1-Shot (`opt=none`)** | `40.79 ms` | `41.04 ms` | `40.71 ms` Cranelift compile |
| **Tier-2 Eager Cold 1-Shot (`opt=speed`)** | `84.20 ms` | `84.45 ms` | `84.12 ms` Cranelift compile |
| **Tier-2 Warm JIT-B (`opt=speed`)** | `80.17 us` | `324.51 us` | Budgeted Cranelift |
| **Tier-2 JIT-Fast (`opt=speed`)** | **`69.93 us`** | `314.00 us` | Unbudgeted Cranelift |

Decoding into `FlatAst` cuts FLAT decode time by **6.29x** (`37.54 us` vs `235.95 us` AST decode), and Tier-1 compiles **120.6x** faster than Tier-2 Lazy (`none`), cutting cold 1-shot validation by **~100x** from `41 ms` down to **`416 us`** geomean—putting pure-JIT cold start into sub-millisecond node-validation territory while Tier-2 remains available for cached scripts and heavy compute loops.

## Compute Showcase (JIT vs Typical CEK)

On loop-heavy and compute-bound UPLC, Tier-2's register loops and unboxed fixnums run cleanly without gigabytes of dead CEK frames. Measured on Apple M4 Max (`--release`, `--unbudgeted`):

| Example | Workload | `uplcrane` Tier-1 / Tier-2 (measured) | Fast Arena CEK (est.) | Standard `Rc` / Haskell CEK (est.) | Est. Speedup |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `examples/fib_mod_50m.uplc` | `fib(50,000,000) mod 1,000,000,007` (50M loop iters) | `0.957 s` / **`0.162 s`** | ~10–11 s *(likely OOMs: ~60+ GB arena)* | ~40–90+ s | **~60x–500x+** |
| `examples/gauss_circle_4000.uplc` | Lattice points $x^2 + y^2 \le 4000^2$ (16M inner iters) | `0.326 s` / **`0.036 s`** | ~3.4–3.9 s *(~20+ GB arena)* | ~15–35+ s | **~95x–900x+** |
| `examples/fib36.uplc` | Naive double-recursive `fib(36)` (~48.3M calls) | `0.434 s` / **`0.100 s`** | ~5.6 s *(likely OOMs: ~35 GB arena)* | ~24–60+ s | **~55x–500x+** |
| `examples/raytracer.uplc` | Pure UPLC 1.0.0 `240×180` Whitted 3D raytracer (depth 3, 5 spheres, shadows, `7.45T` Plutus CPU / `24.7B` Mem) | `0.104 s` / **`0.035 s`** | — | **`6.787 s`** *(official `plutus-core-1.71.0.0` CEK measured)* | **192.8x** |
| `examples/cek_fib.uplc` | Metacircular UPLC 1.1.0 CEK machine in pure UPLC evaluating `fib(100,000) mod 1e9+7` (`10.03T` CPU / `49.4B` Mem) | `0.360 s` / **`0.053 s`** | — | **`6.371 s`** *(official `plutus-core` CEK; direct `fib(100k)`: `0.091 s`)* | **119.9x** *(1.71x faster than direct HS CEK!)* |
| `examples/cek_selfhost.uplc` | 2-level self-hosting tower: UPLC CEK interpreting quoted UPLC CEK running `fib(12) = 144` (`150.7B` CPU) | `6.54 ms` / **`0.78 ms`** | — | **`92.92 ms`** *(official `plutus-core-1.71.0.0` CEK measured)* | **118.8x** |
| `examples/tiny_gpt2.uplc` | Pure UPLC 1.1.0 zero-FFI GPT-2 (`32D/2L/4H`, embedded Tiny-Shakespeare weights, `String -> String`, `2.34T` CPU) | `59.54 ms` / **`10.39 ms`** | — | **`1.788 s`** *(official `plutus-core-1.71.0.0` CEK measured)* | **172.1x** |
| `examples/gpt2_q4.flat` | Pure UPLC 1.1.0 zero-FFI **OpenAI GPT-2 Small 124M** (`84.80 MiB` pre-built FLAT, Q4_0 12L + Q8 `wte`, `2.27–2.38 tok/s`) | — / **`10.52–14.08 s`** *(25–32 toks)* | — | *Pre-built pure Plutus (`--apply-string`)* | — |
| `gpt2_pure.flat` *(via `build_pure_gpt2.py`)* | Pure UPLC 1.1.0 zero-FFI **OpenAI GPT-2 Small 124M** (`122.95 MiB` embedded FLAT, `listToArray`/`indexArray`/`indexByteString`, `2.62–2.76 tok/s`) | — / **`9.07–12.22 s`** *(25–32 toks)* | — | *Portable pure Plutus (`(lam prompt ...)`)* | — |

> Bump-arena CEKs without GC (like `plutuz` / Aiken arena mode) allocate ~800–1,300 B per loop iteration and free only at the end of evaluation, causing tens of gigabytes of dead frames on multi-million-iteration loops. GC'd CEKs avoid OOMing, but pay hundreds of nanoseconds to microseconds per transition.

## Workspace Crates

- **`uplcrane`** (`./`): Core 2-tier pure-JIT UPLC runtime, FLAT decoder, CCIR lowering, and CLI.
- **`uplcrane-gb`** (`./gameboy`): Full Sharp LR35902 Game Boy (DMG) emulator implemented in pure UPLC 1.1.0 with an interactive SDL2 frontend ([`gameboy/README.md`](gameboy/README.md)).

## Usage

Run with any engine (`baseline`, `tiered`, `eager`, `lazy`, `fast`, or `all`; pass `--unbudgeted` to exceed Cardano's 10B CPU / 14M Mem mainnet cap):

```bash
cargo run --offline --release -p uplcrane -- eval examples/fib_mod_50m.uplc --engine all --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/gauss_circle_4000.uplc --engine all --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/fib36.uplc --engine all --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/gauss_circle_4000.uplc --engine tiered --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/raytracer.uplc --engine fast --unbudgeted --out render.ppm
cargo run --offline --release -p uplcrane -- eval examples/cek_fib.uplc --engine fast --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/cek_selfhost.uplc --engine fast --unbudgeted
cargo run --offline --release -p uplcrane -- eval examples/tiny_gpt2.uplc --engine fast --unbudgeted --apply-string $'ROMEO:\n'
```

Pure zero-FFI **OpenAI GPT-2 Small (124M)** (`(lam prompt ...)` embedded in Plutus FLAT with zero FFI builtins, using `listToArray` / `indexArray` / `indexByteString`):

```bash
# Run pre-built 4-bit Q4_0 model directly (84.80 MiB, committed in repo):
./target/release/uplcrane eval examples/gpt2_q4.flat --engine fast --unbudgeted --apply-string "The secret to writing a fast compiler is" -v

# Or rebuild 4-bit (examples/gpt2_q4.flat) / 8-bit (gpt2_pure.flat, 122.95 MiB):
uv run --with numpy scripts/build_pure_gpt2_q4.py
uv run --with numpy scripts/prepare_gpt2.py --skip-verify && uv run --with numpy scripts/build_pure_gpt2.py
```

`examples/tiny_gpt2.uplc` uses **zero FFI extensions**—all `28.7 KB` quantized `u8` weights + `6.4 KB` `Q12`/`Q24` params + vocab are embedded directly as Plutus `ByteString` constants, exposing `(lam prompt ...)` (`String -> String`). Run on `uplcrane` or any standard UPLC 1.1.0 CEK evaluator (pass `--apply-string` to apply any prompt without recompiling).

`examples/raytracer.uplc` uses only standard UPLC 1.0.0 builtins (`addInteger`, `subtractInteger`, `multiplyInteger`, `quotientInteger`, `equalsInteger`, `lessThanInteger`, `lessThanEqualsInteger`, `ifThenElse`, `consByteString`, `appendByteString`) and returns a binary PPM P6 `ByteString`, so any UPLC CEK evaluator (Aiken `uplc`, `plutuz`, Haskell `plc`, etc.) can run it directly and save the rendered image.

Game Boy emulator (`uplcrane-gb`):

```bash
cargo run --offline --release -p uplcrane-gb -- play /path/to/rom.gb
```

## Dynamic C FFI (`examples/gpt2.uplc`, `examples/fluid.uplc`, `examples/paint.uplc`)

`uplcrane` includes 10 custom FFI builtins (`libc::dlopen`/`dlsym` + system `libffi`, with zero-allocation Cranelift JIT memory fast-paths) for calling shared C libraries—including arbitrary C structs by value—directly from UPLC 1.1.0:

- `ffiOpen : string -> integer` (`dlopen`, `""` opens process symbols / `libc` + `libm`)
- `ffiSym : integer -> string -> integer` (`dlsym`)
- `ffiCall : integer -> string -> (list data) -> data` (`ffi_call` with cached CIFs; signature DSL `"<args>-><ret>"`: `v` void, `b` u8, `i` i32, `u` u32, `l` i64, `p` ptr, `s` cstr, `f`/`d` float/double from int, `F`/`D` raw bits, `{...}` C struct passed/returned by value via `listData` or `bData`)
- `ffiAlloc : integer -> integer`, `ffiFree : integer -> unit`, `ffiRead : integer -> integer -> bytestring`, `ffiWrite : integer -> bytestring -> unit`
- `ffiLoad32 : integer -> integer -> integer`, `ffiStore32 : integer -> integer -> integer -> unit`, `ffiLoadI8 : integer -> integer -> integer` (zero-allocation 32-bit/signed-8-bit indexed loads/stores compiled inline to native loads/stores in Tier-2 JIT)

**OpenAI GPT-2 Small (124M)** inference + pure-UPLC greedy tokenizer + interactive `stdin` REPL in **100% pure UPLC 1.1.0** (`12` layers, `12` heads, `768` dim, `50,257` vocab, per-row `int8` weights + `Q12` LayerNorm / multi-head causal attention with KV cache / Taylor Softmax / Padé GELU / `4×`-unrolled matvec `Z`-loops, streaming live English at **~4.0 tok/s** on Apple M4 Max):

```bash
# One-time weight download & quantization (~122 MiB gpt2_q8.bin):
uv run --with numpy scripts/prepare_gpt2.py --skip-verify

# Interactive REPL (type any prompt, Ctrl-D to exit):
./target/release/uplcrane eval examples/gpt2.uplc --engine fast

# Or one-shot piped custom prompt (GPT2_MAX_TOKENS=32 default, max 200):
echo "The secret to writing a fast compiler is" | GPT2_MAX_TOKENS=24 ./target/release/uplcrane eval examples/gpt2.uplc --engine fast
```

Real-time **60 FPS 2D Eulerian Navier-Stokes Fluid Simulation** in pure UPLC (`128×96` fixed-point grid solved in UPLC `Z`-loops—vorticity confinement, semi-Lagrangian bilinear advection, Gauss-Seidel pressure projection, Kármán vortex cylinder tunnel, 4 GPU-upscaled shader palettes):

```bash
cargo run --offline --release -p uplcrane -- eval examples/fluid.uplc --engine fast
```

Interactive MS Paint in pure UPLC calling `libraylib` directly via C FFI (`960×640` canvas, 12-color palette, Brush/`B`, Eraser/`E`/Right-Click, Line/`L`, Rect/`R`, Circle/`O`, Brush Size `1`–`5` / wheel, Clear/`C`, Save PNG/`S` -> `uplc_paint.png`):

```bash
cargo run --offline --release -p uplcrane -- eval examples/paint.uplc --engine fast
```

Inspect AST / CCIR / Cranelift CLIF IR:

```bash
cargo run --offline --release -p uplcrane -- inspect examples/gauss_circle_4000.uplc
```
