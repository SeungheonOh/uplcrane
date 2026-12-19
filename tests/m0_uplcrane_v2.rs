//! v0.9.0 M0A Wave 1: Flat escape `127 + LEB128 varuint`, all 31
//! `uplcrane-v2` builtins (`ext_id 0..30`) — 32 MiB ILP32 linear memory,
//! 32-bit integer and DOOM fixed-point ops — with interpreter, Tier-1
//! Baseline JIT and Tier-2 Cranelift JIT parity.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use num_bigint::BigInt;

use uplcrane::runtime::{LINEAR_MEM_SIZE, PartialBuiltin, RuntimeCtx, VAL_UNIT, encode_fixnum};
use uplcrane::{
    Builtin, Constant, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue, PlutusData,
    PlutusValue, Program, Term, Type, Version, decode_flat_ast, decode_program, encode_program,
    lower_program, parse_program,
};

const EXTENDED: [(Builtin, u32, &str, u8); 31] = [
    (Builtin::MemLoadI8, 0, "memLoadI8", 1),
    (Builtin::MemLoadU8, 1, "memLoadU8", 1),
    (Builtin::MemLoadI16, 2, "memLoadI16", 1),
    (Builtin::MemLoadU16, 3, "memLoadU16", 1),
    (Builtin::MemLoadI32, 4, "memLoadI32", 1),
    (Builtin::MemLoadU32, 5, "memLoadU32", 1),
    (Builtin::MemLoadI64, 6, "memLoadI64", 1),
    (Builtin::MemStore8, 7, "memStore8", 2),
    (Builtin::MemStore16, 8, "memStore16", 2),
    (Builtin::MemStore32, 9, "memStore32", 2),
    (Builtin::MemStore64, 10, "memStore64", 2),
    (Builtin::MemCopy, 11, "memCopy", 3),
    (Builtin::MemMove, 12, "memMove", 3),
    (Builtin::MemSet, 13, "memSet", 3),
    (Builtin::MemCmp, 14, "memCmp", 3),
    (Builtin::MemInit, 15, "memInit", 2),
    (Builtin::I32Add, 16, "i32Add", 2),
    (Builtin::I32Sub, 17, "i32Sub", 2),
    (Builtin::I32Mul, 18, "i32Mul", 2),
    (Builtin::I32DivS, 19, "i32DivS", 2),
    (Builtin::I32DivU, 20, "i32DivU", 2),
    (Builtin::I32RemS, 21, "i32RemS", 2),
    (Builtin::I32RemU, 22, "i32RemU", 2),
    (Builtin::I32And, 23, "i32And", 2),
    (Builtin::I32Or, 24, "i32Or", 2),
    (Builtin::I32Xor, 25, "i32Xor", 2),
    (Builtin::I32Shl, 26, "i32Shl", 2),
    (Builtin::I32ShrU, 27, "i32ShrU", 2),
    (Builtin::I32Sar, 28, "i32Sar", 2),
    (Builtin::FixedMul16, 29, "fixedMul16", 2),
    (Builtin::FixedDiv16, 30, "fixedDiv16", 2),
];

#[test]
fn extended_ids_names_arity_and_flat_round_trip() {
    for (b, ext, name, arity) in EXTENDED {
        assert_eq!(b.ext_id(), Some(ext), "{name} ext_id");
        assert_eq!(b.builtin_id(), 127 + ext, "{name} builtin_id");
        assert_eq!(b.flat_tag(), 127, "{name} flat escape tag");
        assert!(b.is_extended(), "{name} is_extended");
        assert_eq!(Builtin::from_ext_id(ext), Some(b), "{name} from_ext_id");
        assert_eq!(
            Builtin::from_builtin_id(127 + ext),
            Some(b),
            "{name} from_builtin_id"
        );
        assert_eq!(b.name(), name);
        assert_eq!(Builtin::from_name(name), Some(b), "{name} from_name");
        assert_eq!(b.arity(), arity, "{name} arity");
        assert_eq!(b.force_count(), 0, "{name} force_count");

        let prog = Program {
            version: Version(1, 1, 0),
            term: Term::Builtin(b),
        };
        let bytes = encode_program(&prog);
        let decoded = decode_program(&bytes).expect("flat decode");
        assert_eq!(decoded, prog, "{name} flat round-trip");
        let ast = decode_flat_ast(&bytes).expect("flat_ast decode");
        assert_eq!(ast.to_term(0), Term::Builtin(b), "{name} flat_ast round-trip");
    }
    assert_eq!(Builtin::from_ext_id(31), None);
    assert_eq!(Builtin::from_builtin_id(158), None);
}

#[test]
fn standard_tags_0_to_126_untouched() {
    for tag in 0u8..=126 {
        let b = Builtin::from_flat_tag(tag).expect("standard tag");
        assert_eq!(b.flat_tag(), tag, "tag {tag} flat_tag");
        assert_eq!(b.builtin_id(), tag as u32, "tag {tag} builtin_id");
        assert_eq!(b.ext_id(), None, "tag {tag} ext_id");
        assert!(!b.is_extended(), "tag {tag} is_extended");
        assert_eq!(Builtin::from_builtin_id(tag as u32), Some(b));
        // Flat round-trip for every standard builtin too.
        let prog = Program {
            version: Version(1, 1, 0),
            term: Term::Builtin(b),
        };
        assert_eq!(decode_program(&encode_program(&prog)).unwrap(), prog);
    }
    assert_eq!(Builtin::from_flat_tag(127), None);
    assert_eq!(Builtin::from_flat_tag(0), Some(Builtin::AddInteger));
    assert_eq!(Builtin::from_flat_tag(126), Some(Builtin::F64Lt));
}

#[test]
fn parser_round_trip_all_extended() {
    for (b, _ext, name, _arity) in EXTENDED {
        let src = format!("(program 1.1.0 (builtin {name}))");
        let prog = parse_program(&src).expect("parse");
        assert_eq!(prog.term, Term::Builtin(b), "{name} text round-trip");
    }
}

fn int_output(v: i128) -> OutputValue {
    OutputValue::Constant(Constant::Integer(BigInt::from(v)))
}

fn run_engines(src: &str) -> (Result<OutputValue, String>, Result<OutputValue, String>) {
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
        .map_err(|e| e.to_string());
    let ir = lower_program(&prog).expect("lower");
    let tier2 = jit
        .compile(&ir, cfg)
        .expect("tier2 compile")
        .execute(budget)
        .value
        .map_err(|e| e.to_string());
    (baseline, tier2)
}

fn assert_engines_agree(src: &str, expected: OutputValue) {
    let (baseline, tier2) = run_engines(src);
    assert_eq!(baseline.as_ref().unwrap(), &expected, "baseline for {src}");
    assert_eq!(tier2.as_ref().unwrap(), &expected, "tier2 for {src}");
}

fn assert_engines_trap(src: &str) {
    let (baseline, tier2) = run_engines(src);
    assert!(baseline.is_err(), "baseline must trap for {src}, got {baseline:?}");
    assert!(tier2.is_err(), "tier2 must trap for {src}, got {tier2:?}");
}

/// `[(lam _ FINAL) STORES...]` sequencing: each store expr is evaluated
/// (for effect on linear memory) before the next, ending in FINAL.
fn seq_program(stores: &[String], fin: &str) -> String {
    let mut expr = fin.to_string();
    for s in stores.iter().rev() {
        expr = format!("[ (lam _ {expr}) {s} ]");
    }
    // peel the artificial spaces around brackets (parser is fine with them)
    format!("(program 1.1.0 {expr})")
}

fn call(name: &str, args: &[&str]) -> String {
    let mut s = format!("[(builtin {name})");
    for a in args {
        s.push_str(&format!(" {a}"));
    }
    s.push(']');
    s
}

fn con_int(v: i128) -> String {
    format!("(con integer {v})")
}

#[test]
fn i32_and_fixed_ops_all_engines() {
    // (builtin name, a, b, expected sign-extended i32 result)
    let cases: [(&str, i128, i128, i128); 28] = [
        ("i32Add", 2147483647, 1, -2147483648),
        ("i32Add", -5, 3, -2),
        ("i32Add", 4294967301, 1, 6), // input truncates to i32 (5) first
        ("i32Sub", -2147483648, 1, 2147483647),
        ("i32Sub", 10, 25, -15),
        ("i32Mul", 65536, 65536, 0),
        ("i32Mul", -6, 7, -42),
        ("i32Mul", 100000, 100000, 1410065408), // wrapping 10^10 mod 2^32
        ("i32DivS", -7, 2, -3),
        ("i32DivS", 7, -2, -3),
        ("i32DivS", -2147483648, 1, -2147483648),
        ("i32DivU", -1, 2, 2147483647),
        ("i32DivU", 7, 3, 2),
        ("i32RemS", -7, 2, -1),
        ("i32RemS", 7, -2, 1),
        ("i32RemU", -1, 7, 1), // (2^32-1) % 7 == 1... verified below via formula cases
        ("i32And", 0b1100, 0b1010, 0b1000),
        ("i32And", -1, 255, 255),
        ("i32Or", 0b1100, 0b1010, 0b1110),
        ("i32Xor", 0b1100, 0b1010, 0b0110),
        ("i32Shl", 1, 33, 2), // shift masked & 31
        ("i32Shl", 1, 31, -2147483648),
        ("i32ShrU", -2147483648, 1, 1073741824),
        ("i32ShrU", -1, 4, 268435455),
        ("i32Sar", -16, 2, -4),
        ("i32Sar", -2147483648, 31, -1),
        ("fixedMul16", 65536, 65536, 65536),
        ("fixedMul16", -65536, 32768, -32768),
    ];
    for (name, a, b, want) in cases {
        // Guard the one formula-derived case against the spec definition.
        let want = if name == "i32RemU" && a == -1 && b == 7 {
            (((a as i32) as u32) % ((b as i32) as u32)) as i32 as i128
        } else {
            want
        };
        let src = format!(
            "(program 1.1.0 {})",
            call(name, &[&con_int(a), &con_int(b)])
        );
        assert_engines_agree(&src, int_output(want));
    }
    // fixedMul16 extra: 0.5 * 0.5 = 0.25 in 16.16
    let src = format!(
        "(program 1.1.0 {})",
        call("fixedMul16", &[&con_int(32768), &con_int(32768)])
    );
    assert_engines_agree(&src, int_output(16384));
}

#[test]
fn fixed_div16_saturation_and_normal_all_engines() {
    let cases: [(&str, i128, i128, i128); 6] = [
        ("fixedDiv16", 65536, 32768, 131072), // 1.0 / 0.5 = 2.0
        ("fixedDiv16", -65536, 32768, -131072),
        ("fixedDiv16", 32768, 65536, 32768), // 0.5 / 1.0 = 0.5... (0.5<<16)/1.0
        ("fixedDiv16", 2147483647, 1, 2147483647),   // saturate +
        ("fixedDiv16", -2147483648, 1, -2147483648), // saturate -
        ("fixedDiv16", 2147483647, -1, -2147483648), // saturate, sign xor < 0
    ];
    for (name, a, b, want) in cases {
        let src = format!(
            "(program 1.1.0 {})",
            call(name, &[&con_int(a), &con_int(b)])
        );
        assert_engines_agree(&src, int_output(want));
    }
}

#[test]
fn i32_div_rem_traps_and_rem_edge_all_engines() {
    // i32RemS i32::MIN % -1 == 0 (no trap)
    let src = format!(
        "(program 1.1.0 {})",
        call("i32RemS", &[&con_int(-2147483648), &con_int(-1)])
    );
    assert_engines_agree(&src, int_output(0));
    for (name, a, b) in [
        ("i32DivS", -2147483648, -1),
        ("i32DivS", 5, 0),
        ("i32DivU", 5, 0),
        ("i32RemS", 5, 0),
        ("i32RemU", 5, 0),
    ] {
        let src = format!(
            "(program 1.1.0 {})",
            call(name, &[&con_int(a), &con_int(b)])
        );
        assert_engines_trap(&src);
    }
}

#[test]
fn mem_load_store_unaligned_and_endian_all_engines() {
    // memStore8 / memLoadI8 (sign) / memLoadU8 at unaligned addr 3.
    let src = seq_program(
        &[call("memStore8", &[&con_int(3), &con_int(171)])],
        &call("memLoadI8", &[&con_int(3)]),
    );
    assert_engines_agree(&src, int_output(-85));
    let src = seq_program(
        &[call("memStore8", &[&con_int(3), &con_int(171)])],
        &call("memLoadU8", &[&con_int(3)]),
    );
    assert_engines_agree(&src, int_output(171));

    // memStore16 LE at unaligned addr 1: -12345, unsigned view 53191.
    let src = seq_program(
        &[call("memStore16", &[&con_int(1), &con_int(-12345)])],
        &call("memLoadI16", &[&con_int(1)]),
    );
    assert_engines_agree(&src, int_output(-12345));
    let src = seq_program(
        &[call("memStore16", &[&con_int(1), &con_int(-12345)])],
        &call("memLoadU16", &[&con_int(1)]),
    );
    assert_engines_agree(&src, int_output(53191));

    // memStore32 LE at unaligned addr 1: -2; U32 view 4294967294; low byte 0xFE.
    let store = call("memStore32", &[&con_int(1), &con_int(-2)]);
    let src = seq_program(
        &[store.clone()],
        &call("memLoadI32", &[&con_int(1)]),
    );
    assert_engines_agree(&src, int_output(-2));
    let src = seq_program(
        &[store.clone()],
        &call("memLoadU32", &[&con_int(1)]),
    );
    assert_engines_agree(&src, int_output(4294967294));
    let src = seq_program(&[store], &call("memLoadU8", &[&con_int(1)]));
    assert_engines_agree(&src, int_output(254));

    // Little-endian byte order: 0x01020304 stored at 0 -> byte0=4, byte3=1.
    let store = call("memStore32", &[&con_int(0), &con_int(16909060)]);
    let src = seq_program(&[store.clone()], &call("memLoadU8", &[&con_int(0)]));
    assert_engines_agree(&src, int_output(4));
    let src = seq_program(&[store], &call("memLoadU8", &[&con_int(3)]));
    assert_engines_agree(&src, int_output(1));

    // memStore64 / memLoadI64 at unaligned addr 3, negative and big (> fixnum).
    let src = seq_program(
        &[call("memStore64", &[&con_int(3), &con_int(-9876543210)])],
        &call("memLoadI64", &[&con_int(3)]),
    );
    assert_engines_agree(&src, int_output(-9876543210));
    let big: i128 = 5_000_000_000_000_000_000;
    let src = seq_program(
        &[call("memStore64", &[&con_int(8), &con_int(big)])],
        &call("memLoadI64", &[&con_int(8)]),
    );
    assert_engines_agree(&src, int_output(big));
}

#[test]
fn mem_init_copy_move_set_cmp_all_engines() {
    // memInit then load back.
    let src = seq_program(
        &[call(
            "memInit",
            &[&con_int(100), "(con bytestring #0102030405)"],
        )],
        &call("memLoadU8", &[&con_int(104)]),
    );
    assert_engines_agree(&src, int_output(5));

    // memCopy forward (non-overlap).
    let src = seq_program(
        &[
            call("memInit", &[&con_int(100), "(con bytestring #0102030405)"]),
            call("memCopy", &[&con_int(200), &con_int(100), &con_int(5)]),
        ],
        &call("memLoadU8", &[&con_int(204)]),
    );
    assert_engines_agree(&src, int_output(5));

    // memCopy overlapping forward within window (copy_within semantics):
    // [1,2,3,4,5] at 100, copy 100..103 -> 102 gives byte 104 == 3.
    let src = seq_program(
        &[
            call("memInit", &[&con_int(100), "(con bytestring #0102030405)"]),
            call("memCopy", &[&con_int(102), &con_int(100), &con_int(3)]),
        ],
        &call("memLoadU8", &[&con_int(104)]),
    );
    assert_engines_agree(&src, int_output(3));

    // memMove overlapping: [1,2,3,4,5] at 200, move 200..204 -> 201: byte204==4.
    let src = seq_program(
        &[
            call("memInit", &[&con_int(200), "(con bytestring #0102030405)"]),
            call("memMove", &[&con_int(201), &con_int(200), &con_int(4)]),
        ],
        &call("memLoadU8", &[&con_int(204)]),
    );
    assert_engines_agree(&src, int_output(4));

    // memSet fill 0xAB at 300 len 4 -> byte 303 == 171.
    let src = seq_program(
        &[call("memSet", &[&con_int(300), &con_int(171), &con_int(4)])],
        &call("memLoadU8", &[&con_int(303)]),
    );
    assert_engines_agree(&src, int_output(171));

    // memCmp: less / greater / equal signs.
    let init2 = [
        call("memInit", &[&con_int(400), "(con bytestring #0102)"]),
        call("memInit", &[&con_int(410), "(con bytestring #0103)"]),
    ];
    let src = seq_program(
        &init2,
        &call("memCmp", &[&con_int(400), &con_int(410), &con_int(2)]),
    );
    assert_engines_agree(&src, int_output(-1));
    let src = seq_program(
        &init2,
        &call("memCmp", &[&con_int(410), &con_int(400), &con_int(2)]),
    );
    assert_engines_agree(&src, int_output(1));
    let src = seq_program(
        &init2,
        &call("memCmp", &[&con_int(400), &con_int(400), &con_int(2)]),
    );
    assert_engines_agree(&src, int_output(0));
}

#[test]
fn mem_oob_traps_all_engines() {
    let lim = LINEAR_MEM_SIZE as i128; // first OOB byte address
    for src in [
        format!("(program 1.1.0 {})", call("memLoadU8", &[&con_int(lim)])),
        format!("(program 1.1.0 {})", call("memLoadU8", &[&con_int(-1)])),
        format!(
            "(program 1.1.0 {})",
            call("memLoadI64", &[&con_int(lim - 7)])
        ),
        format!(
            "(program 1.1.0 {})",
            call("memStore8", &[&con_int(lim), &con_int(1)])
        ),
        format!(
            "(program 1.1.0 {})",
            call("memStore32", &[&con_int(lim - 2), &con_int(1)])
        ),
        format!(
            "(program 1.1.0 {})",
            call("memCopy", &[&con_int(lim - 1), &con_int(0), &con_int(2)])
        ),
        format!(
            "(program 1.1.0 {})",
            call("memCmp", &[&con_int(0), &con_int(lim - 1), &con_int(2)])
        ),
        format!(
            "(program 1.1.0 {})",
            call("memInit", &[&con_int(lim - 1), "(con bytestring #0102)"])
        ),
    ] {
        assert_engines_trap(&src);
    }
    // Last valid byte still works on all engines.
    let src = seq_program(
        &[call("memStore8", &[&con_int(lim - 1), &con_int(255)])],
        &call("memLoadU8", &[&con_int(lim - 1)]),
    );
    assert_engines_agree(&src, int_output(255));
}

fn ival(ctx: &mut RuntimeCtx, v: i128) -> uplcrane::runtime::Val {
    ctx.alloc_bigint(BigInt::from(v))
}

fn interp_out(ctx: &mut RuntimeCtx, b: Builtin, args: &[uplcrane::runtime::Val]) -> OutputValue {
    let out = ctx.eval_builtin_slice(b, args);
    ctx.val_to_output(out).expect("interpreter result")
}

#[test]
fn interpreter_direct_linear_mem_and_traps() {
    let mut ctx = RuntimeCtx::new(ExBudget::unlimited(), false, &[]);
    assert_eq!(ctx.linear_mem().len(), LINEAR_MEM_SIZE);
    assert_eq!(
        ctx.linear_mem_base as usize,
        ctx.linear_mem().as_ptr() as usize
    );
    assert_eq!(ctx.linear_mem_len, LINEAR_MEM_SIZE);
    assert!(ctx.linear_mem().iter().all(|&x| x == 0), "zero-initialized");

    let ii = |ctx: &mut RuntimeCtx, b: Builtin, args: &[i128]| -> OutputValue {
        let vals: Vec<_> = args.iter().map(|&v| ival(ctx, v)).collect();
        interp_out(ctx, b, &vals)
    };

    // memInit + loads (LE, unaligned).
    let bs = ctx.alloc_bytestring(vec![0xde, 0xad, 0xbe, 0xef]);
    let dst = ival(&mut ctx, 500);
    let out = interp_out(&mut ctx, Builtin::MemInit, &[dst, bs]);
    assert_eq!(out, OutputValue::Constant(Constant::Unit));
    assert_eq!(&ctx.linear_mem()[500..504], &[0xde, 0xad, 0xbe, 0xef]);
    assert_eq!(ii(&mut ctx, Builtin::MemLoadU16, &[501]), int_output(0xbead));
    assert_eq!(ii(&mut ctx, Builtin::MemLoadI8, &[500]), int_output(-34));

    // memSet / memCopy (overlap) / memMove (overlap backwards).
    let _ = ii(&mut ctx, Builtin::MemSet, &[600, 7, 4]);
    assert_eq!(&ctx.linear_mem()[600..604], &[7, 7, 7, 7]);
    let _ = ii(&mut ctx, Builtin::MemCopy, &[602, 500, 2]);
    assert_eq!(&ctx.linear_mem()[602..604], &[0xde, 0xad]);
    let _ = ii(&mut ctx, Builtin::MemMove, &[603, 602, 2]);
    assert_eq!(&ctx.linear_mem()[603..605], &[0xde, 0xad]);

    // memCmp signs.
    assert_eq!(ii(&mut ctx, Builtin::MemCmp, &[500, 600, 2]), int_output(1));
    assert_eq!(ii(&mut ctx, Builtin::MemCmp, &[600, 500, 2]), int_output(-1));
    assert_eq!(ii(&mut ctx, Builtin::MemCmp, &[500, 500, 2]), int_output(0));

    // memStore64/memLoadI64 round-trip outside fixnum range boxes as BigInt.
    let _ = ii(
        &mut ctx,
        Builtin::MemStore64,
        &[700, 5_000_000_000_000_000_000],
    );
    assert_eq!(
        ii(&mut ctx, Builtin::MemLoadI64, &[700]),
        int_output(5_000_000_000_000_000_000)
    );

    // OOB / negative / > u32::MAX addresses trap (VAL_ERR), incl. width overflow.
    for (b, addr) in [
        (Builtin::MemLoadU8, -1i128),
        (Builtin::MemLoadU8, 4294967296),
        (Builtin::MemLoadU8, LINEAR_MEM_SIZE as i128),
        (Builtin::MemLoadI64, LINEAR_MEM_SIZE as i128 - 7),
    ] {
        let a = ival(&mut ctx, addr);
        let out = ctx.eval_builtin_slice(b, &[a]);
        assert_eq!(out, uplcrane::runtime::VAL_ERR, "{b} addr {addr} must trap");
        ctx.error = None;
    }
    let a = ival(&mut ctx, LINEAR_MEM_SIZE as i128);
    let v = ival(&mut ctx, 1);
    assert_eq!(
        ctx.eval_builtin_slice(Builtin::MemStore8, &[a, v]),
        uplcrane::runtime::VAL_ERR
    );
    ctx.error = None;

    // i32 edge semantics at interpreter level.
    assert_eq!(
        ii(&mut ctx, Builtin::I32RemS, &[-2147483648, -1]),
        int_output(0)
    );
    let a = ival(&mut ctx, -2147483648);
    let m1 = ival(&mut ctx, -1);
    assert_eq!(
        ctx.eval_builtin_slice(Builtin::I32DivS, &[a, m1]),
        uplcrane::runtime::VAL_ERR
    );
    ctx.error = None;
    assert_eq!(
        ii(&mut ctx, Builtin::FixedDiv16, &[2147483647, 1]),
        int_output(2147483647)
    );
    assert_eq!(VAL_UNIT, 0x01);
}

// ---------------------------------------------------------------------------
// Wave 2: LazyCompiledProgram stepping, ArenaWatermark, M0 hard gate
// ---------------------------------------------------------------------------

fn lazy_of_text(src: &str) -> uplcrane::LazyCompiledProgram {
    let prog = parse_program(src).unwrap_or_else(|e| panic!("parse {src}: {e}"));
    let ir = lower_program(&prog).expect("lower");
    let cfg = JitConfig {
        track_budget: false,
        capture_clif: false,
        opt_level: OptLevel::Speed,
    };
    JitEngine::new()
        .expect("jit engine")
        .compile_lazy(ir, cfg)
        .expect("lazy compile")
}

/// Snapshot of every observable `RuntimeCtx` pool length.
fn pool_lens(ctx: &RuntimeCtx) -> [usize; 11] {
    [
        ctx.bigints.len(),
        ctx.bytestrings.len(),
        ctx.strings.len(),
        ctx.datas.len(),
        ctx.bls_g1s.len(),
        ctx.bls_g2s.len(),
        ctx.bls_mls.len(),
        ctx.arrays.len(),
        ctx.values.len(),
        ctx.partial_builtins.len(),
        ctx.logs.len(),
    ]
}

#[test]
fn watermark_rewinds_arena_and_all_pools_preserving_linear_mem() {
    let lazy = lazy_of_text("(program 1.1.0 (con integer 0))");
    let mut ctx = lazy.new_ctx(ExBudget::unlimited());

    // Guest linear memory content must survive the reset untouched.
    ctx.linear_mem_mut()[100] = 0xab;
    ctx.linear_mem_mut()[101] = 0xcd;
    let wm = ctx.save_watermark();
    let lens_at_wm = pool_lens(&ctx);
    let arena_at_wm = ctx.arena_bytes_used();

    let big = BigInt::from(i64::MAX as i128 + 12345);
    let _ = ctx.alloc_bigint(big.clone());
    let _ = ctx.alloc_bytestring(vec![1, 2, 3, 4]);
    let _ = ctx.alloc_string("hello watermark".into());
    let _ = ctx.alloc_data(PlutusData::Integer(big));
    let _ = ctx.alloc_array(0, vec![encode_fixnum(1), encode_fixnum(2)]);
    let _ = ctx.alloc_value(PlutusValue::empty());
    let _ = ctx.alloc_partial_builtin(PartialBuiltin {
        builtin: Builtin::AddInteger,
        forces_remaining: 0,
        args: vec![encode_fixnum(3)],
    });
    let _ = ctx.alloc_pair(&Type::Integer, &Type::String, encode_fixnum(9), VAL_UNIT);
    let _ = ctx.alloc_constr(0, &[encode_fixnum(1), encode_fixnum(2)]);
    ctx.logs.push("per-frame log line".into());
    // Force growth beyond the primary 64 KiB slab.
    for _ in 0..50_000 {
        let _ = ctx.alloc_constr(1, &[encode_fixnum(7); 4]);
    }
    assert_ne!(pool_lens(&ctx), lens_at_wm, "pools must grow after watermark");
    assert!(ctx.arena_bytes_used() > arena_at_wm, "arena must grow after watermark");

    ctx.reset_to_watermark(wm);

    assert_eq!(pool_lens(&ctx), lens_at_wm, "all Vec pools rewind to watermark");
    assert_eq!(ctx.arena_bytes_used(), arena_at_wm, "arena rewinds to watermark");
    assert_eq!(&ctx.linear_mem()[100..102], &[0xab, 0xcd], "linear_mem preserved");
    assert!(ctx.error.is_none(), "sticky error cleared");
    // Digest helper over the preserved region is stable across resets.
    let d1 = ctx.linear_mem_blake2b_256(1024);
    ctx.reset_to_watermark(wm);
    assert_eq!(ctx.linear_mem_blake2b_256(1024), d1);
}

#[test]
fn lazy_stepping_preserves_init_closures_across_watermark_resets() {
    // Constr 0 [init_fn, tick_fn, fb_info_fn]; tick allocates a String via
    // decodeUtf8 per call, then returns frame + 7.
    let src = "(program 1.1.0 (constr 0 \
        (lam _u [(lam _a (con unit ())) [(builtin memInit) (con integer 64) (con bytestring #deadbeef)]]) \
        (lam f [(lam _s [(builtin addInteger) f (con integer 7)]) [(builtin decodeUtf8) (con bytestring #6869)]]) \
        (lam _u (constr 0 (con integer 1) (con integer 2) (con integer 3))) \
    ))";
    let mut lazy = lazy_of_text(src);
    let mut ctx = lazy.new_ctx(ExBudget::unlimited());

    let root = lazy.execute_val_in_ctx(&mut ctx).expect("entry");
    let (tag, fields) = ctx.raw_constr_fields(root).expect("root Constr 0");
    assert_eq!(tag, 0);
    assert_eq!(fields.len(), 3);
    let (init_fn, tick_fn, fb_info_fn) = (fields[0], fields[1], fields[2]);

    assert_eq!(
        lazy.call_closure_in_ctx(init_fn, VAL_UNIT, &mut ctx)
            .expect("init_fn"),
        VAL_UNIT
    );
    assert_eq!(&ctx.linear_mem()[64..68], &[0xde, 0xad, 0xbe, 0xef]);

    let wm = ctx.save_watermark();
    let strings_at_wm = ctx.strings.len();
    let arena_at_wm = ctx.arena_bytes_used();

    for frame in [41i64, 41, 100] {
        let out = lazy
            .call_closure_in_ctx(tick_fn, encode_fixnum(frame), &mut ctx)
            .expect("tick_fn");
        assert_eq!((out as i64) >> 1, frame + 7, "tick result at frame {frame}");
        assert_eq!(
            ctx.strings.len(),
            strings_at_wm + 1,
            "tick allocates exactly one string per frame"
        );
        ctx.reset_to_watermark(wm);
        assert_eq!(ctx.strings.len(), strings_at_wm, "string pool rewound");
        assert_eq!(ctx.arena_bytes_used(), arena_at_wm, "arena rewound");
    }

    // fb_info_fn closure also survived every reset.
    let fb = lazy
        .call_closure_in_ctx(fb_info_fn, VAL_UNIT, &mut ctx)
        .expect("fb_info_fn");
    let (fb_tag, fb_fields) = ctx.raw_constr_fields(fb).expect("fb_info Constr");
    assert_eq!(fb_tag, 0);
    let vals: Vec<i64> = fb_fields.iter().map(|&v| (v as i64) >> 1).collect();
    assert_eq!(vals, vec![1, 2, 3]);
    ctx.reset_to_watermark(wm);
    assert_eq!(&ctx.linear_mem()[64..68], &[0xde, 0xad, 0xbe, 0xef]);
}

fn gate_example_exe() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("CARGO_BIN_EXE_m0_raster_gate") {
        candidates.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            candidates.push(anc.join("examples").join("m0_raster_gate"));
            candidates.push(
                anc.join("release")
                    .join("examples")
                    .join("m0_raster_gate"),
            );
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/release/examples/m0_raster_gate"),
    );
    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("m0_raster_gate example binary not found; tried candidates"))
}

fn run_gate_example() -> HashMap<String, String> {
    let out = Command::new(gate_example_exe())
        .output()
        .expect("spawn m0_raster_gate example");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "m0_raster_gate failed: {} stderr={}",
        String::from_utf8_lossy(&out.stderr),
        stdout
    );
    let mut map = HashMap::new();
    for line in stdout.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

/// M0 falsifiable hard abort gate: spawns `examples/m0_raster_gate` twice
/// as independent OS processes and asserts all four gates from the exact
/// numbers each process prints (FPS, RSS@500 vs RSS@10000, startup ms,
/// cross-process BLAKE2b-256 of linear_mem[0..256_000]).
#[test]
fn m0_hard_gate_two_processes() {
    let a = run_gate_example();
    let b = run_gate_example();

    let get = |m: &HashMap<String, String>, k: &str| -> String {
        m.get(k)
            .unwrap_or_else(|| panic!("missing {k} in gate output: {m:?}"))
            .clone()
    };
    let fps: f64 = get(&a, "FPS").parse().expect("FPS parses");
    let startup_ms: f64 = get(&a, "STARTUP_MS").parse().expect("STARTUP_MS parses");
    let rss_500: u64 = get(&a, "RSS_500_BYTES").parse().expect("RSS_500 parses");
    let rss_10000: u64 = get(&a, "RSS_10000_BYTES").parse().expect("RSS_10000 parses");
    let rss_delta: u64 = get(&a, "RSS_DELTA_BYTES").parse().expect("RSS_DELTA parses");
    let digest_a = get(&a, "BLAKE2B256");
    let digest_b = get(&b, "BLAKE2B256");

    println!("M0 gate run A: FPS={fps} STARTUP_MS={startup_ms} RSS_500={rss_500} RSS_10000={rss_10000} RSS_DELTA={rss_delta}");
    println!("M0 gate run B: FPS={} STARTUP_MS={} RSS_500={} RSS_10000={}", get(&b, "FPS"), get(&b, "STARTUP_MS"), get(&b, "RSS_500_BYTES"), get(&b, "RSS_10000_BYTES"));
    println!("M0 BLAKE2b-256 A={digest_a}");
    println!("M0 BLAKE2b-256 B={digest_b}");

    assert_eq!(get(&a, "FRAMES"), "10000");
    assert_eq!(get(&a, "LOOP_ARITY"), "5", "pixel loop must be a FuncKind::Loop");
    assert!(fps >= 60.0, "gate 1 failed: {fps} FPS < 60");
    assert_eq!(rss_delta, rss_10000.saturating_sub(rss_500));
    assert!(rss_delta < 1024 * 1024, "gate 2 failed: RSS delta {rss_delta} >= 1 MiB");
    assert!(startup_ms < 500.0, "gate 3 failed: startup {startup_ms} ms >= 500");
    assert_eq!(digest_a.len(), 64, "blake2b-256 hex digest is 64 chars");
    assert!(
        digest_a.bytes().all(|c| c.is_ascii_hexdigit()),
        "digest must be hex: {digest_a}"
    );
    assert_eq!(digest_a, digest_b, "gate 4 failed: cross-process digests differ");
}
