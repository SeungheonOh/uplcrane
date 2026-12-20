//! Tests for the UPLC -> WebAssembly backend (`wasm-backend` feature).
//!
//! These compile small programs to `.wasm` and assert the emitted
//! module shape (magic/version, required exports). Execution parity
//! of the generated module (e.g. the DOOM guest DEMO1 hash) is
//! covered by the Node bench in `doom/web/bench_node.mjs`, which
//! needs a JS engine this crate does not depend on.

#![cfg(feature = "wasm-backend")]

use uplcrane::{compile_program_to_wasm, parse_program};

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn compile_src(src: &str) -> Vec<u8> {
    let prog = parse_program(src).expect("parse");
    compile_program_to_wasm(&prog).expect("compile to wasm")
}

#[test]
fn emits_valid_module_with_guest_exports() {
    let wasm = compile_src("(program 1.0.0 (con integer 42))");
    assert!(wasm.len() > 8);
    assert_eq!(&wasm[0..4], b"\0asm", "wasm magic");
    assert_eq!(&wasm[4..8], [1, 0, 0, 0], "wasm version 1");
    for export in [
        "memory",
        "run_entry",
        "init",
        "tick",
        "fb_info",
        "arena_reset",
        "arena_watermark",
        "key_down",
        "key_up",
        "key_mask",
        "last_error",
    ] {
        assert!(
            contains(&wasm, export.as_bytes()),
            "missing export {export}"
        );
    }
}

#[test]
fn compiles_case_and_arithmetic() {
    // Case branches with multi-arg lambdas exercise the CaseTarget
    // direct/curry paths; arithmetic exercises fixnum fast paths.
    let src = "(program 1.1.0 (lam p (case p \
        [(lam a (lam b [(builtin addInteger) a b])) \
         (lam a (lam b [(builtin multiplyInteger) a b])) \
         (lam a (lam b [(builtin subtractInteger) a b]))])))";
    let wasm = compile_src(src);
    assert_eq!(&wasm[0..4], b"\0asm");
}

#[test]
fn compiles_builtins_and_constr() {
    let src = "(program 1.1.0 (constr 0 (con integer 1) (con integer 2) (con integer 3)))";
    let wasm = compile_src(src);
    assert_eq!(&wasm[0..4], b"\0asm");
}

#[test]
fn compilation_is_deterministic() {
    let src = "(program 1.0.0 (lam x [(builtin addInteger) x (con integer 1)]))";
    let a = compile_src(src);
    let b = compile_src(src);
    assert_eq!(a, b);
}

#[test]
fn flat_roundtrip_compiles() {
    let prog = parse_program("(program 1.0.0 (lam x [(builtin addInteger) x (con integer 7)]))")
        .expect("parse");
    let flat = uplcrane::encode_program(&prog);
    let decoded = uplcrane::decode_program(&flat).expect("decode flat");
    let wasm = compile_program_to_wasm(&decoded).expect("compile to wasm");
    assert_eq!(&wasm[0..4], b"\0asm");
}
