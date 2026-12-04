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
```

`examples/raytracer.uplc` uses only standard UPLC 1.0.0 builtins (`addInteger`, `subtractInteger`, `multiplyInteger`, `quotientInteger`, `equalsInteger`, `lessThanInteger`, `lessThanEqualsInteger`, `ifThenElse`, `consByteString`, `appendByteString`) and returns a binary PPM P6 `ByteString`, so any UPLC CEK evaluator (Aiken `uplc`, `plutuz`, Haskell `plc`, etc.) can run it directly and save the rendered image.

Game Boy emulator (`uplcrane-gb`):

```bash
cargo run --offline --release -p uplcrane-gb -- play /path/to/rom.gb
```

## Dynamic C FFI (`examples/fluid.uplc`, `examples/paint.uplc`)

`uplcrane` includes 9 custom FFI builtins (`libc::dlopen`/`dlsym` + system `libffi`, with zero-allocation Cranelift JIT memory fast-paths) for calling shared C libraries—including arbitrary C structs by value—directly from UPLC 1.1.0:

- `ffiOpen : string -> integer` (`dlopen`, `""` opens process symbols / `libc` + `libm`)
- `ffiSym : integer -> string -> integer` (`dlsym`)
- `ffiCall : integer -> string -> (list data) -> data` (`ffi_call` with cached CIFs; signature DSL `"<args>-><ret>"`: `v` void, `b` u8, `i` i32, `u` u32, `l` i64, `p` ptr, `s` cstr, `f`/`d` float/double from int, `F`/`D` raw bits, `{...}` C struct passed/returned by value via `listData` or `bData`)
- `ffiAlloc : integer -> integer`, `ffiFree : integer -> unit`, `ffiRead : integer -> integer -> bytestring`, `ffiWrite : integer -> bytestring -> unit`
- `ffiLoad32 : integer -> integer -> integer`, `ffiStore32 : integer -> integer -> integer -> unit` (zero-allocation 32-bit indexed word load/store compiled inline to native loads/stores in Tier-2 JIT)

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
