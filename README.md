# uplcane

Experimental **Cranelift JIT** runtime for **Untyped Plutus Core (UPLC 1.0.0 & 1.1.0)** in Rust, passing **999/999** official `intersectMBO/plutus` conformance tests (with exact `ExBudget` tracking).

## Compute Showcase (JIT vs Typical CEK)

On loop-heavy and compute-bound UPLC, `uplcane` lowers `Z1`/`Z2` recursion into native Cranelift register loops with **0 bytes/iteration** of heap churn, inlines 63-bit fixnum arithmetic/comparisons and `ifThenElse`, and compiles non-tail recursion to direct `CallConv::Tail` machine calls.

Measured on Apple M4 Max (`--release`, `--unbudgeted`):

| Example | Workload | `uplcane` JIT (measured) | Fast Arena CEK (est.) | Standard `Rc` / Haskell CEK (est.) | Est. Speedup |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `examples/fib_mod_50m.uplc` | `fib(50,000,000) mod 1,000,000,007` (50M loop iters) | **0.164 s** | **~10–11 s** *(likely OOMs: ~60+ GB arena)* | **~40–90+ s** | **~60x–500x+** |
| `examples/gauss_circle_4000.uplc` | Lattice points $x^2 + y^2 \le 4000^2$ (16M inner iters) | **0.035 s** | **~3.4–3.9 s** *(~20+ GB arena)* | **~15–35+ s** | **~100x–900x+** |
| `examples/fib36.uplc` | Naive double-recursive `fib(36)` (~48.3M calls) | **0.101 s** | **~5.6 s** *(likely OOMs: ~35 GB arena)* | **~24–60+ s** | **~55x–500x+** |

> Bump-arena CEKs without GC (like `plutuz` / Aiken arena mode) allocate ~800–1,300 B per loop iteration and free only at the end of evaluation, causing tens of gigabytes of dead frames on multi-million-iteration loops. GC'd CEKs avoid OOMing, but pay hundreds of nanoseconds to microseconds per transition.

## Not Practical for Cardano Node Validation

Even with loop detection and lazy compilation, a Cranelift JIT is **not really practical for normal Cardano node use**. Real on-chain validator scripts are small, short-lived, and mostly builtin/crypto-bound—a fast arena CEK finishes them in **~100–200 µs**, while Cranelift compilation takes tens of milliseconds for real multi-hundred-closure scripts (even lazily). Unless a script is heavily compute-bound or cached and re-executed many times, cold JIT compile time dominates execution.

## Usage

Run the compute showcase examples (pass `--unbudgeted` to exceed Cardano's 10B CPU / 14M Mem mainnet cap):

```bash
cargo run --offline --release -- eval examples/fib_mod_50m.uplc --engine all --unbudgeted
cargo run --offline --release -- eval examples/gauss_circle_4000.uplc --engine all --unbudgeted
cargo run --offline --release -- eval examples/fib36.uplc --engine all --unbudgeted
```

Tests, conformance, and diagnostics:

```bash
# Run differential tests + 999/999 official Plutus UPLC conformance
cargo test --offline --release

# Standalone conformance runner
cargo run --offline --release -- conformance

# Microbenchmarks, compile/loop analysis, and IR inspection
cargo run --offline --release -- bench
cargo run --offline --release -- analyze
cargo run --offline --release -- inspect examples/gauss_circle_4000.uplc
```
