//! Wave 2: Tier-2 `FuncKind::Loop` 16-arg + `Case`-packed detection, Apple
//! Silicon variadics (`ffi_prep_cif_var`), full C integer widths + nullable
//! `CStr` (`S`), and CLI exit codes.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use num_bigint::BigInt;

use uplcrane::ffi::{ffi_alloc, ffi_call, ffi_free, ffi_open, ffi_read, ffi_sym};
use uplcrane::ir::FuncKind;
use uplcrane::{
    Builtin, Constant, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue, PlutusData,
    Program, Term, Version, lower_program, parse_program,
};

// ---------------------------------------------------------------------------
// Term builders (explicit de Bruijn indices)
// ---------------------------------------------------------------------------

fn var1() -> Term {
    Term::Var(uplcrane::ast::Name::debruijn(1))
}

fn apply_all(head: Term, args: Vec<Term>) -> Term {
    args.into_iter()
        .fold(head, |f, a| Term::Apply(Box::new(f), Box::new(a)))
}

fn int(n: i64) -> Term {
    Term::Constant(Constant::Integer(BigInt::from(n)))
}

/// `lam s. s s` — the SelfPass combinator recognised by `detect_comb`.
fn selfpass_comb() -> Term {
    Term::Lam {
        param: "s".into(),
        body: Box::new(Term::Apply(Box::new(var1()), Box::new(var1()))),
    }
}

/// `lam s. lam p0. ... lam p{arity-1}. body` where body is:
/// `if p0 == 0 then p1+...+p{arity-1} else s s (p0-1) (p1+1) ...`
/// Closed term (no free variables beyond its own binders).
fn loop_m(arity: usize) -> Term {
    // env names outermost-first: s, p0, ..., p{arity-1}
    let mut env: Vec<String> = vec!["s".into()];
    for j in 0..arity {
        env.push(format!("p{j}"));
    }
    let v = |name: &str| -> Term {
        let pos = env.iter().position(|n| n == name).expect("env name");
        let index = env.len() - pos;
        Term::Var(uplcrane::ast::Name {
            text: name.into(),
            index,
        })
    };
    let bin = |b: Builtin, a: Term, c: Term| apply_all(Term::Builtin(b), vec![a, c]);
    let cond = bin(Builtin::EqualsInteger, v("p0"), int(0));
    // sum of p1..p{arity-1}
    let mut sum = v("p1");
    for j in 2..arity {
        sum = bin(Builtin::AddInteger, sum, v(&format!("p{j}")));
    }
    let mut else_args = vec![v("s")];
    else_args.push(bin(Builtin::SubtractInteger, v("p0"), int(1)));
    for j in 1..arity {
        else_args.push(bin(Builtin::AddInteger, v(&format!("p{j}")), int(1)));
    }
    let else_call = apply_all(v("s"), else_args);
    let body = Term::Force(Box::new(apply_all(
        Term::Force(Box::new(Term::Builtin(Builtin::IfThenElse))),
        vec![
            cond,
            Term::Delay(Box::new(sum)),
            Term::Delay(Box::new(else_call)),
        ],
    )));
    // Wrap in lams p{arity-1} .. p0, s (innermost last built is outermost wrap order)
    let mut term = body;
    for j in (0..arity).rev() {
        term = Term::Lam {
            param: format!("p{j}"),
            body: Box::new(term),
        };
    }
    Term::Lam {
        param: "s".into(),
        body: Box::new(term),
    }
}

fn loop_inits(arity: usize, countdown: i64) -> Vec<Term> {
    let mut inits = vec![int(countdown)];
    for j in 1..arity {
        inits.push(int(((j - 1) * 10) as i64));
    }
    inits
}

fn prog(term: Term) -> Program {
    Program {
        version: Version(1, 1, 0),
        term,
    }
}

fn int_output(v: i128) -> OutputValue {
    OutputValue::Constant(Constant::Integer(BigInt::from(v)))
}

fn assert_loop_and_engines_agree(program: &Program, arity: usize, expected: OutputValue) {
    let ir = lower_program(program).expect("lower");
    assert!(
        ir.functions.iter().any(|f| f.kind == FuncKind::Loop(arity)),
        "expected FuncKind::Loop({arity}) in IR, got kinds: {:?}",
        ir.functions.iter().map(|f| f.kind).collect::<Vec<_>>()
    );
    let cfg = JitConfig {
        track_budget: false,
        capture_clif: false,
        opt_level: OptLevel::Speed,
    };
    let jit = JitEngine::new().expect("jit engine");
    let budget = ExBudget::unlimited();
    // Tier-1 Baseline (interpreter-path agreement).
    let baseline = jit
        .compile_baseline(FlatAst::from_program(program), cfg)
        .expect("baseline compile")
        .execute(budget)
        .value
        .unwrap_or_else(|e| panic!("baseline eval: {e}"));
    assert_eq!(baseline, expected, "baseline result");
    // Tier-2 Cranelift JIT.
    let tier2 = jit
        .compile(&ir, cfg)
        .expect("tier2 compile")
        .execute(budget)
        .value
        .unwrap_or_else(|e| panic!("tier2 eval: {e}"));
    assert_eq!(tier2, expected, "tier2 result");
}

#[test]
fn twelve_arg_selfpass_loop_detected_and_agrees() {
    let arity = 12;
    // p0=5 countdown, p1..p11 = 0,10,...,100; each iter +1 to p1..p11.
    // Sum = 550 + 11*5 = 605.
    let mut args = vec![loop_m(arity)];
    args.extend(loop_inits(arity, 5));
    let program = prog(apply_all(selfpass_comb(), args));
    assert_loop_and_engines_agree(&program, arity, int_output(605));
}

#[test]
fn case_packed_selfpass_loop_detected_and_agrees() {
    let arity = 4;
    // p0=4, p1=0,p2=10,p3=20 -> finals 4,14,24 sum=42? recompute: inits via
    // loop_inits: p1=0,p2=10,p3=20; +4 each -> 4,14,24 sum = 42.
    let init_args = loop_inits(arity, 4);
    let mut call_args = vec![loop_m(arity)];
    call_args.extend(init_args.iter().cloned());
    let branch_body = apply_all(var1(), call_args); // f M inits...
    let branch = Term::Lam {
        param: "f".into(),
        body: Box::new(branch_body),
    };
    // Direct: case (constr 0 [comb]) [branch]
    let direct = prog(Term::Case {
        scrutinee: Box::new(Term::Constr {
            tag: 0,
            fields: vec![selfpass_comb()],
        }),
        branches: vec![branch.clone()],
    });
    assert_loop_and_engines_agree(&direct, arity, int_output(42));

    // Packed through a let/lam binding: (lam packed (case packed [branch]))
    // applied to (constr 0 [comb]).
    let packed_case = Term::Case {
        scrutinee: Box::new(Term::Var(uplcrane::ast::Name {
            text: "packed".into(),
            index: 1,
        })),
        branches: vec![branch],
    };
    let via_let = prog(apply_all(
        Term::Lam {
            param: "packed".into(),
            body: Box::new(packed_case),
        },
        vec![Term::Constr {
            tag: 0,
            fields: vec![selfpass_comb()],
        }],
    ));
    assert_loop_and_engines_agree(&via_let, arity, int_output(42));
}

// ---------------------------------------------------------------------------
// FFI: libc helpers + a tiny compiled C helper library
// ---------------------------------------------------------------------------

fn data_int(n: i128) -> PlutusData {
    PlutusData::Integer(BigInt::from(n))
}

fn libc_sym(name: &str) -> i64 {
    ffi_sym(0, name).unwrap_or_else(|e| panic!("dlsym {name}: {e}"))
}

fn helper_lib() -> String {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!(
            "uplcrane-wave2-helper-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create helper dir");
        let src = dir.join("helper.c");
        let out = dir.join("libwave2helper.dylib");
        std::fs::write(
            &src,
            r#"
#include <stdint.h>
#include <stddef.h>
int8_t id_c(int8_t x) { return x; }
int16_t id_h(int16_t x) { return x; }
uint16_t id_H(uint16_t x) { return x; }
uint64_t id_L(uint64_t x) { return x; }
size_t id_z(size_t x) { return x; }
int is_null_S(const char *p) { return p == 0; }
"#,
        )
        .expect("write helper.c");
        let status = Command::new("cc")
            .args(["-shared", "-fPIC", "-O2", "-o"])
            .arg(&out)
            .arg(&src)
            .output()
            .expect("run cc for helper library");
        assert!(
            status.status.success(),
            "cc failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        out.to_string_lossy().into_owned()
    })
    .clone()
}

fn helper_sym(name: &str) -> i64 {
    let handle = ffi_open(&helper_lib()).expect("dlopen helper");
    ffi_sym(handle, name).unwrap_or_else(|e| panic!("dlsym helper {name}: {e}"))
}

#[test]
fn variadic_snprintf_apple_silicon() {
    let fn_snprintf = libc_sym("snprintf");
    let buf = ffi_alloc(64).expect("alloc");
    let res = ffi_call(
        fn_snprintf,
        "pzs|is->i",
        &[
            data_int(buf as i128),
            data_int(64),
            PlutusData::Bytes(b"%d %s".to_vec()),
            data_int(42),
            PlutusData::Bytes(b"hi".to_vec()),
        ],
    )
    .expect("snprintf call");
    assert_eq!(res, data_int(5), "snprintf return length");
    let bytes = ffi_read(buf, 64).expect("read buf");
    let nul = bytes.iter().position(|&b| b == 0).expect("NUL term");
    assert_eq!(&bytes[..nul], b"42 hi", "snprintf buffer contents");
    ffi_free(buf).expect("free");
}

#[test]
fn full_c_integer_widths() {
    // c: signed i8 round-trip incl. truncation 200 -> -56.
    let f = helper_sym("id_c");
    assert_eq!(ffi_call(f, "c->c", &[data_int(-5)]).unwrap(), data_int(-5));
    assert_eq!(
        ffi_call(f, "c->c", &[data_int(127)]).unwrap(),
        data_int(127)
    );
    assert_eq!(
        ffi_call(f, "c->c", &[data_int(200)]).unwrap(),
        data_int(-56)
    );
    // h: signed i16.
    let f = helper_sym("id_h");
    assert_eq!(
        ffi_call(f, "h->h", &[data_int(-12345)]).unwrap(),
        data_int(-12345)
    );
    assert_eq!(
        ffi_call(f, "h->h", &[data_int(32767)]).unwrap(),
        data_int(32767)
    );
    // H: unsigned u16.
    let f = helper_sym("id_H");
    assert_eq!(
        ffi_call(f, "H->H", &[data_int(65535)]).unwrap(),
        data_int(65535)
    );
    assert_eq!(ffi_call(f, "H->H", &[data_int(0)]).unwrap(), data_int(0));
    // L: unsigned u64, exact bigint above i64::MAX.
    let f = helper_sym("id_L");
    assert_eq!(
        ffi_call(f, "L->L", &[data_int(u64::MAX as i128)]).unwrap(),
        PlutusData::Integer(BigInt::from(u64::MAX))
    );
    assert_eq!(
        ffi_call(f, "L->L", &[data_int(i64::MAX as i128 + 1)]).unwrap(),
        PlutusData::Integer(BigInt::from(i64::MAX as u64 + 1))
    );
    assert_eq!(ffi_call(f, "L->L", &[data_int(7)]).unwrap(), data_int(7));
    // z: size_t.
    let f = helper_sym("id_z");
    assert_eq!(
        ffi_call(f, "z->z", &[data_int(1234567890123)]).unwrap(),
        data_int(1234567890123)
    );
    // z against real libc strlen.
    let strlen_ptr = libc_sym("strlen");
    assert_eq!(
        ffi_call(strlen_ptr, "s->z", &[PlutusData::Bytes(b"hello".to_vec())]).unwrap(),
        data_int(5)
    );
}

#[test]
fn nullable_cstr_getenv_hit_and_miss_and_arg() {
    let getenv_ptr = libc_sym("getenv");
    // SAFETY: test-local env mutation before any concurrent getenv use in
    // this process beyond this test's own calls.
    unsafe {
        std::env::set_var("UPLCRANE_WAVE2_TEST_VAR", "wave2-hit");
    }
    let hit = ffi_call(
        getenv_ptr,
        "s->S",
        &[PlutusData::Bytes(b"UPLCRANE_WAVE2_TEST_VAR".to_vec())],
    )
    .expect("getenv hit");
    assert_eq!(
        hit,
        PlutusData::Constr(1, vec![PlutusData::Bytes(b"wave2-hit".to_vec())]),
        "getenv hit must be Constr(1,[BData])"
    );
    let miss = ffi_call(
        getenv_ptr,
        "s->S",
        &[PlutusData::Bytes(
            b"UPLCRANE_NONEXISTENT_VAR_987654".to_vec(),
        )],
    )
    .expect("getenv miss");
    assert_eq!(
        miss,
        PlutusData::Constr(0, vec![]),
        "getenv miss must be Constr(0,[])"
    );
    // S as argument: Constr(0,[]) -> NULL, Constr(1,[BData]) -> pointer.
    let f = helper_sym("is_null_S");
    assert_eq!(
        ffi_call(f, "S->i", &[PlutusData::Constr(0, vec![])]).unwrap(),
        data_int(1)
    );
    assert_eq!(
        ffi_call(
            f,
            "S->i",
            &[PlutusData::Constr(
                1,
                vec![PlutusData::Bytes(b"x".to_vec())]
            )]
        )
        .unwrap(),
        data_int(0)
    );
}

// ---------------------------------------------------------------------------
// CLI exit codes
// ---------------------------------------------------------------------------

fn write_temp_prog(name: &str, src: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "uplcrane-wave2-{name}-{}-{}.uplc",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::write(&path, src).expect("write temp program");
    path
}

fn run_cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_uplcrane"))
        .args(args)
        .output()
        .expect("run uplcrane binary")
}

#[test]
fn cli_exit_codes_trap_and_exit_int() {
    // Trap -> exit 1.
    let trap = write_temp_prog("trap", "(program 1.1.0 error)");
    let out = run_cli(&["eval", trap.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "trap must exit 1; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Err"),
        "trap output should show Err: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    // Ok(Integer(42)) without --exit-int -> 0.
    let forty_two = write_temp_prog("int42", "(program 1.1.0 (con integer 42))");
    let out = run_cli(&["eval", forty_two.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "plain Ok must exit 0");

    // Ok(Integer(42)) with --exit-int -> 42.
    let out = run_cli(&["eval", forty_two.to_str().unwrap(), "--exit-int"]);
    assert_eq!(out.status.code(), Some(42), "--exit-int 42 must exit 42");

    // Masking: 300 -> 44.
    let three_hundred = write_temp_prog("int300", "(program 1.1.0 (con integer 300))");
    let out = run_cli(&["eval", three_hundred.to_str().unwrap(), "--exit-int"]);
    assert_eq!(
        out.status.code(),
        Some(44),
        "--exit-int 300 must mask to 44"
    );

    // Sanity: parser accepts the trap file shape used above.
    let _ = parse_program("(program 1.1.0 error)").expect("trap parses");
}
