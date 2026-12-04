use uplcane::{
    Constant, EvalError, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue,
    compile_jit, decode_flat_ast, decode_program, encode_program, lower_program, parse_program,
};

fn assert_parity(src: &str) -> OutputValue {
    assert_parity_with_budget(src, ExBudget::default_budget())
}

fn assert_parity_with_budget(src: &str, budget: ExBudget) -> OutputValue {
    let prog = parse_program(src).expect("parse UPLC");
    let fast_ast = FlatAst::from_program(&prog);
    let ir = lower_program(&prog).expect("lower CCIR");
    let engine = JitEngine::new().unwrap();

    let baseline_b = engine
        .compile_baseline(
            fast_ast.clone(),
            JitConfig {
                track_budget: true,
                capture_clif: false,
                opt_level: OptLevel::None,
            },
        )
        .expect("compile baseline JIT (budgeted)");
    let base_b_res = baseline_b.execute(budget);

    let baseline_f = engine
        .compile_baseline(
            fast_ast,
            JitConfig {
                track_budget: false,
                capture_clif: false,
                opt_level: OptLevel::None,
            },
        )
        .expect("compile baseline JIT (fast)");
    let base_f_res = baseline_f.execute(ExBudget::unlimited());

    let jit_speed = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        },
    )
    .expect("compile budgeted JIT (speed)");
    let jit_b_res = jit_speed.execute(budget);

    let jit_none = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::None,
        },
    )
    .expect("compile budgeted JIT (none)");
    let jit_n_res = jit_none.execute(budget);

    let jit_fast = compile_jit(
        &ir,
        JitConfig {
            track_budget: false,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        },
    )
    .expect("compile fast JIT");
    let jit_f_res = jit_fast.execute(ExBudget::unlimited());

    let lazy_speed = engine
        .compile_lazy(
            ir,
            JitConfig {
                track_budget: true,
                capture_clif: false,
                opt_level: OptLevel::Speed,
            },
        )
        .expect("compile lazy JIT");
    let lazy_res = lazy_speed.execute(budget);

    assert_eq!(jit_b_res.value, base_b_res.value, "Cranelift vs Baseline(budget) mismatch for:\n{src}");
    assert_eq!(jit_b_res.value, base_f_res.value, "Cranelift vs Baseline(fast) mismatch for:\n{src}");
    assert_eq!(jit_b_res.value, jit_n_res.value, "JIT(speed) vs JIT(none) mismatch for:\n{src}");
    assert_eq!(jit_b_res.value, lazy_res.value, "JIT vs Lazy JIT mismatch for:\n{src}");
    assert_eq!(jit_b_res.value, jit_f_res.value, "JIT-Budget vs JIT-Fast mismatch for:\n{src}");
    assert_eq!(jit_b_res.logs, base_b_res.logs, "Logs mismatch (baseline budget) for:\n{src}");
    assert_eq!(jit_b_res.logs, base_f_res.logs, "Logs mismatch (baseline fast) for:\n{src}");
    assert_eq!(jit_b_res.logs, jit_n_res.logs, "Logs mismatch (opt=none) for:\n{src}");
    assert_eq!(jit_b_res.logs, lazy_res.logs, "Logs mismatch (lazy JIT) for:\n{src}");
    assert_eq!(jit_b_res.logs, jit_f_res.logs, "Logs mismatch (fast) for:\n{src}");
    assert_eq!(
        jit_b_res.budget_spent, base_b_res.budget_spent,
        "Budget mismatch (Cranelift vs Baseline JIT) for:\n{src}"
    );
    assert_eq!(
        jit_b_res.budget_spent, lazy_res.budget_spent,
        "Budget mismatch (JIT vs Lazy JIT) for:\n{src}"
    );
    assert_eq!(
        jit_b_res.budget_spent, jit_n_res.budget_spent,
        "Budget mismatch (JIT speed vs opt=none) for:\n{src}"
    );

    jit_b_res.value.expect("expected Ok evaluation")
}

fn assert_parity_err(src: &str) {
    let prog = parse_program(src).expect("parse UPLC");
    let budget = ExBudget::default_budget();
    let fast_ast = FlatAst::from_program(&prog);
    let ir = lower_program(&prog).expect("lower CCIR");
    let engine = JitEngine::new().unwrap();

    let base_b = engine
        .compile_baseline(
            fast_ast,
            JitConfig {
                track_budget: true,
                capture_clif: false,
                opt_level: OptLevel::None,
            },
        )
        .unwrap()
        .execute(budget);

    let jit_b = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        },
    )
    .unwrap()
    .execute(budget);

    let jit_n = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::None,
        },
    )
    .unwrap()
    .execute(budget);

    let jit_f = compile_jit(
        &ir,
        JitConfig {
            track_budget: false,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        },
    )
    .unwrap()
    .execute(ExBudget::unlimited());

    let lazy_b = engine
        .compile_lazy(
            ir,
            JitConfig {
                track_budget: true,
                capture_clif: false,
                opt_level: OptLevel::Speed,
            },
        )
        .unwrap()
        .execute(budget);

    assert!(jit_b.value.is_err(), "expected Err for:\n{src}");
    assert_eq!(jit_b.value, base_b.value);
    assert_eq!(jit_b.value, jit_n.value);
    assert_eq!(jit_b.value, lazy_b.value);
    assert_eq!(jit_b.value, jit_f.value);
    assert_eq!(jit_b.logs, base_b.logs);
    assert_eq!(jit_b.logs, jit_n.logs);
    assert_eq!(jit_b.logs, lazy_b.logs);
    assert_eq!(jit_b.logs, jit_f.logs);
    assert_eq!(jit_b.budget_spent, base_b.budget_spent);
    assert_eq!(jit_b.budget_spent, jit_n.budget_spent);
    assert_eq!(jit_b.budget_spent, lazy_b.budget_spent);
}

#[test]
fn test_lambda_shadowing_and_delays() {
    assert_parity("(program 1.0.0 [(lam x [(lam x x) (con integer 99)]) (con integer 1)])");
    assert_parity("(program 1.0.0 (force (delay (con integer 42))))");
    assert_parity(
        "(program 1.0.0
            [(lam f [f (con integer 10)])
             [(lam a (lam b [(builtin addInteger) a b])) (con integer 5)]])",
    );
    // Non-tail and tail closure returns
    assert_parity("(program 1.0.0 (lam x x))");
    assert_parity("(program 1.0.0 (delay (con unit ())))");
}

#[test]
fn test_fixnum_overflow_and_recanonicalization() {
    // 2^62 - 1 = 4611686018427387903
    // -2^62 = -4611686018427387904
    assert_parity(
        "(program 1.0.0 [(builtin addInteger) (con integer 4611686018427387903) (con integer 1)])",
    );
    assert_parity(
        "(program 1.0.0 [(builtin subtractInteger) (con integer -4611686018427387904) (con integer 1)])",
    );
    assert_parity(
        "(program 1.0.0 [(builtin multiplyInteger) (con integer -4611686018427387904) (con integer -1)])",
    );
    assert_parity(
        "(program 1.0.0 [(builtin multiplyInteger) (con integer 4611686018427387903) (con integer 2)])",
    );
    // Overflow into BigInt and subtract back into Fixnum range!
    assert_parity(
        "(program 1.0.0
            [(builtin subtractInteger)
             [(builtin addInteger) (con integer 4611686018427387903) (con integer 100)]
             (con integer 150)])",
    );
    assert_parity(
        "(program 1.0.0
            [(builtin equalsInteger)
             [(builtin subtractInteger)
              [(builtin addInteger) (con integer 4611686018427387903) (con integer 100)]
              (con integer 100)]
             (con integer 4611686018427387903)])",
    );
    assert_parity(
        "(program 1.0.0
            [(builtin lessThanInteger)
             (con integer -4611686018427387905)
             (con integer 4611686018427387904)])",
    );
}

#[test]
fn test_arithmetic_div_mod_quot_rem_and_errors() {
    for (a, b) in [
        (7i64, 3i64),
        (-7, 3),
        (7, -3),
        (-7, -3),
        (0, 5),
        (-4611686018427387904, -1),
    ] {
        for op in ["divideInteger", "modInteger", "quotientInteger", "remainderInteger"] {
            let src = format!(
                "(program 1.0.0 [(builtin {op}) (con integer {a}) (con integer {b})])"
            );
            assert_parity(&src);
        }
    }
    // Division by zero errors
    for op in ["divideInteger", "modInteger", "quotientInteger", "remainderInteger"] {
        let src = format!("(program 1.0.0 [(builtin {op}) (con integer 10) (con integer 0)])");
        assert_parity_err(&src);
    }
}

#[test]
fn test_bytestring_string_and_crypto() {
    assert_parity("(program 1.0.0 [(builtin appendByteString) (con bytestring #dead) (con bytestring #beef)])");
    assert_parity("(program 1.0.0 [(builtin consByteString) (con integer 1) (con bytestring #beef)])");
    assert_parity_err("(program 1.0.0 [(builtin consByteString) (con integer 257) (con bytestring #beef)])");
    assert_parity("(program 1.0.0 [(builtin sliceByteString) (con integer -1) (con integer 3) (con bytestring #01020304)])");
    assert_parity("(program 1.0.0 [(builtin lengthOfByteString) (con bytestring #01020304)])");
    assert_parity("(program 1.0.0 [(builtin indexByteString) (con bytestring #01020304) (con integer 2)])");
    assert_parity_err("(program 1.0.0 [(builtin indexByteString) (con bytestring #0102) (con integer 2)])");
    assert_parity("(program 1.0.0 [(builtin equalsByteString) (con bytestring #aa) (con bytestring #aa)])");
    assert_parity("(program 1.0.0 [(builtin lessThanByteString) (con bytestring #aa) (con bytestring #ab)])");
    assert_parity("(program 1.0.0 [(builtin lessThanEqualsByteString) (con bytestring #aa) (con bytestring #aa)])");

    assert_parity("(program 1.0.0 [(builtin sha2_256) (con bytestring #616263)])");
    assert_parity("(program 1.0.0 [(builtin sha3_256) (con bytestring #616263)])");
    assert_parity("(program 1.0.0 [(builtin blake2b_256) (con bytestring #616263)])");

    assert_parity("(program 1.0.0 [(builtin appendString) (con string \"hello \") (con string \"world\")])");
    assert_parity("(program 1.0.0 [(builtin equalsString) (con string \"abc\") (con string \"abc\")])");
    assert_parity("(program 1.0.0 [(builtin decodeUtf8) [(builtin encodeUtf8) (con string \"uplcane!\")]])");
    assert_parity_err("(program 1.0.0 [(builtin decodeUtf8) (con bytestring #fffe)])");
}

#[test]
fn test_pairs_lists_and_data() {
    assert_parity("(program 1.0.0 [(force (force (builtin fstPair))) (con (pair integer bool) (7, True))])");
    assert_parity("(program 1.0.0 [(force (force (builtin sndPair))) (con (pair integer bool) (7, True))])");

    assert_parity(
        "(program 1.0.0
            [(force (builtin headList))
             [(force (builtin mkCons)) (con integer 1) (con (list integer) [2, 3])]])",
    );
    assert_parity(
        "(program 1.0.0
            [(force (builtin tailList)) (con (list integer) [1, 2, 3])])",
    );
    assert_parity("(program 1.0.0 [(force (builtin nullList)) (con (list integer) [])])");
    assert_parity_err("(program 1.0.0 [(force (builtin headList)) (con (list integer) [])])");
    assert_parity_err("(program 1.0.0 [(force (builtin tailList)) (con (list integer) [])])");
    // mkCons type mismatch
    assert_parity_err(
        "(program 1.0.0 [(force (builtin mkCons)) (con bool True) (con (list integer) [1])])",
    );

    // Lazy chooseList vs eager chooseList
    assert_parity(
        "(program 1.0.0
            (force [(force (force (builtin chooseList)))
                    (con (list integer) [])
                    (delay (con integer 10))
                    (delay (error))]))",
    );
    assert_parity_err(
        "(program 1.0.0
            [(force (force (builtin chooseList)))
             (con (list integer) [])
             (con integer 10)
             (error)])",
    );

    // Lazy ifThenElse vs eager ifThenElse
    assert_parity(
        "(program 1.0.0
            (force [(force (builtin ifThenElse))
                    (con bool True)
                    (delay (con integer 77))
                    (delay (error))]))",
    );
    assert_parity_err(
        "(program 1.0.0
            [(force (builtin ifThenElse))
             (con bool True)
             (con integer 77)
             (error)])",
    );

    // PlutusData roundtrips
    assert_parity(
        "(program 1.0.0
            [(builtin equalsData)
             [(builtin constrData) (con integer 2)
              [(force (builtin mkCons)) [(builtin iData) (con integer 42)]
               [(force (builtin mkCons)) [(builtin bData) (con bytestring #cafe)]
                [(builtin mkNilData) (con unit ())]]]]
             (con data (Constr 2 [(I 42), (B #cafe)]))])",
    );
    assert_parity(
        "(program 1.0.0
            [(builtin unIData)
             [(force (builtin headList))
              [(force (force (builtin sndPair)))
               [(builtin unConstrData) (con data (Constr 1 [(I 99)]))]]]])",
    );
    assert_parity(
        "(program 1.0.0
            [(force (builtin chooseData))
             (con data (Map [((I 1), (B #aa))]))
             (con integer 10)
             (con integer 20)
             (con integer 30)
             (con integer 40)
             (con integer 50)])",
    );
}

#[test]
fn test_partial_and_higher_order_builtins() {
    assert_parity(
        "(program 1.0.0
            [(lam add10 [(lam x [add10 x]) (con integer 32)])
             [(builtin addInteger) (con integer 10)]])",
    );
    assert_parity(
        "(program 1.0.0
            [(lam f [[f (con integer 3)] (con integer 4)])
             (builtin multiplyInteger)])",
    );
    // Polymorphic builtin partially forced and shared
    assert_parity(
        "(program 1.0.0
            [(lam myIf [[myIf (con bool False) (con integer 1)] (con integer 2)])
             (force (builtin ifThenElse))])",
    );
    // Wrong force/apply ordering errors
    assert_parity_err("(program 1.0.0 (force (builtin addInteger)))");
    assert_parity_err("(program 1.0.0 [(builtin ifThenElse) (con bool True)])");
    assert_parity_err("(program 1.0.0 (force (force (builtin ifThenElse))))");
}

#[test]
fn test_constr_and_case_sop() {
    // 0-field and multi-field constr + case
    assert_parity("(program 1.1.0 (case (constr 0) (con integer 100) (con integer 200)))");
    assert_parity(
        "(program 1.1.0
            (case (constr 1 (con integer 10) (con integer 20) (con integer 30))
                  (error)
                  (lam a (lam b (lam c [(builtin addInteger) a [(builtin multiplyInteger) b c]])))
                  (error)))",
    );
    // Arity mismatch: branch has 1 lam, constr has 2 fields -> returns a closure that gets applied to 2nd field!
    assert_parity(
        "(program 1.1.0
            (case (constr 0 (con integer 10) (con integer 20))
                  (lam a (lam b [(builtin subtractInteger) a b]))))",
    );
    assert_parity(
        "(program 1.1.0
            (case (constr 0 (con integer 10) (con integer 20))
                  [(lam f f) (lam a (lam b [(builtin subtractInteger) a b]))]))",
    );
    // CIP-138 case-on-constants: integer, bool, unit, pair, list
    assert_parity("(program 1.1.0 (case (con integer 0) (con integer 1) (con integer 2)))");
    assert_parity("(program 1.1.0 (case (con integer 1) (error) (con integer 99)))");
    assert_parity("(program 1.1.0 (case (con bool False) (con integer 10) (error)))");
    assert_parity("(program 1.1.0 (case (con bool True) (error) (con integer 20)))");
    assert_parity("(program 1.1.0 (case (con unit ()) (con integer 77)))");
    assert_parity(
        "(program 1.1.0
            (case (con (pair integer integer) (10, 32))
                  (lam a (lam b [(builtin addInteger) a b]))))",
    );
    assert_parity(
        "(program 1.1.0
            (case (con (list integer) [5, 6, 7])
                  (lam h (lam t [(builtin addInteger) h [(force (builtin headList)) t]]))
                  (error)))",
    );
    assert_parity(
        "(program 1.1.0
            (case (con (list integer) [])
                  (error)
                  (con integer 123)))",
    );

    // Out-of-bounds tag and invalid case scrutinee errors
    assert_parity_err("(program 1.1.0 (case (constr 2) (con integer 1) (con integer 2)))");
    assert_parity_err("(program 1.1.0 (case (con integer -1) (con integer 1)))");
    assert_parity_err("(program 1.1.0 (case (con bool True) (con integer 1) (con integer 2) (con integer 3)))");
    assert_parity_err("(program 1.1.0 (case (con bytestring #aa) (con integer 1)))");
}

#[test]
fn test_verify_ed25519_signature() {
    // RFC 8032 Test Vector 1 (empty message)
    let valid = assert_parity(
        "(program 1.0.0
            [(builtin verifyEd25519Signature)
             (con bytestring #d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a)
             (con bytestring #)
             (con bytestring #e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b)])",
    );
    assert_eq!(valid, OutputValue::Constant(Constant::Bool(true)));

    let invalid = assert_parity(
        "(program 1.0.0
            [(builtin verifyEd25519Signature)
             (con bytestring #d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a)
             (con bytestring #00)
             (con bytestring #e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b)])",
    );
    assert_eq!(invalid, OutputValue::Constant(Constant::Bool(false)));

    assert_parity_err(
        "(program 1.0.0
            [(builtin verifyEd25519Signature)
             (con bytestring #d75a)
             (con bytestring #)
             (con bytestring #00)])",
    );
}

#[test]
fn test_deep_tail_recursion_no_stack_overflow() {
    let tail_sum = "(program 1.0.0
        [(lam z
            [[z (lam self (lam n (lam acc
                (force [(force (builtin ifThenElse))
                    [(builtin equalsInteger) n (con integer 0)]
                    (delay acc)
                    (delay [[self [(builtin subtractInteger) n (con integer 1)]]
                                  [(builtin addInteger) acc n]])]))))]
             (con integer 200000)
             (con integer 0)])
         (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])";
    let res = assert_parity_with_budget(tail_sum, ExBudget::new(10_000_000_000_000, 10_000_000_000));
    assert_eq!(res, OutputValue::Constant(Constant::Integer(20_000_100_000i64.into())));
}

#[test]
fn test_budget_exhaustion() {
    let fib = "(program 1.0.0
        [(lam z
            [[z (lam self (lam n
                (force [(force (builtin ifThenElse))
                    [(builtin lessThanEqualsInteger) n (con integer 1)]
                    (delay n)
                    (delay [(builtin addInteger)
                            [self [(builtin subtractInteger) n (con integer 1)]]
                            [self [(builtin subtractInteger) n (con integer 2)]]])])))]
             (con integer 15)])
         (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])";
    let prog = parse_program(fib).unwrap();
    let tiny = ExBudget::new(500_000, 100_000);
    let ir = lower_program(&prog).unwrap();
    let jit_speed = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        },
    )
    .unwrap()
    .execute(tiny);
    let jit_none = compile_jit(
        &ir,
        JitConfig {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::None,
        },
    )
    .unwrap()
    .execute(tiny);
    let lazy_speed = JitEngine::new()
        .unwrap()
        .compile_lazy(
            ir,
            JitConfig {
                track_budget: true,
                capture_clif: false,
                opt_level: OptLevel::Speed,
            },
        )
        .unwrap()
        .execute(tiny);

    assert_eq!(jit_speed.value, Err(EvalError::OutOfBudget));
    assert_eq!(jit_none.value, Err(EvalError::OutOfBudget));
    assert_eq!(lazy_speed.value, Err(EvalError::OutOfBudget));
}

#[test]
fn test_validator_utxo_and_ctx_reset() {
    let src = "(program 1.0.0
      [(lam z
        [(lam ctx
          [(lam fields
            [(lam outputs
              [(lam loop
                [[[loop outputs] (con integer 0)] (con bytestring #00)])
               [z (lam self (lam xs (lam sum (lam h
                 (force [(force (force (builtin chooseList)))
                   xs
                   (delay [(builtin addInteger) sum [(builtin lengthOfByteString) h]])
                   (delay
                     [(lam out_fields
                       [[[self [(force (builtin tailList)) xs]]
                         [(builtin addInteger) sum [(builtin unIData) [(force (builtin headList)) [(force (builtin tailList)) out_fields]]]]]
                        [(builtin blake2b_256) [(builtin appendByteString) h [(builtin unBData) [(force (builtin headList)) out_fields]]]]])
                      [(force (force (builtin sndPair))) [(builtin unConstrData) [(force (builtin headList)) xs]]]])])))))]])
             [(builtin unListData) [(force (builtin headList)) fields]]])
           [(force (force (builtin sndPair))) [(builtin unConstrData) ctx]]])
         (con data (Constr 0 [(List [(Constr 0 [(B #aabb), (I 1500000)]), (Constr 0 [(B #ccdd), (I 2500000)])])]))])
       (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])";

    let res = assert_parity(src);
    assert_eq!(res, OutputValue::Constant(Constant::Integer(4_000_032i64.into())));

    let prog = parse_program(src).unwrap();
    let ir = lower_program(&prog).unwrap();
    let compiled = compile_jit(&ir, JitConfig::default()).unwrap();
    let lazy = JitEngine::new()
        .unwrap()
        .compile_lazy(ir, JitConfig::default())
        .unwrap();
    let budget = ExBudget::default_budget();

    let expected = compiled.execute(budget);
    let mut jit_ctx = compiled.new_ctx(budget);
    let mut lazy_ctx = lazy.new_ctx(budget);

    for _ in 0..5 {
        let r_j = compiled.execute_in_ctx(&mut jit_ctx, budget);
        let r_l = lazy.execute_in_ctx(&mut lazy_ctx, budget);
        assert_eq!(r_j, expected);
        assert_eq!(r_l, expected);
    }
}

#[test]
fn test_trace_logs() {
    let src = "(program 1.0.0
        [(force (builtin trace)) (con string \"step1\")
         [(force (builtin trace)) (con string \"step2\")
          (con integer 7)]])";
    let prog = parse_program(src).unwrap();
    let ir = lower_program(&prog).unwrap();
    let budget = ExBudget::default_budget();
    let jit_res = compile_jit(&ir, JitConfig::default()).unwrap().execute(budget);
    let lazy_res = JitEngine::new()
        .unwrap()
        .compile_lazy(ir, JitConfig::default())
        .unwrap()
        .execute(budget);
    let expected_logs = vec!["step2".to_string(), "step1".to_string()];
    assert_eq!(jit_res.value, Ok(OutputValue::Constant(Constant::Integer(7.into()))));
    assert_eq!(jit_res.logs, expected_logs);
    assert_eq!(lazy_res.value, jit_res.value);
    assert_eq!(lazy_res.logs, expected_logs);
    assert_eq!(lazy_res.budget_spent, jit_res.budget_spent);
}

#[test]
fn test_flat_roundtrip_jit() {
    let samples = [
        "(program 1.0.0 [(builtin addInteger) (con integer -1234567890123456789012345) (con integer 42)])",
        "(program 1.0.0 (con bytestring #deadbeefcafebabe))",
        "(program 1.0.0 (con (list integer) [1, -2, 3, -4]))",
        "(program 1.0.0 (con (pair string bool) (\"hi\", False)))",
        "(program 1.0.0 (con data (Constr 9 [(I -55), (B #00ff), (List [(I 1)]), (Map [((I 2), (B #aa))])])))",
        "(program 1.1.0 (case (constr 1 (con integer 10) (con integer 32)) (error) (lam a (lam b [(builtin addInteger) a b]))))",
    ];
    let budget = ExBudget::default_budget();
    let engine = JitEngine::new().unwrap();
    for src in samples {
        let prog = parse_program(src).unwrap();
        let orig_ir = lower_program(&prog).unwrap();
        let orig_res = compile_jit(&orig_ir, JitConfig::default()).unwrap().execute(budget);

        let bytes = encode_program(&prog);
        let decoded = decode_program(&bytes).unwrap();
        let ir = lower_program(&decoded).unwrap();
        let jit_res = compile_jit(&ir, JitConfig::default()).unwrap().execute(budget);
        let lazy_res = engine
            .compile_lazy(ir, JitConfig::default())
            .unwrap()
            .execute(budget);
        let flat_ast = decode_flat_ast(&bytes).unwrap();
        let base_res = engine
            .compile_baseline(flat_ast, JitConfig::default())
            .unwrap()
            .execute(budget);

        assert_eq!(jit_res.value, orig_res.value, "flat roundtrip value mismatch for {src}");
        assert_eq!(jit_res.budget_spent, orig_res.budget_spent, "flat roundtrip budget mismatch for {src}");
        assert_eq!(lazy_res.value, orig_res.value, "flat roundtrip lazy value mismatch for {src}");
        assert_eq!(lazy_res.budget_spent, orig_res.budget_spent, "flat roundtrip lazy budget mismatch for {src}");
        assert_eq!(base_res.value, orig_res.value, "flat roundtrip baseline value mismatch for {src}");
        assert_eq!(base_res.budget_spent, orig_res.budget_spent, "flat roundtrip baseline budget mismatch for {src}");
    }
}

#[test]
fn test_tiered_promotion() {
    let src = "(program 1.0.0
        [(lam z
            [[z (lam self (lam n
                (force [(force (builtin ifThenElse))
                    [(builtin lessThanEqualsInteger) n (con integer 1)]
                    (delay n)
                    (delay [(builtin addInteger)
                            [self [(builtin subtractInteger) n (con integer 1)]]
                            [self [(builtin subtractInteger) n (con integer 2)]]])])))]
             (con integer 12)])
         (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])";
    let prog = parse_program(src).unwrap();
    let fast_ast = FlatAst::from_program(&prog);
    let engine = JitEngine::new().unwrap();
    let tiered = engine
        .compile_tiered(fast_ast, JitConfig::default(), 2)
        .unwrap();
    let budget = ExBudget::default_budget();
    let mut ctx = tiered.new_ctx(budget);

    assert!(!tiered.is_promoted());
    let r0 = tiered.execute_in_ctx(&mut ctx, budget);
    assert!(!tiered.is_promoted());
    let r1 = tiered.execute_in_ctx(&mut ctx, budget);
    assert!(!tiered.is_promoted());
    let r2 = tiered.execute_in_ctx(&mut ctx, budget);
    assert!(tiered.is_promoted());
    let r3 = tiered.execute_in_ctx(&mut ctx, budget);

    assert_eq!(r0.value, Ok(OutputValue::Constant(Constant::Integer(144.into()))));
    assert_eq!(r0, r1);
    assert_eq!(r0, r2);
    assert_eq!(r0, r3);
}

#[test]
fn test_gameboy_selftest_rom() {
    use uplcane::gameboy::{GameBoyRunResult, build_gameboy_uplc, build_selftest_rom};

    let rom = build_selftest_rom();
    let uplc = build_gameboy_uplc(&rom, 2, 0, false);
    let prog = uplc.to_program();
    // Ensure emitted text parses cleanly too
    let parsed = parse_program(&uplc.to_uplc_text()).expect("parse generated UPLC");
    let engine = JitEngine::new().unwrap();
    let budget = ExBudget::unlimited();

    let base_res = engine
        .compile_baseline(
            FlatAst::from_program(&prog),
            JitConfig {
                track_budget: false,
                capture_clif: false,
                opt_level: OptLevel::None,
            },
        )
        .unwrap()
        .execute(budget);

    let ir = lower_program(&parsed).unwrap();
    let jit_res = engine
        .compile(
            &ir,
            JitConfig {
                track_budget: false,
                capture_clif: false,
                opt_level: OptLevel::Speed,
            },
        )
        .unwrap()
        .execute(budget);

    let gb_base = GameBoyRunResult::decode(&base_res).expect("decode baseline gb");
    let gb_jit = GameBoyRunResult::decode(&jit_res).expect("decode jit gb");
    assert_eq!(
        gb_jit.serial,
        b"PASS",
        "selftest failed with serial {:?}",
        String::from_utf8_lossy(&gb_jit.serial)
    );
    assert_eq!(gb_base, gb_jit);
}

#[test]
fn test_gameboy_demo_renders_and_animates() {
    use uplcane::gameboy::{
        GB_FRAMEBUFFER_BYTES, GameBoyRunResult, build_demo_rom, build_gameboy_uplc, fb_shade,
    };

    let rom = build_demo_rom();
    let engine = JitEngine::new().unwrap();
    let budget = ExBudget::unlimited();

    let run_frames = |frames: u32| -> (GameBoyRunResult, GameBoyRunResult) {
        let prog = build_gameboy_uplc(&rom, frames, 0, true).to_program();
        let base_res = engine
            .compile_baseline(
                FlatAst::from_program(&prog),
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level: OptLevel::None,
                },
            )
            .unwrap()
            .execute(budget);
        let ir = lower_program(&prog).unwrap();
        let jit_res = engine
            .compile(
                &ir,
                JitConfig {
                    track_budget: false,
                    capture_clif: false,
                    opt_level: OptLevel::Speed,
                },
            )
            .unwrap()
            .execute(budget);
        (
            GameBoyRunResult::decode(&base_res).unwrap(),
            GameBoyRunResult::decode(&jit_res).unwrap(),
        )
    };

    let (b2, j2) = run_frames(2);
    assert_eq!(b2, j2);
    assert_eq!(j2.serial, b"UPLC BOY");
    assert_eq!(j2.framebuffer.len(), GB_FRAMEBUFFER_BYTES);

    let mut shades = [false; 4];
    for y in 0..144 {
        for x in 0..160 {
            shades[fb_shade(&j2.framebuffer, x, y) as usize] = true;
        }
    }
    assert!(shades[0] && shades[3], "expected contrasting DMG shades, got {shades:?}");

    let (_b15, j15) = run_frames(15);
    assert_eq!(j15.framebuffer.len(), GB_FRAMEBUFFER_BYTES);
    assert_ne!(j2.framebuffer, j15.framebuffer, "expected sprites/scroll to animate");
}
