#[cfg(feature = "cranelift")]
mod imp {
use std::env;
use std::fs;
use std::process;
use std::time::{Duration, Instant};

use uplcrane::{
    Constant, EvalError, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue, Program,
    Term, compile_jit, decode_flat_ast, decode_program, lower_program, parse_program,
};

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

fn apply_string_args(mut prog: Program, apply_strings: &[String]) -> Program {
    for s in apply_strings {
        prog.term = Term::Apply(
            Box::new(prog.term),
            Box::new(Term::Constant(Constant::String(s.clone()))),
        );
    }
    prog
}

fn format_result(res: &Result<OutputValue, EvalError>, out_path: Option<&str>) -> String {
    if let Some(path) = out_path {
        match res {
            Ok(OutputValue::Constant(Constant::ByteString(bs))) => {
                fs::write(path, bs).unwrap_or_else(|e| {
                    eprintln!("failed to write {path}: {e}");
                    process::exit(1);
                });
                return format!("Ok(ByteString({} bytes -> {path}))", bs.len());
            }
            Ok(OutputValue::Constant(Constant::String(s))) => {
                fs::write(path, s.as_bytes()).unwrap_or_else(|e| {
                    eprintln!("failed to write {path}: {e}");
                    process::exit(1);
                });
                return format!("Ok(String({} bytes -> {path}))", s.len());
            }
            _ => {}
        }
    }
    format!("{res:?}")
}

/// Exit code for a finished eval: `1` on trap, the (masked to `0..=255`)
/// integer result under `--exit-int`, otherwise `None` (exit `0`).
fn process_exit_code(res: &Result<OutputValue, EvalError>, exit_int: bool) -> Option<i32> {
    match res {
        Err(_) => Some(1),
        Ok(OutputValue::Constant(Constant::Integer(n))) if exit_int => {
            let modulus = num_bigint::BigInt::from(256);
            let masked = ((n % &modulus) + &modulus) % &modulus;
            let code = masked.to_string().parse::<i32>().unwrap_or(0);
            Some(code)
        }
        _ => None,
    }
}

fn maybe_exit(res: &Result<OutputValue, EvalError>, exit_int: bool) {
    if let Some(code) = process_exit_code(res, exit_int) {
        process::exit(code);
    }
}

fn run_eval(args: &[String]) {
    if args.is_empty() {
        eprintln!("usage: uplcrane eval <file> [--engine baseline|tiered|eager|lazy|fast|all] [--opt none|speed] [--unbudgeted] [--out <path>] [--apply-string <str>] [--exit-int] [-v|--verbose]");
        process::exit(1);
    }
    let path = &args[0];
    let mut engine_mode = "eager";
    let mut opt_level = OptLevel::Speed;
    let mut unbudgeted = false;
    let mut exit_int = false;
    let mut verbose = false;
    let mut out_path: Option<&str> = None;
    let mut apply_strings: Vec<String> = Vec::new();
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
            "--exit-int" => exit_int = true,
            "--out" => {
                i += 1;
                out_path = Some(args.get(i).map(|s| s.as_str()).unwrap_or_else(|| {
                    eprintln!("--out requires a file path");
                    process::exit(1);
                }));
            }
            "--apply-string" => {
                i += 1;
                let s = args.get(i).unwrap_or_else(|| {
                    eprintln!("--apply-string requires a string argument");
                    process::exit(1);
                });
                apply_strings.push(s.clone());
            }
            "-v" | "--verbose" => verbose = true,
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
        let fast_ast = if apply_strings.is_empty() {
            load_flat_ast(path)
        } else {
            FlatAst::from_program(&apply_string_args(load_program(path), &apply_strings))
        };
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
        let shown = format_result(&res.value, out_path);
        if verbose {
            println!(
                "Baseline JIT (decode {}, compile {}, funcs {}/{}, run {}, budget {:?}): {}",
                fmt_dur(dec_dur),
                fmt_dur(comp_dur),
                st.compiled_funcs,
                st.total_nodes,
                fmt_dur(run_dur),
                res.budget_spent,
                shown
            );
        } else {
            println!("Baseline JIT ({}): {}", fmt_dur(run_dur), shown);
        }
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        maybe_exit(&res.value, exit_int);
    }

    if engine_mode == "tiered" {
        let t_dec = Instant::now();
        let fast_ast = if apply_strings.is_empty() {
            load_flat_ast(path)
        } else {
            FlatAst::from_program(&apply_string_args(load_program(path), &apply_strings))
        };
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
        let shown = format_result(&res.value, out_path);
        if verbose {
            println!(
                "Tiered JIT (decode {}, init+lazy {}, run {}, promoted {}, budget {:?}): {}",
                fmt_dur(dec_dur),
                fmt_dur(init_dur + st.lazy_compile),
                fmt_dur(run_dur),
                compiled.is_promoted(),
                res.budget_spent,
                shown
            );
        } else {
            println!("Tiered JIT ({}): {}", fmt_dur(run_dur), shown);
        }
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        maybe_exit(&res.value, exit_int);
        return;
    }

    if engine_mode == "baseline" {
        return;
    }

    let prog = apply_string_args(load_program(path), &apply_strings);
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
        let shown = format_result(&res.value, out_path);
        if verbose {
            println!(
                "Eager JIT (lower {}, compile {}, run {}, budget {:?}): {}",
                fmt_dur(lower_dur),
                fmt_dur(comp_dur),
                fmt_dur(run_dur),
                res.budget_spent,
                shown
            );
        } else {
            println!("Eager JIT ({}): {}", fmt_dur(run_dur), shown);
        }
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        maybe_exit(&res.value, exit_int);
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
        let shown = format_result(&res.value, out_path);
        if verbose {
            println!(
                "Lazy JIT (compile {}, funcs {}/{}, run {}, budget {:?}): {}",
                fmt_dur(comp_dur),
                st.compiled_funcs,
                st.total_funcs,
                fmt_dur(run_dur),
                res.budget_spent,
                shown
            );
        } else {
            println!("Lazy JIT ({}): {}", fmt_dur(run_dur), shown);
        }
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        maybe_exit(&res.value, exit_int);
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
        let shown = format_result(&res.value, out_path);
        if verbose {
            println!(
                "JIT-Fast (compile {}, run {}): {}",
                fmt_dur(comp_dur),
                fmt_dur(run_dur),
                shown
            );
        } else {
            println!("JIT-Fast ({}): {}", fmt_dur(run_dur), shown);
        }
        if !res.logs.is_empty() {
            println!("  logs: {:?}", res.logs);
        }
        maybe_exit(&res.value, exit_int);
    }
}

fn run_inspect(args: &[String]) {
    if args.is_empty() {
        eprintln!("usage: uplcrane inspect <file>");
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

pub fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("uplcrane — Experimental 2-Tier JIT Runtime for Untyped Plutus Core");
        eprintln!("Usage:");
        eprintln!("  uplcrane eval <file> [--engine baseline|tiered|eager|lazy|fast|all] [--opt none|speed] [--unbudgeted] [--out <path>] [--apply-string <str>] [--exit-int] [-v|--verbose]");
        eprintln!("  uplcrane inspect <file>");
        process::exit(1);
    }

    match args[1].as_str() {
        "eval" => run_eval(&args[2..]),
        "inspect" => run_inspect(&args[2..]),
        other => {
            eprintln!("unknown subcommand: {other}");
            process::exit(1);
        }
    }
}

}

#[cfg(feature = "cranelift")]
fn main() {
    imp::main()
}

#[cfg(not(feature = "cranelift"))]
fn main() {
    eprintln!("uplcrane: the native JIT CLI requires the `cranelift` feature");
    eprintln!("(this build was compiled with --no-default-features, e.g. for wasm32)");
}
