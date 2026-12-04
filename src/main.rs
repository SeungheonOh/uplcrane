use std::env;
use std::fs;
use std::path::Path;
use std::process;
use std::time::{Duration, Instant};

use uplcane::{
    ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, Program, alpha_eq_term, compile_jit,
    decode_flat_ast, decode_program, lower_program, lower_program_with_readback, parse_program,
};
use uplcane::gameboy::{
    GB_CPU_HZ, GameBoyRunResult, build_demo_rom, build_gameboy_uplc, build_selftest_rom,
    render_ansi_dmg, write_png_dmg,
};
use uplcane::ir::FuncKind;

struct BenchmarkCase {
    name: &'static str,
    source: String,
    min_iters: u32,
}

fn z_comb() -> &'static str {
    "(lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])"
}

fn make_validator_utxo_script(num_outputs: usize) -> String {
    let mut outputs = String::new();
    for i in 0..num_outputs {
        if i > 0 {
            outputs.push_str(", ");
        }
        let val = 1_500_000 + (i * 100_000);
        outputs.push_str(&format!(
            "(Constr 0 [(B #aabbccdd{:02x}), (I {val})])",
            i & 0xff
        ));
    }
    let script_ctx = format!(
        "(Constr 0 [(List [{outputs}]), (B #deadbeefcafebabe0123456789abcdef)])"
    );

    let z = z_comb();
    // Realistic UPLC validator:
    // Unpacks ScriptContext = Constr 0 [outputs: List<Data>, expected_tag: ByteString],
    // iterates over outputs with unListData/chooseList/headList/tailList,
    // hashes each output's address bytes with blake2b_256, extracts lovelace via unConstrData/unIData,
    // sums lovelace and checks final hash + total > threshold.
    format!(
        "(program 1.0.0
          [(lam z
            [(lam ctx
              [(lam fields
                [(lam outputs
                  [(lam target
                    [(lam loop
                      [[[loop outputs] (con integer 0)] (con bytestring #00)])
                     [z (lam self (lam xs (lam sum (lam h
                       (force [(force (force (builtin chooseList)))
                         xs
                         (delay (force [(force (builtin ifThenElse))
                           [(builtin lessThanInteger) (con integer 10000000) sum]
                           (delay [(builtin addInteger) sum [(builtin lengthOfByteString) h]])
                           (delay (error))]))
                         (delay
                           [(lam out_fields
                             [(lam addr
                               [(lam amt
                                 [[[self [(force (builtin tailList)) xs]]
                                   [(builtin addInteger) sum amt]]
                                  [(builtin blake2b_256) [(builtin appendByteString) h addr]]])
                                [(builtin unIData) [(force (builtin headList)) [(force (builtin tailList)) out_fields]]]])
                              [(builtin unBData) [(force (builtin headList)) out_fields]]])
                            [(force (force (builtin sndPair))) [(builtin unConstrData) [(force (builtin headList)) xs]]]])])))))]])
                   [(builtin unBData) [(force (builtin headList)) [(force (builtin tailList)) fields]]]])
                 [(builtin unListData) [(force (builtin headList)) fields]]])
               [(force (force (builtin sndPair))) [(builtin unConstrData) ctx]]])
             (con data {script_ctx})])
           {z}])"
    )
}

fn build_benchmarks() -> Vec<BenchmarkCase> {
    let z = z_comb();

    let fib_20 = format!(
        "(program 1.0.0
          [(lam z
            [[z (lam self (lam n
              (force [(force (builtin ifThenElse))
                [(builtin lessThanEqualsInteger) n (con integer 1)]
                (delay n)
                (delay [(builtin addInteger)
                  [self [(builtin subtractInteger) n (con integer 1)]]
                  [self [(builtin subtractInteger) n (con integer 2)]]])])))]
             (con integer 20)])
           {z}])"
    );

    let fib_28 = format!(
        "(program 1.0.0
          [(lam z
            [[z (lam self (lam n
              (force [(force (builtin ifThenElse))
                [(builtin lessThanEqualsInteger) n (con integer 1)]
                (delay n)
                (delay [(builtin addInteger)
                  [self [(builtin subtractInteger) n (con integer 1)]]
                  [self [(builtin subtractInteger) n (con integer 2)]]])])))]
             (con integer 28)])
           {z}])"
    );

    let tail_sum = format!(
        "(program 1.0.0
          [(lam z
            [[[z (lam self (lam n (lam acc
              (force [(force (builtin ifThenElse))
                [(builtin equalsInteger) n (con integer 0)]
                (delay acc)
                (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                              [(builtin addInteger) acc n]])]))))]
             (con integer 200000)]
             (con integer 0)])
           {z}])"
    );

    let ackermann_3_7 = format!(
        "(program 1.0.0
          [(lam z
            [[[z (lam self (lam m (lam n
              (force [(force (builtin ifThenElse))
                [(builtin equalsInteger) m (con integer 0)]
                (delay [(builtin addInteger) n (con integer 1)])
                (delay (force [(force (builtin ifThenElse))
                  [(builtin equalsInteger) n (con integer 0)]
                  (delay [[self [(builtin subtractInteger) m (con integer 1)]] (con integer 1)])
                  (delay [[self [(builtin subtractInteger) m (con integer 1)]]
                                [[self m] [(builtin subtractInteger) n (con integer 1)]]])]))]))))]
             (con integer 3)]
             (con integer 7)])
           {z}])"
    );

    let sop_list_sum = format!(
        "(program 1.1.0
          [(lam z
            [(lam build
              [(lam sum
                [[sum [[build (con integer 50000)] (constr 0)]] (con integer 0)])
               [z (lam self (lam xs (lam acc
                 (case xs
                   acc
                   (lam h (lam t [[self t] [(builtin addInteger) acc h]]))))))]])
             [z (lam self (lam n (lam acc
               (force [(force (builtin ifThenElse))
                 [(builtin equalsInteger) n (con integer 0)]
                 (delay acc)
                 (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                               (constr 1 n acc)])]))))]])
           {z}])"
    );

    let builtin_list_fold = format!(
        "(program 1.0.0
          [(lam z
            [(lam build
              [(lam sum
                [[sum [[build (con integer 50000)] (con (list integer) [])]] (con integer 0)])
               [z (lam self (lam xs (lam acc
                 (force [(force (force (builtin chooseList)))
                   xs
                   (delay acc)
                   (delay [[self [(force (builtin tailList)) xs]]
                                 [(builtin addInteger) acc [(force (builtin headList)) xs]]])]))))]])
             [z (lam self (lam n (lam acc
               (force [(force (builtin ifThenElse))
                 [(builtin equalsInteger) n (con integer 0)]
                 (delay acc)
                 (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                               [(force (builtin mkCons)) n acc]])]))))]])
           {z}])"
    );

    let bigint_factorial = format!(
        "(program 1.0.0
          [(lam z
            [[[z (lam self (lam n (lam acc
              (force [(force (builtin ifThenElse))
                [(builtin equalsInteger) n (con integer 0)]
                (delay acc)
                (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                              [(builtin multiplyInteger) acc n]])]))))]
             (con integer 200)]
             (con integer 1)])
           {z}])"
    );

    let scott_church_loop = format!(
        "(program 1.0.0
          [(lam z
            [(lam zero
              [(lam succ
                [(lam to_scott
                  [(lam loop
                    [[loop [to_scott (con integer 20000)]] (con integer 0)])
                   [z (lam self (lam sn (lam acc
                     [[sn acc] (lam pred [[self pred] [(builtin addInteger) acc (con integer 1)]])])))]])
                 [z (lam self (lam n
                   (force [(force (builtin ifThenElse))
                     [(builtin equalsInteger) n (con integer 0)]
                     (delay zero)
                     (delay [succ [self [(builtin subtractInteger) n (con integer 1)]]])])))]])
               (lam n (lam zf (lam sf [sf n])))])
             (lam zf (lam sf zf))])
           {z}])"
    );

    let hash_chain = format!(
        "(program 1.0.0
          [(lam z
            [[[z (lam self (lam n (lam h
              (force [(force (builtin ifThenElse))
                [(builtin equalsInteger) n (con integer 0)]
                (delay h)
                (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                              [(builtin sha2_256) [(builtin blake2b_256) h]]])]))))]
             (con integer 5000)]
             (con bytestring #deadbeefcafebabe0123456789abcdef)])
           {z}])"
    );

    let validator_utxo = make_validator_utxo_script(20);

    vec![
        BenchmarkCase {
            name: "fib(20)",
            source: fib_20,
            min_iters: 30,
        },
        BenchmarkCase {
            name: "fib(28)",
            source: fib_28,
            min_iters: 15,
        },
        BenchmarkCase {
            name: "tail_sum(200k)",
            source: tail_sum,
            min_iters: 25,
        },
        BenchmarkCase {
            name: "ackermann(3,7)",
            source: ackermann_3_7,
            min_iters: 15,
        },
        BenchmarkCase {
            name: "sop_list_sum(50k)",
            source: sop_list_sum,
            min_iters: 25,
        },
        BenchmarkCase {
            name: "builtin_list(50k)",
            source: builtin_list_fold,
            min_iters: 25,
        },
        BenchmarkCase {
            name: "bigint_fact(200)",
            source: bigint_factorial,
            min_iters: 80,
        },
        BenchmarkCase {
            name: "scott_loop(20k)",
            source: scott_church_loop,
            min_iters: 30,
        },
        BenchmarkCase {
            name: "hash_chain(5k)",
            source: hash_chain,
            min_iters: 25,
        },
        BenchmarkCase {
            name: "validator_utxo(20)",
            source: validator_utxo,
            min_iters: 100,
        },
    ]
}

fn fmt_dur(d: Duration) -> String {
    let ns = d.as_secs_f64() * 1_000_000_000.0;
    if ns >= 1_000_000_000.0 {
        format!("{:.2} s", ns / 1_000_000_000.0)
    } else if ns >= 1_000_000.0 {
        format!("{:.2} ms", ns / 1_000_000.0)
    } else if ns >= 1_000.0 {
        format!("{:.2} us", ns / 1_000.0)
    } else {
        format!("{:.0} ns", ns)
    }
}

fn measure_median<R>(min_iters: u32, max_window: Duration, mut f: impl FnMut() -> R) -> Duration {
    // Warmup
    std::hint::black_box(f());
    let mut samples = Vec::with_capacity(min_iters as usize);
    let wall_start = Instant::now();
    while (samples.len() as u32) < min_iters || (wall_start.elapsed() < max_window && samples.len() < 2000) {
        let t = Instant::now();
        std::hint::black_box(f());
        samples.push(t.elapsed());
        if samples.len() as u32 >= min_iters && wall_start.elapsed() >= max_window {
            break;
        }
    }
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn run_bench() {
    let cases = build_benchmarks();
    let engine = JitEngine::new().expect("init JitEngine");
    let unlimited = ExBudget::unlimited();
    let window = Duration::from_millis(120);

    println!(
        "{:<19} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>9}",
        "Benchmark", "EagerCmp", "LazyCmp", "JIT-B(No)", "JIT-B(Sp)", "Lazy-B", "JIT-Fast", "Fast/Bud"
    );
    println!("{}", "-".repeat(108));

    for case in &cases {
        let prog = parse_program(&case.source).unwrap_or_else(|e| {
            panic!("failed parsing {}: {e}", case.name);
        });

        let t0 = Instant::now();
        let ir = lower_program(&prog).unwrap();
        let lower_dur = t0.elapsed();

        let jit_n = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();

        let t_comp = Instant::now();
        let jit_b = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();
        let eager_compile = lower_dur + t_comp.elapsed();

        let jit_f = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();

        let lazy_b = engine
            .compile_lazy(
                ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();

        // Parity verification across all JIT modes (value, logs, and exact budget)
        let r_jn = jit_n.execute(unlimited);
        let r_jb = jit_b.execute(unlimited);
        let r_lb = lazy_b.execute(unlimited);
        let r_jf = jit_f.execute(unlimited);
        let lazy_stats = lazy_b.stats();
        let lazy_compile =
            lower_dur + lazy_stats.init_codegen + lazy_stats.init_link + lazy_stats.lazy_compile;

        assert_eq!(r_jb.value, r_jn.value, "JIT(speed) vs JIT(none) value mismatch on {}", case.name);
        assert_eq!(r_jb.value, r_lb.value, "JIT vs Lazy JIT value mismatch on {}", case.name);
        assert_eq!(r_jb.value, r_jf.value, "JIT-Budget vs JIT-Fast value mismatch on {}", case.name);
        assert_eq!(r_jb.logs, r_jn.logs, "JIT(speed) vs JIT(none) logs mismatch on {}", case.name);
        assert_eq!(r_jb.logs, r_lb.logs, "JIT vs Lazy JIT logs mismatch on {}", case.name);
        assert_eq!(r_jb.logs, r_jf.logs, "JIT-Budget vs JIT-Fast logs mismatch on {}", case.name);
        assert_eq!(
            r_jb.budget_spent, r_jn.budget_spent,
            "JIT(speed) vs JIT(none) budget mismatch on {}",
            case.name
        );
        assert_eq!(
            r_jb.budget_spent, r_lb.budget_spent,
            "JIT vs Lazy JIT budget mismatch on {}",
            case.name
        );
        assert!(r_jb.value.is_ok(), "{} failed: {:?}", case.name, r_jb.value);

        let d_jn = measure_median(case.min_iters, window, || jit_n.execute(unlimited));
        let d_jb = measure_median(case.min_iters, window, || jit_b.execute(unlimited));
        let d_lb = measure_median(case.min_iters, window, || lazy_b.execute(unlimited));
        let d_jf = measure_median(case.min_iters, window, || jit_f.execute(unlimited));

        let fast_ratio = d_jb.as_secs_f64() / d_jf.as_secs_f64();

        println!(
            "{:<19} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>8.2}x",
            case.name,
            fmt_dur(eager_compile),
            fmt_dur(lazy_compile),
            fmt_dur(d_jn),
            fmt_dur(d_jb),
            fmt_dur(d_lb),
            fmt_dur(d_jf),
            fast_ratio,
        );
    }
}

fn run_analyze() {
    let cases = build_benchmarks();
    let engine = JitEngine::new().expect("init JitEngine");
    let unlimited = ExBudget::unlimited();
    let window = Duration::from_millis(120);

    struct Row {
        name: &'static str,
        lower: Duration,
        loops: usize,
        cg_none: Duration,
        link_none: Duration,
        cg_speed: Duration,
        link_speed: Duration,
        code_bytes: usize,
        lazy_code_bytes: usize,
        base_compile: Duration,
        lazy_none_compile: Duration,
        lazy_speed_compile: Duration,
        lazy_compiled: usize,
        lazy_total: usize,
        d_base_pool: Duration,
        d_jb_none: Duration,
        d_jb_fresh: Duration,
        d_jb_pool: Duration,
        d_lazy_pool: Duration,
        d_jf_pool: Duration,
        cpu_speed: i64,
        cpu_base: i64,
        cpu_none: i64,
        cpu_lazy: i64,
        bytes_jit: usize,
    }

    let mut rows = Vec::with_capacity(cases.len());

    for case in &cases {
        let prog = parse_program(&case.source).unwrap();
        let fast_ast = FlatAst::from_program(&prog);
        let base_prog = engine
            .compile_baseline(
                fast_ast,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let r_base = base_prog.execute(unlimited);
        let base_stats = base_prog.stats();
        let base_compile = base_stats.init_compile + base_stats.lazy_compile;

        let t_low = Instant::now();
        let ir = lower_program(&prog).unwrap();
        let lower = t_low.elapsed();
        let loops = ir
            .functions
            .iter()
            .filter(|f| matches!(f.kind, FuncKind::Loop(_)))
            .count();

        let jit_none = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();

        let jit_speed = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();

        let jit_fast = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();

        let lazy_none = engine
            .compile_lazy(
                ir.clone(),
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let r_ln = lazy_none.execute(unlimited);
        let ln_stats = lazy_none.stats();

        let lazy_speed = engine
            .compile_lazy(
                ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();
        let r_ls = lazy_speed.execute(unlimited);
        let ls_stats = lazy_speed.stats();

        let r_jbn = jit_none.execute(unlimited);
        let (r_jb, bytes_jit) = jit_speed.execute_with_stats(unlimited);
        let r_jf = jit_fast.execute(unlimited);
        assert_eq!(r_jb.value, r_base.value);
        assert_eq!(r_jb.value, r_jbn.value);
        assert_eq!(r_jb.value, r_ln.value);
        assert_eq!(r_jb.value, r_ls.value);
        assert_eq!(r_jb.value, r_jf.value);
        assert_eq!(r_jb.budget_spent, r_base.budget_spent);
        assert_eq!(r_jb.budget_spent, r_jbn.budget_spent);
        assert_eq!(r_jb.budget_spent, r_ln.budget_spent);
        assert_eq!(r_jb.budget_spent, r_ls.budget_spent);

        let mut base_ctx = base_prog.new_ctx(unlimited);
        let d_base_pool = measure_median(case.min_iters, window, || {
            base_prog.execute_in_ctx(&mut base_ctx, unlimited)
        });
        let d_jb_none = measure_median(case.min_iters, window, || jit_none.execute(unlimited));
        let d_jb_fresh = measure_median(case.min_iters, window, || jit_speed.execute(unlimited));
        let mut jit_ctx = jit_speed.new_ctx(unlimited);
        let d_jb_pool = measure_median(case.min_iters, window, || {
            jit_speed.execute_in_ctx(&mut jit_ctx, unlimited)
        });
        let mut lazy_ctx = lazy_speed.new_ctx(unlimited);
        let d_lazy_pool = measure_median(case.min_iters, window, || {
            lazy_speed.execute_in_ctx(&mut lazy_ctx, unlimited)
        });
        let mut jf_ctx = jit_fast.new_ctx(unlimited);
        let d_jf_pool = measure_median(case.min_iters, window, || {
            jit_fast.execute_in_ctx(&mut jf_ctx, unlimited)
        });

        rows.push(Row {
            name: case.name,
            lower,
            loops,
            cg_none: jit_none.timings.codegen,
            link_none: jit_none.timings.link,
            cg_speed: jit_speed.timings.codegen,
            link_speed: jit_speed.timings.link,
            code_bytes: jit_speed.timings.code_bytes,
            lazy_code_bytes: ls_stats.code_bytes,
            base_compile,
            lazy_none_compile: lower + ln_stats.init_codegen + ln_stats.init_link + ln_stats.lazy_compile,
            lazy_speed_compile: lower + ls_stats.init_codegen + ls_stats.init_link + ls_stats.lazy_compile,
            lazy_compiled: ls_stats.compiled_funcs,
            lazy_total: ls_stats.total_funcs,
            d_base_pool,
            d_jb_none,
            d_jb_fresh,
            d_jb_pool,
            d_lazy_pool,
            d_jf_pool,
            cpu_speed: r_jb.budget_spent.cpu,
            cpu_base: r_base.budget_spent.cpu,
            cpu_none: r_jbn.budget_spent.cpu,
            cpu_lazy: r_ls.budget_spent.cpu,
            bytes_jit,
        });
    }

    println!("=== 1. Warm JIT Execution Timings (Tier-1 Baseline vs Tier-2 Cranelift, Pooled) ===");
    println!(
        "{:<19} | {:>5} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>8}",
        "Benchmark", "Loops", "Base-B Pol", "JIT-B(No)", "JIT-B Frsh", "JIT-B Pool", "Lazy-B Pol", "JIT-F Pool", "T2/T1"
    );
    println!("{}", "-".repeat(120));
    for r in &rows {
        let ratio = r.d_base_pool.as_secs_f64() / r.d_jb_pool.as_secs_f64();
        println!(
            "{:<19} | {:>5} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>7.2}x",
            r.name,
            r.loops,
            fmt_dur(r.d_base_pool),
            fmt_dur(r.d_jb_none),
            fmt_dur(r.d_jb_fresh),
            fmt_dur(r.d_jb_pool),
            fmt_dur(r.d_lazy_pool),
            fmt_dur(r.d_jf_pool),
            ratio,
        );
    }

    println!("\n=== 2. Compile Breakdown (Tier-1 Baseline vs Tier-2 Eager & Lazy JIT) ===");
    println!(
        "{:<19} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>13}",
        "Benchmark", "BaseCmp", "Lower", "Eager(No)", "Eager(Sp)", "Lazy(No)", "Lazy(Sp)", "FuncsUsed", "CodeKB (E->L)"
    );
    println!("{}", "-".repeat(120));
    for r in &rows {
        let eager_none = r.lower + r.cg_none + r.link_none;
        let eager_speed = r.lower + r.cg_speed + r.link_speed;
        println!(
            "{:<19} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>4}/{:<4} | {:>5.1} -> {:<4.1}",
            r.name,
            fmt_dur(r.base_compile),
            fmt_dur(r.lower),
            fmt_dur(eager_none),
            fmt_dur(eager_speed),
            fmt_dur(r.lazy_none_compile),
            fmt_dur(r.lazy_speed_compile),
            r.lazy_compiled,
            r.lazy_total,
            r.code_bytes as f64 / 1024.0,
            r.lazy_code_bytes as f64 / 1024.0,
        );
    }

    println!("\n=== 3. Cross-JIT ExBudget Parity & Bump Arena Churn ===");
    println!(
        "{:<19} | {:>14} | {:>10} | {:>10} | {:>10} | {:>12}",
        "Benchmark", "JIT CPU", "BaseDelta", "LazyDelta", "NoneDelta", "JIT ArenaMem"
    );
    println!("{}", "-".repeat(90));
    for r in &rows {
        println!(
            "{:<19} | {:>14} | {:>10} | {:>10} | {:>10} | {:>9.1} KB",
            r.name,
            r.cpu_speed,
            r.cpu_base - r.cpu_speed,
            r.cpu_lazy - r.cpu_speed,
            r.cpu_none - r.cpu_speed,
            r.bytes_jit as f64 / 1024.0,
        );
    }
}

fn load_program(path: &str) -> Program {
    let bytes = fs::read(path).unwrap_or_else(|e| {
        eprintln!("failed to read {path}: {e}");
        process::exit(1);
    });
    if path.ends_with(".flat") {
        decode_program(&bytes).unwrap_or_else(|e| {
            eprintln!("failed to decode flat {path}: {e}");
            process::exit(1);
        })
    } else if let Ok(text) = std::str::from_utf8(&bytes) {
        if text.trim_start().starts_with('(') {
            parse_program(text).unwrap_or_else(|e| {
                eprintln!("failed to parse UPLC {path}: {e}");
                process::exit(1);
            })
        } else {
            decode_program(&bytes).unwrap_or_else(|e| {
                eprintln!("failed to decode flat {path}: {e}");
                process::exit(1);
            })
        }
    } else {
        decode_program(&bytes).unwrap_or_else(|e| {
            eprintln!("failed to decode binary {path}: {e}");
            process::exit(1);
        })
    }
}

fn load_flat_ast(path: &str) -> FlatAst {
    let bytes = fs::read(path).unwrap_or_else(|e| {
        eprintln!("failed to read {path}: {e}");
        process::exit(1);
    });
    if path.ends_with(".flat") {
        decode_flat_ast(&bytes).unwrap_or_else(|e| {
            eprintln!("failed to decode flat {path}: {e}");
            process::exit(1);
        })
    } else if let Ok(text) = std::str::from_utf8(&bytes) {
        if text.trim_start().starts_with('(') {
            let prog = parse_program(text).unwrap_or_else(|e| {
                eprintln!("failed to parse UPLC {path}: {e}");
                process::exit(1);
            });
            FlatAst::from_program(&prog)
        } else {
            decode_flat_ast(&bytes).unwrap_or_else(|e| {
                eprintln!("failed to decode flat {path}: {e}");
                process::exit(1);
            })
        }
    } else {
        decode_flat_ast(&bytes).unwrap_or_else(|e| {
            eprintln!("failed to decode binary {path}: {e}");
            process::exit(1);
        })
    }
}

fn run_eval(args: &[String]) {
    if args.is_empty() {
        eprintln!("usage: uplcane eval <file> [--engine baseline|tiered|eager|lazy|fast|all] [--opt none|speed] [--unbudgeted]");
        process::exit(1);
    }
    let path = &args[0];
    let mut engine_mode = "eager";
    let mut opt_level = OptLevel::Speed;
    let mut unbudgeted = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--engine" => {
                i += 1;
                engine_mode = args.get(i).map(|s| s.as_str()).unwrap_or("eager");
            }
            "--opt" => {
                i += 1;
                opt_level = match args.get(i).map(|s| s.as_str()) {
                    Some("none") => OptLevel::None,
                    Some("speed") => OptLevel::Speed,
                    other => {
                        eprintln!("unknown opt level: {:?} (expected none|speed)", other);
                        process::exit(1);
                    }
                };
            }
            "--unbudgeted" => unbudgeted = true,
            other => {
                eprintln!("unknown flag: {other}");
                process::exit(1);
            }
        }
        i += 1;
    }

    if !matches!(
        engine_mode,
        "baseline" | "tiered" | "eager" | "lazy" | "fast" | "all"
    ) {
        eprintln!("unknown engine: {engine_mode} (expected baseline|tiered|eager|lazy|fast|all)");
        process::exit(1);
    }

    let budget = if unbudgeted {
        ExBudget::unlimited()
    } else {
        ExBudget::default_budget()
    };

    let jit = JitEngine::new().expect("init JitEngine");

    if engine_mode == "baseline" || engine_mode == "all" {
        let t_dec = Instant::now();
        let fast_ast = load_flat_ast(path);
        let dec_dur = t_dec.elapsed();
        let t_init = Instant::now();
        let compiled = jit
            .compile_baseline(
                fast_ast,
                JitConfig {
                    track_budget: !unbudgeted,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let init_dur = t_init.elapsed();
        let t_run = Instant::now();
        let res = compiled.execute(budget);
        let total_run = t_run.elapsed();
        let st = compiled.stats();
        let comp_dur = init_dur + st.lazy_compile;
        let run_dur = total_run.saturating_sub(st.lazy_compile);
        println!(
            "Baseline JIT (decode {}, compile {}, funcs {}/{}, run {}, budget {:?}): {:?}",
            fmt_dur(dec_dur),
            fmt_dur(comp_dur),
            st.compiled_funcs,
            st.total_nodes,
            fmt_dur(run_dur),
            res.budget_spent,
            res.value
        );
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
    }

    if engine_mode == "tiered" {
        let t_dec = Instant::now();
        let fast_ast = load_flat_ast(path);
        let dec_dur = t_dec.elapsed();
        let t_comp = Instant::now();
        let compiled = jit
            .compile_tiered(
                fast_ast,
                JitConfig {
                    track_budget: !unbudgeted,
                    capture_clif: false,
                    opt_level,
                },
                4,
            )
            .unwrap();
        let init_dur = t_comp.elapsed();
        let t_run = Instant::now();
        let res = compiled.execute(budget);
        let run_dur = t_run.elapsed();
        let st = compiled.baseline_stats();
        println!(
            "Tiered JIT (decode {}, init+lazy {}, run {}, promoted {}, budget {:?}): {:?}",
            fmt_dur(dec_dur),
            fmt_dur(init_dur + st.lazy_compile),
            fmt_dur(run_dur),
            compiled.is_promoted(),
            res.budget_spent,
            res.value
        );
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        return;
    }

    if engine_mode == "baseline" {
        return;
    }

    let prog = load_program(path);
    let t_low = Instant::now();
    let ir = lower_program(&prog).unwrap();
    let lower_dur = t_low.elapsed();

    if engine_mode == "eager" || engine_mode == "all" {
        let t_comp = Instant::now();
        let compiled = jit
            .compile(
                &ir,
                JitConfig {
                    track_budget: !unbudgeted,
                    capture_clif: false,
                    opt_level,
                },
            )
            .unwrap();
        let comp_dur = lower_dur + t_comp.elapsed();
        let t_run = Instant::now();
        let res = compiled.execute(budget);
        let run_dur = t_run.elapsed();
        println!(
            "Eager JIT (compile {}, run {}, budget {:?}): {:?}",
            fmt_dur(comp_dur),
            fmt_dur(run_dur),
            res.budget_spent,
            res.value
        );
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
    }

    if engine_mode == "lazy" || engine_mode == "all" {
        let t_init = Instant::now();
        let compiled = jit
            .compile_lazy(
                ir.clone(),
                JitConfig {
                    track_budget: !unbudgeted,
                    capture_clif: false,
                    opt_level,
                },
            )
            .unwrap();
        let init_dur = t_init.elapsed();
        let t_run = Instant::now();
        let res = compiled.execute(budget);
        let run_dur = t_run.elapsed();
        let st = compiled.stats();
        let comp_dur = lower_dur + init_dur + st.lazy_compile;
        println!(
            "Lazy JIT (compile {}, funcs {}/{}, run {}, budget {:?}): {:?}",
            fmt_dur(comp_dur),
            st.compiled_funcs,
            st.total_funcs,
            fmt_dur(run_dur),
            res.budget_spent,
            res.value
        );
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
    }

    if engine_mode == "fast" || engine_mode == "all" {
        let t_comp = Instant::now();
        let compiled = jit
            .compile(
                &ir,
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level,
                },
            )
            .unwrap();
        let comp_dur = lower_dur + t_comp.elapsed();
        let t_run = Instant::now();
        let res = compiled.execute(ExBudget::unlimited());
        let run_dur = t_run.elapsed();
        println!(
            "JIT-Fast (compile {}, run {}): {:?}",
            fmt_dur(comp_dur),
            fmt_dur(run_dur),
            res.value
        );
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
    }
}

fn run_inspect(args: &[String]) {
    if args.is_empty() {
        eprintln!("usage: uplcane inspect <file>");
        process::exit(1);
    }
    let prog = load_program(&args[0]);
    println!("=== AST ===");
    println!("{:#?}\n", prog);
    let ir = lower_program(&prog).unwrap();
    println!("=== CCIR ===");
    println!("{ir}");
    let compiled = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: true,
            opt_level: OptLevel::Speed,
        },
    )
    .unwrap();
    println!("=== Cranelift CLIF IR ===");
    println!("{}", compiled.clif_ir.unwrap_or_default());
}

fn geomean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let sum_ln: f64 = vals.iter().map(|v| v.max(1e-12).ln()).sum();
    (sum_ln / vals.len() as f64).exp()
}

fn contract_family(name: &str) -> &'static str {
    for prefix in [
        "auction",
        "coop",
        "crowdfunding",
        "currency",
        "escrow",
        "future",
        "game-sm",
        "guardrail",
        "multisig-sm",
        "ping-pong",
        "prism",
        "pubkey",
        "stablecoin",
        "token-account",
        "uniswap",
        "vesting",
    ] {
        if name.starts_with(prefix) {
            return prefix;
        }
    }
    "other"
}

fn run_suite(args: &[String]) {
    let dir = args
        .first()
        .map(String::as_str)
        .unwrap_or("/Users/sho/fun/cardano-plutus-vm-benchmark/data/plutus_use_cases");

    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| {
            eprintln!("failed to read suite directory {dir}: {e}");
            process::exit(1);
        })
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("flat"))
        .collect();
    files.sort();

    if files.is_empty() {
        eprintln!("no .flat files found in {dir}");
        process::exit(1);
    }

    let engine = JitEngine::new().expect("init JitEngine");
    let unlimited = ExBudget::unlimited();
    let window = Duration::from_millis(20);

    struct SuiteRow {
        name: String,
        family: &'static str,
        decode_ns: f64,
        decode_ast_ns: f64,
        base_cold_1shot_ns: f64,
        base_compile_ns: f64,
        base_warm_ns: f64,
        base_funcs: usize,
        base_code_bytes: usize,
        compile_none_ns: f64,
        compile_speed_ns: f64,
        lazy_none_compile_ns: f64,
        lazy_speed_compile_ns: f64,
        jb_none_ns: f64,
        jb_speed_ns: f64,
        lazy_none_ns: f64,
        lazy_speed_ns: f64,
        jf_speed_ns: f64,
        jit_bytes: usize,
        func_count: usize,
        lazy_compiled: usize,
        loops_count: usize,
        code_bytes: usize,
        lazy_code_bytes: usize,
    }

    let mut rows = Vec::with_capacity(files.len());
    let mut failed = 0usize;
    let mut budget_mismatches = 0usize;

    for (idx, path) in files.iter().enumerate() {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        eprint!("[{:>2}/{}] {:<28} ", idx + 1, files.len(), name);
        let bytes = fs::read(path).unwrap();

        let prog = match decode_program(&bytes) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("DECODE FAIL {name}: {e}");
                failed += 1;
                continue;
            }
        };

        let d_decode = measure_median(15, window, || decode_program(&bytes));
        let d_decode_ast = measure_median(15, window, || decode_flat_ast(&bytes));

        let flat_ast = match decode_flat_ast(&bytes) {
            Ok(fa) => fa,
            Err(e) => {
                eprintln!("FLATAST DECODE FAIL {name}: {e}");
                failed += 1;
                continue;
            }
        };

        let baseline_prog = engine
            .compile_baseline(
                flat_ast,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let r_base = baseline_prog.execute(unlimited);
        let base_stats = baseline_prog.stats();
        let base_compile = base_stats.init_compile + base_stats.lazy_compile;

        let d_base_cold_1shot = measure_median(15, window, || {
            let fa = decode_flat_ast(&bytes).unwrap();
            let bp = engine
                .compile_baseline(
                    fa,
                    JitConfig {
                        track_budget: true,
                        capture_clif: false,
                        opt_level: OptLevel::None,
                    },
                )
                .unwrap();
            bp.execute(unlimited)
        });
        let mut base_ctx = baseline_prog.new_ctx(unlimited);
        let d_base_warm =
            measure_median(25, window, || baseline_prog.execute_in_ctx(&mut base_ctx, unlimited));

        let t_low = Instant::now();
        let ir = match lower_program(&prog) {
            Ok(ir) => ir,
            Err(e) => {
                eprintln!("LOWER FAIL {name}: {e}");
                failed += 1;
                continue;
            }
        };
        let lower_dur = t_low.elapsed();
        let loops_count = ir
            .functions
            .iter()
            .filter(|f| matches!(f.kind, FuncKind::Loop(_)))
            .count();

        let jit_none = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let jit_speed = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();
        let jit_fast = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();

        let lazy_none = engine
            .compile_lazy(
                ir.clone(),
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap();
        let r_ln = lazy_none.execute(unlimited);
        let ln_stats = lazy_none.stats();

        let lazy_speed = engine
            .compile_lazy(
                ir,
                JitConfig {
                    track_budget: true,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap();
        let r_ls = lazy_speed.execute(unlimited);
        let ls_stats = lazy_speed.stats();

        let r_jbn = jit_none.execute(unlimited);
        let (r_jbs, jit_bytes) = jit_speed.execute_with_stats(unlimited);
        let r_jf = jit_fast.execute(unlimited);

        if r_jbs.value != r_base.value
            || r_jbs.value != r_jbn.value
            || r_jbs.value != r_jf.value
            || r_jbs.value != r_ln.value
            || r_jbs.value != r_ls.value
            || r_jbs.value.is_err()
        {
            eprintln!(
                "EVAL FAIL/MISMATCH {name}: base={:?} jbs={:?} jbn={:?} jf={:?} ln={:?} ls={:?}",
                r_base.value, r_jbs.value, r_jbn.value, r_jf.value, r_ln.value, r_ls.value
            );
            failed += 1;
            continue;
        }
        if r_jbs.budget_spent != r_base.budget_spent
            || r_jbs.budget_spent != r_jbn.budget_spent
            || r_jbs.budget_spent != r_ln.budget_spent
            || r_jbs.budget_spent != r_ls.budget_spent
        {
            eprintln!(
                "BUDGET MISMATCH {name}: base={:?} jbs={:?} jbn={:?} ln={:?} ls={:?}",
                r_base.budget_spent, r_jbs.budget_spent, r_jbn.budget_spent, r_ln.budget_spent, r_ls.budget_spent
            );
            budget_mismatches += 1;
        }

        let mut jbn_ctx = jit_none.new_ctx(unlimited);
        let d_jbn = measure_median(25, window, || jit_none.execute_in_ctx(&mut jbn_ctx, unlimited));
        let mut jbs_ctx = jit_speed.new_ctx(unlimited);
        let d_jbs = measure_median(25, window, || jit_speed.execute_in_ctx(&mut jbs_ctx, unlimited));
        let mut ln_ctx = lazy_none.new_ctx(unlimited);
        let d_ln = measure_median(25, window, || lazy_none.execute_in_ctx(&mut ln_ctx, unlimited));
        let mut ls_ctx = lazy_speed.new_ctx(unlimited);
        let d_ls = measure_median(25, window, || lazy_speed.execute_in_ctx(&mut ls_ctx, unlimited));
        let mut jf_ctx = jit_fast.new_ctx(unlimited);
        let d_jf = measure_median(25, window, || jit_fast.execute_in_ctx(&mut jf_ctx, unlimited));

        let compile_none = lower_dur + jit_none.timings.codegen + jit_none.timings.link;
        let compile_speed = lower_dur + jit_speed.timings.codegen + jit_speed.timings.link;
        let lazy_none_compile =
            lower_dur + ln_stats.init_codegen + ln_stats.init_link + ln_stats.lazy_compile;
        let lazy_speed_compile =
            lower_dur + ls_stats.init_codegen + ls_stats.init_link + ls_stats.lazy_compile;
        eprintln!(
            "ok (base_cold {}, base_warm {}, jit {}, lazy_cmp {}, loops={})",
            fmt_dur(d_base_cold_1shot),
            fmt_dur(d_base_warm),
            fmt_dur(d_jbs),
            fmt_dur(lazy_speed_compile),
            loops_count
        );

        rows.push(SuiteRow {
            family: contract_family(&name),
            name,
            decode_ns: d_decode.as_secs_f64() * 1e9,
            decode_ast_ns: d_decode_ast.as_secs_f64() * 1e9,
            base_cold_1shot_ns: d_base_cold_1shot.as_secs_f64() * 1e9,
            base_compile_ns: base_compile.as_secs_f64() * 1e9,
            base_warm_ns: d_base_warm.as_secs_f64() * 1e9,
            base_funcs: base_stats.compiled_funcs,
            base_code_bytes: base_stats.code_bytes,
            compile_none_ns: compile_none.as_secs_f64() * 1e9,
            compile_speed_ns: compile_speed.as_secs_f64() * 1e9,
            lazy_none_compile_ns: lazy_none_compile.as_secs_f64() * 1e9,
            lazy_speed_compile_ns: lazy_speed_compile.as_secs_f64() * 1e9,
            jb_none_ns: d_jbn.as_secs_f64() * 1e9,
            jb_speed_ns: d_jbs.as_secs_f64() * 1e9,
            lazy_none_ns: d_ln.as_secs_f64() * 1e9,
            lazy_speed_ns: d_ls.as_secs_f64() * 1e9,
            jf_speed_ns: d_jf.as_secs_f64() * 1e9,
            jit_bytes,
            func_count: jit_speed.timings.func_count,
            lazy_compiled: ls_stats.compiled_funcs,
            loops_count,
            code_bytes: jit_speed.timings.code_bytes,
            lazy_code_bytes: ls_stats.code_bytes,
        });
    }

    let total = files.len();
    let passed = rows.len();
    println!("=== Plutus Use-Cases Suite ({dir}) ===");
    println!("Coverage: {passed}/{total} passed, {failed} failed, {budget_mismatches} ExBudget mismatches\n");

    let gm_decode = geomean(&rows.iter().map(|r| r.decode_ns).collect::<Vec<_>>());
    let gm_decode_ast = geomean(&rows.iter().map(|r| r.decode_ast_ns).collect::<Vec<_>>());
    let gm_base_cold_1shot = geomean(&rows.iter().map(|r| r.base_cold_1shot_ns).collect::<Vec<_>>());
    let gm_base_compile = geomean(&rows.iter().map(|r| r.base_compile_ns).collect::<Vec<_>>());
    let gm_base_warm = geomean(&rows.iter().map(|r| r.base_warm_ns).collect::<Vec<_>>());
    let gm_c_none = geomean(&rows.iter().map(|r| r.compile_none_ns).collect::<Vec<_>>());
    let gm_c_speed = geomean(&rows.iter().map(|r| r.compile_speed_ns).collect::<Vec<_>>());
    let gm_lc_none = geomean(&rows.iter().map(|r| r.lazy_none_compile_ns).collect::<Vec<_>>());
    let gm_lc_speed = geomean(&rows.iter().map(|r| r.lazy_speed_compile_ns).collect::<Vec<_>>());
    let gm_jbn_eval = geomean(&rows.iter().map(|r| r.jb_none_ns).collect::<Vec<_>>());
    let gm_jbs_eval = geomean(&rows.iter().map(|r| r.jb_speed_ns).collect::<Vec<_>>());
    let gm_ln_eval = geomean(&rows.iter().map(|r| r.lazy_none_ns).collect::<Vec<_>>());
    let gm_ls_eval = geomean(&rows.iter().map(|r| r.lazy_speed_ns).collect::<Vec<_>>());
    let gm_jf_eval = geomean(&rows.iter().map(|r| r.jf_speed_ns).collect::<Vec<_>>());

    let gm_base_e2e = geomean(&rows.iter().map(|r| r.decode_ast_ns + r.base_warm_ns).collect::<Vec<_>>());
    let gm_jbn_e2e = geomean(&rows.iter().map(|r| r.decode_ns + r.jb_none_ns).collect::<Vec<_>>());
    let gm_jbs_e2e = geomean(&rows.iter().map(|r| r.decode_ns + r.jb_speed_ns).collect::<Vec<_>>());
    let gm_ln_e2e = geomean(&rows.iter().map(|r| r.decode_ns + r.lazy_none_ns).collect::<Vec<_>>());
    let gm_ls_e2e = geomean(&rows.iter().map(|r| r.decode_ns + r.lazy_speed_ns).collect::<Vec<_>>());
    let gm_jf_e2e = geomean(&rows.iter().map(|r| r.decode_ns + r.jf_speed_ns).collect::<Vec<_>>());
    let gm_cold_eager_e2e = geomean(
        &rows
            .iter()
            .map(|r| r.decode_ns + r.compile_speed_ns + r.jb_speed_ns)
            .collect::<Vec<_>>(),
    );
    let gm_cold_lazy_none_e2e = geomean(
        &rows
            .iter()
            .map(|r| r.decode_ns + r.lazy_none_compile_ns + r.lazy_none_ns)
            .collect::<Vec<_>>(),
    );
    let gm_cold_lazy_speed_e2e = geomean(
        &rows
            .iter()
            .map(|r| r.decode_ns + r.lazy_speed_compile_ns + r.lazy_speed_ns)
            .collect::<Vec<_>>(),
    );

    let fmt_ns = |ns: f64| fmt_dur(Duration::from_secs_f64(ns / 1e9));

    println!("=== Geometric Mean Across {passed} Scripts ===");
    println!(
        "{:<32} | {:>12} | {:>12} | {:>10}",
        "JIT Engine / Mode", "Eval Only", "Decode+Eval", "vs T1-Warm"
    );
    println!("{}", "-".repeat(76));
    for (label, eval_ns, e2e_ns) in [
        (
            "Tier-1 Baseline Cold 1-Shot",
            gm_base_compile + gm_base_warm,
            gm_base_cold_1shot,
        ),
        ("Tier-1 Baseline Warm", gm_base_warm, gm_base_e2e),
        ("Tier-2 Eager JIT-B (opt=none)", gm_jbn_eval, gm_jbn_e2e),
        ("Tier-2 Eager JIT-B (opt=speed)", gm_jbs_eval, gm_jbs_e2e),
        ("Tier-2 Lazy JIT-B  (opt=none)", gm_ln_eval, gm_ln_e2e),
        ("Tier-2 Lazy JIT-B  (opt=speed)", gm_ls_eval, gm_ls_e2e),
        ("Tier-2 JIT-Fast    (opt=speed)", gm_jf_eval, gm_jf_e2e),
        (
            "Tier-2 Lazy Cold 1-Shot (none)",
            gm_lc_none + gm_ln_eval,
            gm_cold_lazy_none_e2e,
        ),
        (
            "Tier-2 Lazy Cold 1-Shot (speed)",
            gm_lc_speed + gm_ls_eval,
            gm_cold_lazy_speed_e2e,
        ),
        (
            "Tier-2 Eager Cold 1-Shot (spd)",
            gm_c_speed + gm_jbs_eval,
            gm_cold_eager_e2e,
        ),
    ] {
        println!(
            "{:<32} | {:>12} | {:>12} | {:>9.2}x",
            label,
            fmt_ns(eval_ns),
            fmt_ns(e2e_ns),
            gm_base_warm / eval_ns,
        );
    }

    let gm_jit_mem = geomean(&rows.iter().map(|r| r.jit_bytes as f64).collect::<Vec<_>>());
    let gm_funcs = geomean(&rows.iter().map(|r| r.func_count as f64).collect::<Vec<_>>());
    let gm_lazy_funcs = geomean(&rows.iter().map(|r| r.lazy_compiled.max(1) as f64).collect::<Vec<_>>());
    let gm_base_funcs = geomean(&rows.iter().map(|r| r.base_funcs.max(1) as f64).collect::<Vec<_>>());
    let total_loops: usize = rows.iter().map(|r| r.loops_count).sum();
    let gm_code_kb = geomean(&rows.iter().map(|r| r.code_bytes as f64).collect::<Vec<_>>()) / 1024.0;
    let gm_lazy_kb =
        geomean(&rows.iter().map(|r| r.lazy_code_bytes.max(1) as f64).collect::<Vec<_>>()) / 1024.0;
    let gm_base_kb =
        geomean(&rows.iter().map(|r| r.base_code_bytes.max(1) as f64).collect::<Vec<_>>()) / 1024.0;
    let total_base_ms: f64 = rows.iter().map(|r| r.base_compile_ns).sum::<f64>() / 1e6;
    let total_compile_s: f64 = rows.iter().map(|r| r.compile_speed_ns).sum::<f64>() / 1e9;
    let total_lazy_s: f64 = rows.iter().map(|r| r.lazy_speed_compile_ns).sum::<f64>() / 1e9;

    println!("\n=== Flat Decode, Tier-1 vs Tier-2 Compile Cost, & Arena Allocation ===");
    println!(
        "Flat Decode (Term): {} | FlatAst Decode: {} ({:.2}x)",
        fmt_ns(gm_decode),
        fmt_ns(gm_decode_ast),
        gm_decode / gm_decode_ast
    );
    println!(
        "Tier-1 Baseline Compile: {} (total {:.1} ms across {}, {:.1}x faster than Tier-2 Lazy none) | True Cold 1-Shot (Dec+Cmp+Exec): {}",
        fmt_ns(gm_base_compile),
        total_base_ms,
        passed,
        gm_lc_none / gm_base_compile,
        fmt_ns(gm_base_cold_1shot),
    );
    println!(
        "Tier-2 Eager(none): {} | Eager(speed): {} (total {:.2}s) | Lazy(none): {} | Lazy(speed): {} (total {:.2}s)",
        fmt_ns(gm_c_none),
        fmt_ns(gm_c_speed),
        total_compile_s,
        fmt_ns(gm_lc_none),
        fmt_ns(gm_lc_speed),
        total_lazy_s,
    );
    println!(
        "Geomean Funcs: {:.1} T1 ({:.1} KB) | {:.1} -> {:.1} T2 ({:.1} -> {:.1} KB) | Loops: {} | JIT ArenaMem: {:.1} KB",
        gm_base_funcs,
        gm_base_kb,
        gm_funcs,
        gm_lazy_funcs,
        gm_code_kb,
        gm_lazy_kb,
        total_loops,
        gm_jit_mem / 1024.0,
    );

    println!("\n=== Per-Contract-Family Geometric Mean ===");
    println!(
        "{:<14} | {:>5} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10}",
        "Family", "Count", "Base Cold", "Base Warm", "T2 JIT-B", "T2 JIT-F", "BaseCmp", "T2 LazyCmp"
    );
    println!("{}", "-".repeat(100));
    let mut families: Vec<&'static str> = rows.iter().map(|r| r.family).collect();
    families.sort_unstable();
    families.dedup();
    for fam in families {
        let frows: Vec<&SuiteRow> = rows.iter().filter(|r| r.family == fam).collect();
        let g_bcold = geomean(&frows.iter().map(|r| r.base_cold_1shot_ns).collect::<Vec<_>>());
        let g_bwarm = geomean(&frows.iter().map(|r| r.base_warm_ns).collect::<Vec<_>>());
        let g_jbs = geomean(&frows.iter().map(|r| r.jb_speed_ns).collect::<Vec<_>>());
        let g_jfs = geomean(&frows.iter().map(|r| r.jf_speed_ns).collect::<Vec<_>>());
        let g_bcmp = geomean(&frows.iter().map(|r| r.base_compile_ns).collect::<Vec<_>>());
        let g_lcmp = geomean(&frows.iter().map(|r| r.lazy_speed_compile_ns).collect::<Vec<_>>());
        println!(
            "{:<14} | {:>5} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10} | {:>10}",
            fam,
            frows.len(),
            fmt_ns(g_bcold),
            fmt_ns(g_bwarm),
            fmt_ns(g_jbs),
            fmt_ns(g_jfs),
            fmt_ns(g_bcmp),
            fmt_ns(g_lcmp),
        );
    }

    let mut by_cold: Vec<&SuiteRow> = rows.iter().collect();
    by_cold.sort_by(|a, b| a.base_cold_1shot_ns.partial_cmp(&b.base_cold_1shot_ns).unwrap());

    println!("\n=== Top 5 Fastest & Slowest Cold 1-Shot Scripts (Tier-1 Baseline Decode+Compile+Exec) ===");
    for r in by_cold.iter().take(5) {
        println!(
            "  FAST {:<28} Cold {:>9} (Dec {:>8}, Cmp {:>8}, Warm {:>8}), T2 LazyCmp {:>9}",
            r.name,
            fmt_ns(r.base_cold_1shot_ns),
            fmt_ns(r.decode_ast_ns),
            fmt_ns(r.base_compile_ns),
            fmt_ns(r.base_warm_ns),
            fmt_ns(r.lazy_speed_compile_ns)
        );
    }
    for r in by_cold.iter().rev().take(5) {
        println!(
            "  SLOW {:<28} Cold {:>9} (Dec {:>8}, Cmp {:>8}, Warm {:>8}), T2 LazyCmp {:>9}",
            r.name,
            fmt_ns(r.base_cold_1shot_ns),
            fmt_ns(r.decode_ast_ns),
            fmt_ns(r.base_compile_ns),
            fmt_ns(r.base_warm_ns),
            fmt_ns(r.lazy_speed_compile_ns)
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("uplcane — Experimental 2-Tier JIT Runtime for Untyped Plutus Core");
        eprintln!("Usage:");
        eprintln!("  uplcane bench");
        eprintln!("  uplcane analyze");
        eprintln!("  uplcane suite [dir]");
        eprintln!("  uplcane conformance [dir]");
        eprintln!("  uplcane eval <file> [--engine baseline|tiered|eager|lazy|fast|all] [--opt none|speed] [--unbudgeted]");
        eprintln!("  uplcane gameboy [--rom demo|selftest|<path.gb>] [--frames N] [--engine fast|lazy|eager|baseline] [--out file.png] [--dump-uplc file.uplc] [--no-render] [--full]");
        eprintln!("  uplcane inspect <file>");
        process::exit(1);
    }

    match args[1].as_str() {
        "bench" => run_bench(),
        "analyze" => run_analyze(),
        "suite" => run_suite(&args[2..]),
        "conformance" => run_conformance(&args[2..]),
        "eval" => run_eval(&args[2..]),
        "gameboy" => run_gameboy(&args[2..]),
        "inspect" => run_inspect(&args[2..]),
        other => {
            eprintln!("unknown subcommand: {other}");
            process::exit(1);
        }
    }
}

fn collect_uplc_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_uplc_files(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("uplc") {
            out.push(p);
        }
    }
}

fn run_conformance(args: &[String]) {
    let dir = args
        .first()
        .map(String::as_str)
        .unwrap_or("/Users/sho/fun/plutuss/plutus/plutus-conformance/test-cases/uplc/evaluation");
    let suite_dir = Path::new(dir);
    let mut files = Vec::new();
    collect_uplc_files(suite_dir, &mut files);
    if files.is_empty() {
        eprintln!("no .uplc files found in {dir}");
        process::exit(1);
    }

    let engine = JitEngine::new().expect("init JitEngine");
    let budget = ExBudget::unlimited();
    let mut passed = 0usize;
    let mut failed = Vec::new();

    for path in &files {
        let rel = path.strip_prefix(suite_dir).unwrap_or(path).display().to_string();
        let src = fs::read_to_string(path).unwrap();
        let exp_path = path.with_extension("uplc.expected");
        let expected = fs::read_to_string(&exp_path).unwrap().trim().to_owned();

        let err: Option<String> = match expected.as_str() {
            "parse error" => match parse_program(&src) {
                Ok(_) => Some("expected parse error".into()),
                Err(_) => None,
            },
            "evaluation failure" => match parse_program(&src) {
                Err(e) => Some(format!("parse error (expected eval fail): {e}")),
                Ok(prog) => {
                    let fast_ast = FlatAst::from_program(&prog);
                    let baseline = engine
                        .compile_baseline(
                            fast_ast,
                            JitConfig {
                                track_budget: true,
                                capture_clif: false,
                                opt_level: OptLevel::None,
                            },
                        )
                        .unwrap();
                    if baseline.execute_term(budget).is_ok() {
                        Some("Baseline JIT succeeded (expected failure)".into())
                    } else {
                        let ir = lower_program_with_readback(&prog).unwrap();
                        let jit = engine
                            .compile(
                                &ir,
                                JitConfig {
                                    track_budget: true,
                                    capture_clif: false,
                                    opt_level: OptLevel::None,
                                },
                            )
                            .unwrap();
                        if jit.execute_term(budget).is_ok() {
                            Some("JIT succeeded (expected failure)".into())
                        } else {
                            let lazy = engine
                                .compile_lazy(
                                    ir,
                                    JitConfig {
                                        track_budget: true,
                                        capture_clif: false,
                                        opt_level: OptLevel::None,
                                    },
                                )
                                .unwrap();
                            if lazy.execute_term(budget).is_ok() {
                                Some("Lazy JIT succeeded (expected failure)".into())
                            } else {
                                None
                            }
                        }
                    }
                }
            },
            exp_src => match (parse_program(&src), parse_program(exp_src)) {
                (Err(e), _) => Some(format!("input parse error: {e}")),
                (_, Err(e)) => Some(format!("expected parse error: {e}")),
                (Ok(prog), Ok(exp_prog)) => {
                    let fast_ast = FlatAst::from_program(&prog);
                    let baseline = engine
                        .compile_baseline(
                            fast_ast,
                            JitConfig {
                                track_budget: true,
                                capture_clif: false,
                                opt_level: OptLevel::None,
                            },
                        )
                        .unwrap();
                    match baseline.execute_term(budget) {
                        Err(e) => Some(format!("Baseline JIT err: {e}")),
                        Ok(t_base) if !alpha_eq_term(&t_base, &exp_prog.term) => {
                            Some(format!("Baseline JIT value mismatch\n    got: {t_base:?}\n    exp: {:?}", exp_prog.term))
                        }
                        Ok(_) => {
                            let ir = lower_program_with_readback(&prog).unwrap();
                            let jit = engine
                                .compile(
                                    &ir,
                                    JitConfig {
                                        track_budget: true,
                                        capture_clif: false,
                                        opt_level: OptLevel::None,
                                    },
                                )
                                .unwrap();
                            match jit.execute_term(budget) {
                                Err(e) => Some(format!("JIT err: {e}")),
                                Ok(t_jit) if !alpha_eq_term(&t_jit, &exp_prog.term) => {
                                    Some(format!("JIT value mismatch\n    got: {t_jit:?}\n    exp: {:?}", exp_prog.term))
                                }
                                Ok(_) => {
                                    let lazy = engine
                                        .compile_lazy(
                                            ir,
                                            JitConfig {
                                                track_budget: true,
                                                capture_clif: false,
                                                opt_level: OptLevel::None,
                                            },
                                        )
                                        .unwrap();
                                    match lazy.execute_term(budget) {
                                        Err(e) => Some(format!("Lazy JIT err: {e}")),
                                        Ok(t_lazy) if !alpha_eq_term(&t_lazy, &exp_prog.term) => {
                                            Some(format!("Lazy JIT value mismatch\n    got: {t_lazy:?}\n    exp: {:?}", exp_prog.term))
                                        }
                                        Ok(_) => {
                                            let b_base = baseline.execute(ExBudget::default_budget());
                                            let b_jit = jit.execute(ExBudget::default_budget());
                                            let b_lazy = lazy.execute(ExBudget::default_budget());
                                            if b_base.budget_spent != b_jit.budget_spent
                                                || b_jit.budget_spent != b_lazy.budget_spent
                                            {
                                                Some(format!(
                                                    "Budget delta BASE={:?} JIT={:?} LAZY={:?}",
                                                    b_base.budget_spent, b_jit.budget_spent, b_lazy.budget_spent
                                                ))
                                            } else {
                                                None
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        };
        if let Some(msg) = err {
            failed.push((rel, msg));
        } else {
            passed += 1;
        }
    }

    println!("Conformance ({dir}): {passed}/{} PASSED, {} FAILED", files.len(), failed.len());
    for (rel, msg) in failed.iter().take(40) {
        println!("  FAIL {rel}: {msg}");
    }
    if !failed.is_empty() {
        process::exit(1);
    }
}

fn run_gameboy(args: &[String]) {
    let mut rom_spec = "demo".to_string();
    let mut frames: u32 = 60;
    let mut engine_mode = "fast".to_string();
    let mut out_png: Option<String> = None;
    let mut dump_uplc: Option<String> = None;
    let mut render = true;
    let mut full_res = false;
    let mut joypad: u8 = 0;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--rom" => {
                i += 1;
                rom_spec = args
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| panic!("--rom requires value"));
            }
            "--frames" => {
                i += 1;
                frames = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| {
                        eprintln!("--frames expects positive integer");
                        process::exit(1);
                    });
            }
            "--engine" => {
                i += 1;
                engine_mode = args
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| panic!("--engine requires value"));
            }
            "--out" => {
                i += 1;
                out_png = args.get(i).cloned();
            }
            "--dump-uplc" => {
                i += 1;
                dump_uplc = args.get(i).cloned();
            }
            "--no-render" => render = false,
            "--full" => full_res = true,
            "--joypad" => {
                i += 1;
                joypad = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
            }
            other => {
                eprintln!("unknown gameboy flag: {other}");
                process::exit(1);
            }
        }
        i += 1;
    }

    let rom_bytes = match rom_spec.as_str() {
        "demo" => build_demo_rom(),
        "selftest" => build_selftest_rom(),
        path => fs::read(path).unwrap_or_else(|e| {
            eprintln!("failed to read ROM '{path}': {e}");
            process::exit(1);
        }),
    };

    let t_build = Instant::now();
    let uplc = build_gameboy_uplc(&rom_bytes, frames, joypad, render);
    let node_count = uplc.node_count();
    if let Some(ref dump_path) = dump_uplc {
        let txt = uplc.to_uplc_text();
        fs::write(dump_path, txt).unwrap_or_else(|e| {
            eprintln!("failed to write '{dump_path}': {e}");
            process::exit(1);
        });
        println!("Dumped pure UPLC 1.1.0 Game Boy emulator to {dump_path} ({node_count} nodes)");
    }
    let prog = uplc.to_program();
    let build_dt = t_build.elapsed();

    let engine = JitEngine::new().expect("init JitEngine");
    let budget = ExBudget::unlimited();

    let (compile_dt, run_dt, eval_res) = match engine_mode.as_str() {
        "baseline" => {
            let fast_ast = FlatAst::from_program(&prog);
            let tc = Instant::now();
            let compiled = engine
                .compile_baseline(
                    fast_ast,
                    JitConfig {
                        track_budget: false,
                        capture_clif: false,
                        opt_level: OptLevel::None,
                    },
                )
                .unwrap();
            let c_dt = tc.elapsed();
            let tr = Instant::now();
            let res = compiled.execute(budget);
            let r_dt = tr.elapsed();
            (c_dt, r_dt, res)
        }
        "eager" | "fast" => {
            let track_budget = engine_mode != "fast";
            let tc = Instant::now();
            let ir = lower_program(&prog).unwrap();
            let compiled = engine
                .compile(
                    &ir,
                    JitConfig {
                        track_budget,
                        capture_clif: false,
                        opt_level: OptLevel::Speed,
                    },
                )
                .unwrap();
            let c_dt = tc.elapsed();
            let tr = Instant::now();
            let res = compiled.execute(budget);
            let r_dt = tr.elapsed();
            (c_dt, r_dt, res)
        }
        "lazy" => {
            let tc = Instant::now();
            let ir = lower_program(&prog).unwrap();
            let compiled = engine
                .compile_lazy(
                    ir,
                    JitConfig {
                        track_budget: false,
                        capture_clif: false,
                        opt_level: OptLevel::Speed,
                    },
                )
                .unwrap();
            let c_dt = tc.elapsed();
            let tr = Instant::now();
            let res = compiled.execute(budget);
            let r_dt = tr.elapsed();
            (c_dt, r_dt, res)
        }
        other => {
            eprintln!("unknown engine '{other}' (expected fast|lazy|eager|baseline)");
            process::exit(1);
        }
    };

    let gb = GameBoyRunResult::decode(&eval_res).unwrap_or_else(|e| {
        eprintln!("Game Boy UPLC decode error: {e}");
        process::exit(1);
    });

    let run_s = run_dt.as_secs_f64().max(1e-9);
    let mhz = (gb.total_cycles as f64) / run_s / 1_000_000.0;
    let fps = (frames as f64) / run_s;
    let dmg_speedup = (gb.total_cycles as f64) / (run_s * GB_CPU_HZ);

    println!(
        "=== UPLC Game Boy (rom={rom_spec}, engine={engine_mode}, frames={frames}, render={render}) ==="
    );
    println!(
        "UPLC AST: {node_count} nodes (build {:.2} ms) | JIT compile: {:.2} ms | Run: {:.2} ms",
        build_dt.as_secs_f64() * 1000.0,
        compile_dt.as_secs_f64() * 1000.0,
        run_dt.as_secs_f64() * 1000.0,
    );
    println!(
        "Speed: {} T-cycles -> {:.2} MHz ({:.2}x DMG 4.19 MHz) | {:.1} FPS",
        gb.total_cycles, mhz, dmg_speedup, fps
    );
    println!(
        "Regs: PC=0x{:04X} SP=0x{:04X} A={:02X} F={:02X} BC={:02X}{:02X} DE={:02X}{:02X} HL={:02X}{:02X}",
        gb.pc, gb.sp, gb.a, gb.f, gb.b, gb.c, gb.d, gb.e, gb.h, gb.l
    );
    if !gb.serial.is_empty() {
        println!("Serial: {:?}", String::from_utf8_lossy(&gb.serial));
    }
    if render && !gb.framebuffer.is_empty() {
        if let Some(ref png_path) = out_png {
            write_png_dmg(Path::new(png_path), &gb.framebuffer, 3).unwrap_or_else(|e| {
                eprintln!("failed to write PNG '{png_path}': {e}");
                process::exit(1);
            });
            println!("Saved 480x432 DMG PNG to {png_path}");
        }
        print!("{}", render_ansi_dmg(&gb.framebuffer, full_res));
    }
}
