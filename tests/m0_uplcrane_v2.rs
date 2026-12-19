//! v0.9.0 M0A Wave 1: Flat escape `127 + LEB128 varuint`, all 31
//! `uplcrane-v2` builtins (`ext_id 0..30`) — 32 MiB ILP32 linear memory,
//! 32-bit integer and DOOM fixed-point ops — with interpreter, Tier-1
//! Baseline JIT and Tier-2 Cranelift JIT parity.

use num_bigint::BigInt;

use uplcrane::runtime::{LINEAR_MEM_SIZE, RuntimeCtx, VAL_UNIT};
use uplcrane::{
    Builtin, Constant, ExBudget, FlatAst, JitConfig, JitEngine, OptLevel, OutputValue, Program,
    Term, Version, decode_flat_ast, decode_program, encode_program, lower_program, parse_program,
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
