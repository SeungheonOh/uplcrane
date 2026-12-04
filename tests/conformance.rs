use std::path::Path;
use uplcane::{
    ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, alpha_eq_term, lower_program_with_readback,
    parse_program,
};

fn collect_uplc(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_uplc(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("uplc") {
            out.push(p);
        }
    }
}

#[test]
fn test_plutus_official_conformance() {
    let suite_dir = Path::new("/Users/sho/fun/plutuss/plutus/plutus-conformance/test-cases/uplc/evaluation");
    if !suite_dir.exists() {
        return;
    }

    let mut files = Vec::new();
    collect_uplc(suite_dir, &mut files);
    assert!(!files.is_empty(), "no .uplc conformance files found");

    let engine = JitEngine::new().expect("init JitEngine");
    let budget = ExBudget::unlimited();
    let mut failures = Vec::new();

    for path in &files {
        let rel = path.strip_prefix(suite_dir).unwrap_or(path).display().to_string();
        let src = std::fs::read_to_string(path).unwrap();
        let exp_path = path.with_extension("uplc.expected");
        let expected = std::fs::read_to_string(&exp_path).unwrap().trim().to_owned();

        match expected.as_str() {
            "parse error" => {
                if let Ok(prog) = parse_program(&src) {
                    failures.push(format!("{rel}: expected parse error, got {prog:?}"));
                }
            }
            "evaluation failure" => {
                let prog = match parse_program(&src) {
                    Ok(p) => p,
                    Err(e) => {
                        failures.push(format!("{rel}: parse failed (expected evaluation failure): {e}"));
                        continue;
                    }
                };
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
                    failures.push(format!("{rel}: Baseline JIT unexpectedly succeeded"));
                    continue;
                }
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
                    failures.push(format!("{rel}: JIT unexpectedly succeeded"));
                    continue;
                }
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
                    failures.push(format!("{rel}: Lazy JIT unexpectedly succeeded"));
                    continue;
                }
            }
            exp_src => {
                let prog = match parse_program(&src) {
                    Ok(p) => p,
                    Err(e) => {
                        failures.push(format!("{rel}: input parse error: {e}"));
                        continue;
                    }
                };
                let exp_prog = match parse_program(exp_src) {
                    Ok(p) => p,
                    Err(e) => {
                        failures.push(format!("{rel}: expected parse error: {e}"));
                        continue;
                    }
                };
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
                let t_base = match baseline.execute_term(budget) {
                    Ok(t) => t,
                    Err(e) => {
                        failures.push(format!("{rel}: Baseline JIT error: {e}"));
                        continue;
                    }
                };
                if !alpha_eq_term(&t_base, &exp_prog.term) {
                    failures.push(format!("{rel}: Baseline JIT value mismatch\n  got: {t_base:?}\n  exp: {:?}", exp_prog.term));
                    continue;
                }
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
                let t_jit = match jit.execute_term(budget) {
                    Ok(t) => t,
                    Err(e) => {
                        failures.push(format!("{rel}: JIT error: {e}"));
                        continue;
                    }
                };
                if !alpha_eq_term(&t_jit, &exp_prog.term) {
                    failures.push(format!("{rel}: JIT value mismatch\n  got: {t_jit:?}\n  exp: {:?}", exp_prog.term));
                    continue;
                }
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
                let t_lazy = match lazy.execute_term(budget) {
                    Ok(t) => t,
                    Err(e) => {
                        failures.push(format!("{rel}: Lazy JIT error: {e}"));
                        continue;
                    }
                };
                if !alpha_eq_term(&t_lazy, &exp_prog.term) {
                    failures.push(format!("{rel}: Lazy JIT value mismatch\n  got: {t_lazy:?}\n  exp: {:?}", exp_prog.term));
                    continue;
                }
                // Check exact ExBudget parity across Baseline JIT, Eager JIT, and Lazy JIT
                let b_base = baseline.execute(ExBudget::default_budget());
                let b_jit = jit.execute(ExBudget::default_budget());
                let b_lazy = lazy.execute(ExBudget::default_budget());
                if b_base.budget_spent != b_jit.budget_spent || b_jit.budget_spent != b_lazy.budget_spent {
                    failures.push(format!(
                        "{rel}: budget delta BASE={:?} JIT={:?} LAZY={:?}",
                        b_base.budget_spent, b_jit.budget_spent, b_lazy.budget_spent
                    ));
                }
            }
        }
    }

    if !failures.is_empty() {
        panic!(
            "Conformance failures ({} / {}):\n{}",
            failures.len(),
            files.len(),
            failures.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}
