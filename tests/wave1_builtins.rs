//! Wave 1: scalar memory builtins (FLAT 111..116) and IEEE-754 FP builtins
//! (FLAT 117..126) — FLAT/parser round-trips plus interpreter, Tier-1
//! Baseline JIT and Tier-2 Cranelift JIT agreement.

use num_bigint::BigInt;

use uplcrane::runtime::{RuntimeCtx, encode_fixnum};
use uplcrane::{
    Builtin, Constant, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue, Program,
    Term, Version, decode_program, encode_program, lower_program, parse_program,
};

const NEW_BUILTINS: [(Builtin, u8, &str, u8); 16] = [
    (Builtin::FfiStore8, 111, "ffiStore8", 3),
    (Builtin::FfiLoadU8, 112, "ffiLoadU8", 2),
    (Builtin::FfiLoad16, 113, "ffiLoad16", 2),
    (Builtin::FfiStore16, 114, "ffiStore16", 3),
    (Builtin::FfiLoad64, 115, "ffiLoad64", 2),
    (Builtin::FfiStore64, 116, "ffiStore64", 3),
    (Builtin::F32Add, 117, "f32Add", 2),
    (Builtin::F32Sub, 118, "f32Sub", 2),
    (Builtin::F32Mul, 119, "f32Mul", 2),
    (Builtin::F32Div, 120, "f32Div", 2),
    (Builtin::F32Lt, 121, "f32Lt", 2),
    (Builtin::F64Add, 122, "f64Add", 2),
    (Builtin::F64Sub, 123, "f64Sub", 2),
    (Builtin::F64Mul, 124, "f64Mul", 2),
    (Builtin::F64Div, 125, "f64Div", 2),
    (Builtin::F64Lt, 126, "f64Lt", 2),
];

#[test]
fn tags_names_arity_and_flat_round_trip() {
    for (b, tag, name, arity) in NEW_BUILTINS {
        assert_eq!(b.flat_tag(), tag, "{name} tag");
        assert_eq!(b.name(), name);
        assert_eq!(Builtin::from_name(name), Some(b), "{name} from_name");
        assert_eq!(Builtin::from_flat_tag(tag), Some(b), "{name} from_flat_tag");
        assert_eq!(b.arity(), arity, "{name} arity");
        let prog = Program {
            version: Version(1, 1, 0),
            term: Term::Builtin(b),
        };
        let bytes = encode_program(&prog);
        let decoded = decode_program(&bytes).expect("flat decode");
        assert_eq!(decoded, prog, "{name} flat round-trip");
        // Upstream neighbours stay intact.
        assert_eq!(Builtin::from_flat_tag(110), Some(Builtin::FfiLoadI8));
        assert_eq!(Builtin::from_flat_tag(127), None);
    }
}

#[test]
fn parser_round_trip_all_new_builtins() {
    for (b, _tag, name, _arity) in NEW_BUILTINS {
        let src = format!("(program 1.1.0 (builtin {name}))");
        let prog = parse_program(&src).expect("parse");
        assert_eq!(prog.term, Term::Builtin(b), "{name} text round-trip");
    }
}

fn int_output(v: i128) -> OutputValue {
    OutputValue::Constant(Constant::Integer(BigInt::from(v)))
}

fn bool_output(v: bool) -> OutputValue {
    OutputValue::Constant(Constant::Bool(v))
}

/// Run text program on Tier-1 Baseline and Tier-2 (eager Cranelift) engines;
/// assert both agree with each other and with `expected`.
fn assert_engines_agree(src: &str, expected: OutputValue) {
    let prog = parse_program(src).unwrap_or_else(|e| panic!("parse {src}: {e}"));
    let budget = ExBudget::unlimited();
    let cfg = JitConfig {
        track_budget: false,
        capture_clif: false,
        opt_level: OptLevel::Speed,
    };
    let jit = JitEngine::new().expect("jit engine");

    let baseline = jit
        .compile_baseline(FlatAst::from_program(&prog), cfg)
        .expect("baseline compile")
        .execute(budget)
        .value
        .unwrap_or_else(|e| panic!("baseline eval {src}: {e}"));

    let ir = lower_program(&prog).expect("lower");
    let tier2 = jit
        .compile(&ir, cfg)
        .expect("tier2 compile")
        .execute(budget)
        .value
        .unwrap_or_else(|e| panic!("tier2 eval {src}: {e}"));

    assert_eq!(baseline, expected, "baseline result for {src}");
    assert_eq!(tier2, expected, "tier2 result for {src}");
}

/// Interpreter (runtime builtin dispatch) agreement for a 2-arg FP builtin.
fn assert_interpreter_fp2(b: Builtin, a: i128, c: i128, expected: OutputValue) {
    let mut ctx = RuntimeCtx::new(ExBudget::unlimited(), false, &[]);
    let va = ctx.alloc_bigint(BigInt::from(a));
    let vc = ctx.alloc_bigint(BigInt::from(c));
    let out = ctx.eval_builtin_slice(b, &[va, vc]);
    let got = ctx
        .val_to_output(out)
        .unwrap_or_else(|e| panic!("interpreter {b}: {e}"));
    assert_eq!(got, expected, "interpreter {b}({a}, {c})");
}

fn f32_bits(v: f32) -> i128 {
    v.to_bits() as i128
}
fn f64_bits_i64(v: f64) -> i128 {
    v.to_bits() as i64 as i128
}

#[test]
fn f32_arith_and_lt_all_engines() {
    let cases: [(f32, f32); 4] = [(1.0, 1.0), (1.5, 0.5), (-2.0, 3.0), (0.0, -0.0)];
    for (x, y) in cases {
        let (a, b) = (f32_bits(x), f32_bits(y));
        let arith: [(Builtin, &str, f32); 4] = [
            (Builtin::F32Add, "f32Add", x + y),
            (Builtin::F32Sub, "f32Sub", x - y),
            (Builtin::F32Mul, "f32Mul", x * y),
            (Builtin::F32Div, "f32Div", x / y),
        ];
        for (builtin, name, want) in arith {
            let src = format!("(program 1.1.0 [(builtin {name}) (con integer {a}) (con integer {b})])");
            assert_engines_agree(&src, int_output(f32_bits(want)));
            assert_interpreter_fp2(builtin, a, b, int_output(f32_bits(want)));
        }
        let src = format!("(program 1.1.0 [(builtin f32Lt) (con integer {a}) (con integer {b})])");
        assert_engines_agree(&src, bool_output(x < y));
        assert_interpreter_fp2(Builtin::F32Lt, a, b, bool_output(x < y));
    }
    // Rounding: 0.1f32 + 0.2f32 must match host IEEE-754 exactly.
    let (a, b) = (f32_bits(0.1), f32_bits(0.2));
    let src = format!("(program 1.1.0 [(builtin f32Add) (con integer {a}) (con integer {b})])");
    assert_engines_agree(&src, int_output(f32_bits(0.1f32 + 0.2f32)));
    // Division by zero -> +inf bits; NaN Lt is false in both orders.
    let inf = f32_bits(f32::INFINITY);
    let src = format!("(program 1.1.0 [(builtin f32Div) (con integer {}) (con integer {})])", f32_bits(1.0), f32_bits(0.0));
    assert_engines_agree(&src, int_output(inf));
    let nan = f32_bits(f32::NAN);
    for (a, b) in [(nan, f32_bits(1.0)), (f32_bits(1.0), nan), (nan, nan)] {
        let src = format!("(program 1.1.0 [(builtin f32Lt) (con integer {a}) (con integer {b})])");
        assert_engines_agree(&src, bool_output(false));
        assert_interpreter_fp2(Builtin::F32Lt, a, b, bool_output(false));
    }
    // Negative zero compares equal (not less) to positive zero.
    let src = format!("(program 1.1.0 [(builtin f32Lt) (con integer {}) (con integer {})])", f32_bits(-0.0), f32_bits(0.0));
    assert_engines_agree(&src, bool_output(false));
}

#[test]
fn f64_arith_and_lt_all_engines() {
    let cases: [(f64, f64); 4] = [(1.0, 1.0), (1.5, 0.25), (-2.5, 4.0), (0.0, -0.0)];
    for (x, y) in cases {
        let (a, b) = (f64_bits_i64(x), f64_bits_i64(y));
        let arith: [(Builtin, &str, f64); 4] = [
            (Builtin::F64Add, "f64Add", x + y),
            (Builtin::F64Sub, "f64Sub", x - y),
            (Builtin::F64Mul, "f64Mul", x * y),
            (Builtin::F64Div, "f64Div", x / y),
        ];
        for (builtin, name, want) in arith {
            let src = format!("(program 1.1.0 [(builtin {name}) (con integer {a}) (con integer {b})])");
            assert_engines_agree(&src, int_output(f64_bits_i64(want)));
            assert_interpreter_fp2(builtin, a, b, int_output(f64_bits_i64(want)));
        }
        let src = format!("(program 1.1.0 [(builtin f64Lt) (con integer {a}) (con integer {b})])");
        assert_engines_agree(&src, bool_output(x < y));
        assert_interpreter_fp2(Builtin::F64Lt, a, b, bool_output(x < y));
    }
    // Signed i64 high-bit negative f64 patterns (bits >= 2^63 as u64).
    let (a, b) = (f64_bits_i64(-1.0), f64_bits_i64(1.0));
    assert!(a < 0, "negative f64 bits must be negative i64: {a}");
    let src = format!("(program 1.1.0 [(builtin f64Add) (con integer {a}) (con integer {b})])");
    assert_engines_agree(&src, int_output(f64_bits_i64(0.0)));
    let src = format!("(program 1.1.0 [(builtin f64Lt) (con integer {a}) (con integer {b})])");
    assert_engines_agree(&src, bool_output(true));
    // Rounding + infinities + NaN Lt.
    let (a, b) = (f64_bits_i64(0.1), f64_bits_i64(0.2));
    let src = format!("(program 1.1.0 [(builtin f64Add) (con integer {a}) (con integer {b})])");
    assert_engines_agree(&src, int_output(f64_bits_i64(0.1f64 + 0.2f64)));
    let src = format!("(program 1.1.0 [(builtin f64Div) (con integer {}) (con integer {})])", f64_bits_i64(1.0), f64_bits_i64(0.0));
    assert_engines_agree(&src, int_output(f64_bits_i64(f64::INFINITY)));
    let nan = f64_bits_i64(f64::NAN);
    for (a, b) in [(nan, f64_bits_i64(1.0)), (f64_bits_i64(1.0), nan)] {
        let src = format!("(program 1.1.0 [(builtin f64Lt) (con integer {a}) (con integer {b})])");
        assert_engines_agree(&src, bool_output(false));
        assert_interpreter_fp2(Builtin::F64Lt, a, b, bool_output(false));
    }
}

/// `(program 1.1.0 [(lam p [(lam _ LOAD) [STORE]]) [(builtin ffiAlloc) (con integer 64)]])`
fn mem_program(store: &str, load: &str) -> String {
    format!(
        "(program 1.1.0 [(lam p [(lam _ {load}) {store}]) [(builtin ffiAlloc) (con integer 64)]])"
    )
}

#[test]
fn scalar_memory_store_load_all_engines() {
    // ffiStore8 stores low 8 bits; ffiLoadU8 zero-extends (0xff -> 255).
    let src = mem_program(
        "[(builtin ffiStore8) p (con integer 3) (con integer 255)]",
        "[(builtin ffiLoadU8) p (con integer 3)]",
    );
    assert_engines_agree(&src, int_output(255));
    // Truncation: 511 stores low byte 0xff; -1 stores 0xff too.
    let src = mem_program(
        "[(builtin ffiStore8) p (con integer 5) (con integer 511)]",
        "[(builtin ffiLoadU8) p (con integer 5)]",
    );
    assert_engines_agree(&src, int_output(255));
    let src = mem_program(
        "[(builtin ffiStore8) p (con integer 0) (con integer -1)]",
        "[(builtin ffiLoadU8) p (con integer 0)]",
    );
    assert_engines_agree(&src, int_output(255));

    // ffiStore16/ffiLoad16: signed i16 at ptr + idx*2, negative values sign-extend.
    let src = mem_program(
        "[(builtin ffiStore16) p (con integer 2) (con integer -12345)]",
        "[(builtin ffiLoad16) p (con integer 2)]",
    );
    assert_engines_agree(&src, int_output(-12345));
    let src = mem_program(
        "[(builtin ffiStore16) p (con integer 7) (con integer 32767)]",
        "[(builtin ffiLoad16) p (con integer 7)]",
    );
    assert_engines_agree(&src, int_output(32767));
    // Low-16 truncation: 65535 -> -1 as i16.
    let src = mem_program(
        "[(builtin ffiStore16) p (con integer 1) (con integer 65535)]",
        "[(builtin ffiLoad16) p (con integer 1)]",
    );
    assert_engines_agree(&src, int_output(-1));

    // ffiStore64/ffiLoad64: signed i64 at ptr + idx*8.
    let src = mem_program(
        "[(builtin ffiStore64) p (con integer 4) (con integer -9876543210)]",
        "[(builtin ffiLoad64) p (con integer 4)]",
    );
    assert_engines_agree(&src, int_output(-9876543210));
    // Full-range i64 beyond the 63-bit fixnum fast path.
    let big: i128 = 5_000_000_000_000_000_000;
    let store_big = format!("[(builtin ffiStore64) p (con integer 1) (con integer {big})]");
    let src = mem_program(&store_big, "[(builtin ffiLoad64) p (con integer 1)]");
    assert_engines_agree(&src, int_output(big));
    let src = mem_program(
        "[(builtin ffiStore64) p (con integer 0) (con integer -9223372036854775808)]",
        "[(builtin ffiLoad64) p (con integer 0)]",
    );
    assert_engines_agree(&src, int_output(i64::MIN as i128));
}

#[test]
fn scalar_memory_interpreter_direct() {
    let mut ctx = RuntimeCtx::new(ExBudget::unlimited(), false, &[]);
    let ptr_i64 = uplcrane::ffi::ffi_alloc(64).expect("alloc");
    let ptr = ctx.alloc_bigint(BigInt::from(ptr_i64));
    let eval = |ctx: &mut RuntimeCtx, b: Builtin, args: &[i128]| {
        let vals: Vec<_> = args
            .iter()
            .map(|&v| {
                if v == i128::MIN {
                    ptr
                } else {
                    // args[0] is the pointer sentinel handled by caller via ptr Val.
                    ctx.alloc_bigint(BigInt::from(v))
                }
            })
            .collect();
        let out = ctx.eval_builtin_slice(b, &vals);
        ctx.val_to_output(out).expect("interpreter result")
    };
    // Store/load u8 0xff at idx 3.
    let _ = eval(&mut ctx, Builtin::FfiStore8, &[ptr_i64 as i128, 3, 255]);
    assert_eq!(
        eval(&mut ctx, Builtin::FfiLoadU8, &[ptr_i64 as i128, 3]),
        int_output(255)
    );
    // Signed i16 negative at idx 2 (byte offset 4).
    let _ = eval(&mut ctx, Builtin::FfiStore16, &[ptr_i64 as i128, 2, -2]);
    assert_eq!(
        eval(&mut ctx, Builtin::FfiLoad16, &[ptr_i64 as i128, 2]),
        int_output(-2)
    );
    // Signed i64 negative at idx 1 (byte offset 8), plain fixnum value.
    let _ = eval(&mut ctx, Builtin::FfiStore64, &[ptr_i64 as i128, 1, -42]);
    assert_eq!(
        eval(&mut ctx, Builtin::FfiLoad64, &[ptr_i64 as i128, 1]),
        int_output(-42)
    );
    // encode_fixnum sanity for the fast-path encoding used by JITs.
    assert_eq!(encode_fixnum(255), 510);
    uplcrane::ffi::ffi_free(ptr_i64).expect("free");
}
