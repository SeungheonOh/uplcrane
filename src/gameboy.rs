use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use num_traits::ToPrimitive;

use crate::ast::{Builtin, Constant, EvalResult, Name, OutputValue, Program, Term, Version};

pub const GB_WIDTH: usize = 160;
pub const GB_HEIGHT: usize = 144;
pub const GB_FRAMEBUFFER_BYTES: usize = (GB_WIDTH * GB_HEIGHT) / 4; // 5,760 bytes (2bpp packed)
pub const GB_FRAME_CYCLES: u64 = 70_224;
pub const GB_CPU_HZ: f64 = 4_194_304.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoyRunResult {
    pub framebuffer: Vec<u8>,
    pub serial: Vec<u8>,
    pub pc: u16,
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub total_cycles: u64,
}

impl GameBoyRunResult {
    pub fn decode(res: &EvalResult) -> Result<Self, String> {
        let out = res
            .value
            .as_ref()
            .map_err(|e| format!("UPLC evaluation failed: {e}"))?;
        let OutputValue::Constr(0, fields) = out else {
            return Err(format!("expected Constr 0 result, got {out}"));
        };
        if fields.len() != 13 {
            return Err(format!(
                "expected 13 result fields from Game Boy UPLC program, got {}",
                fields.len()
            ));
        }
        let get_bs = |idx: usize| -> Result<Vec<u8>, String> {
            match &fields[idx] {
                OutputValue::Constant(Constant::ByteString(b)) => Ok(b.clone()),
                other => Err(format!("field {idx}: expected ByteString, got {other}")),
            }
        };
        let get_u64 = |idx: usize| -> Result<u64, String> {
            match &fields[idx] {
                OutputValue::Constant(Constant::Integer(n)) => n
                    .to_u64()
                    .ok_or_else(|| format!("field {idx}: integer {n} out of u64 range")),
                other => Err(format!("field {idx}: expected Integer, got {other}")),
            }
        };
        Ok(Self {
            framebuffer: get_bs(0)?,
            serial: get_bs(1)?,
            pc: get_u64(2)? as u16,
            a: get_u64(3)? as u8,
            f: get_u64(4)? as u8,
            b: get_u64(5)? as u8,
            c: get_u64(6)? as u8,
            d: get_u64(7)? as u8,
            e: get_u64(8)? as u8,
            h: get_u64(9)? as u8,
            l: get_u64(10)? as u8,
            sp: get_u64(11)? as u16,
            total_cycles: get_u64(12)?,
        })
    }
}

// =========================================================================
// Ergonomic Named UPLC 1.1.0 AST Builder + De Bruijn Resolver + Formatter
// =========================================================================

#[derive(Clone)]
pub enum Uplc {
    Var(&'static str),
    Int(i64),
    Bool(bool),
    Bytes(Vec<u8>),
    Unit,
    Lam(&'static str, Box<Uplc>),
    App(Box<Uplc>, Box<Uplc>),
    Force(Box<Uplc>),
    Delay(Box<Uplc>),
    Builtin(Builtin),
    Constr(u64, Vec<Uplc>),
    Case(Box<Uplc>, Vec<Uplc>),
}

impl Uplc {
    pub fn to_program(&self) -> Program {
        let mut scope = Vec::new();
        Program {
            version: Version(1, 1, 0),
            term: self.to_term(&mut scope),
        }
    }

    fn to_term(&self, scope: &mut Vec<&'static str>) -> Term {
        match self {
            Uplc::Var(name) => {
                let idx = scope
                    .iter()
                    .rev()
                    .position(|s| s == name)
                    .map(|p| p + 1)
                    .unwrap_or_else(|| panic!("unbound variable '{name}' in Game Boy UPLC builder"));
                Term::Var(Name {
                    text: (*name).to_string(),
                    index: idx,
                })
            }
            Uplc::Int(n) => Term::Constant(Constant::Integer((*n).into())),
            Uplc::Bool(b) => Term::Constant(Constant::Bool(*b)),
            Uplc::Bytes(bs) => Term::Constant(Constant::ByteString(bs.clone())),
            Uplc::Unit => Term::Constant(Constant::Unit),
            Uplc::Lam(param, body) => {
                scope.push(*param);
                let b = body.to_term(scope);
                scope.pop();
                Term::Lam {
                    param: (*param).to_string(),
                    body: Box::new(b),
                }
            }
            Uplc::App(f, a) => Term::Apply(
                Box::new(f.to_term(scope)),
                Box::new(a.to_term(scope)),
            ),
            Uplc::Force(e) => Term::Force(Box::new(e.to_term(scope))),
            Uplc::Delay(e) => Term::Delay(Box::new(e.to_term(scope))),
            Uplc::Builtin(b) => Term::Builtin(*b),
            Uplc::Constr(tag, fields) => Term::Constr {
                tag: *tag,
                fields: fields.iter().map(|f| f.to_term(scope)).collect(),
            },
            Uplc::Case(s, brs) => Term::Case {
                scrutinee: Box::new(s.to_term(scope)),
                branches: brs.iter().map(|b| b.to_term(scope)).collect(),
            },
        }
    }

    pub fn node_count(&self) -> usize {
        match self {
            Uplc::Var(_)
            | Uplc::Int(_)
            | Uplc::Bool(_)
            | Uplc::Bytes(_)
            | Uplc::Unit
            | Uplc::Builtin(_) => 1,
            Uplc::Lam(_, b) | Uplc::Force(b) | Uplc::Delay(b) => 1 + b.node_count(),
            Uplc::App(f, a) => 1 + f.node_count() + a.node_count(),
            Uplc::Constr(_, fs) => 1 + fs.iter().map(Uplc::node_count).sum::<usize>(),
            Uplc::Case(s, bs) => {
                1 + s.node_count() + bs.iter().map(Uplc::node_count).sum::<usize>()
            }
        }
    }

    pub fn to_uplc_text(&self) -> String {
        let mut out = String::with_capacity(64 * 1024);
        out.push_str("(program 1.1.0 ");
        self.write_text(&mut out);
        out.push(')');
        out
    }

    fn write_text(&self, out: &mut String) {
        use std::fmt::Write;
        match self {
            Uplc::Var(n) => out.push_str(n),
            Uplc::Int(v) => {
                let _ = write!(out, "(con integer {v})");
            }
            Uplc::Bool(true) => out.push_str("(con bool True)"),
            Uplc::Bool(false) => out.push_str("(con bool False)"),
            Uplc::Bytes(bs) => {
                out.push_str("(con bytestring #");
                for &b in bs {
                    let _ = write!(out, "{b:02x}");
                }
                out.push(')');
            }
            Uplc::Unit => out.push_str("(con unit ())"),
            Uplc::Lam(p, b) => {
                let _ = write!(out, "(lam {p} ");
                b.write_text(out);
                out.push(')');
            }
            Uplc::App(f, a) => {
                out.push('[');
                f.write_text(out);
                out.push(' ');
                a.write_text(out);
                out.push(']');
            }
            Uplc::Force(e) => {
                out.push_str("(force ");
                e.write_text(out);
                out.push(')');
            }
            Uplc::Delay(e) => {
                out.push_str("(delay ");
                e.write_text(out);
                out.push(')');
            }
            Uplc::Builtin(b) => {
                let _ = write!(out, "(builtin {b})");
            }
            Uplc::Constr(tag, fs) => {
                let _ = write!(out, "(constr {tag}");
                for f in fs {
                    out.push(' ');
                    f.write_text(out);
                }
                out.push(')');
            }
            Uplc::Case(s, bs) => {
                out.push_str("(case ");
                s.write_text(out);
                for b in bs {
                    out.push(' ');
                    b.write_text(out);
                }
                out.push(')');
            }
        }
    }
}

fn v(n: &'static str) -> Uplc {
    Uplc::Var(n)
}
fn int(n: i64) -> Uplc {
    Uplc::Int(n)
}
fn bytes(bs: Vec<u8>) -> Uplc {
    Uplc::Bytes(bs)
}
fn unit() -> Uplc {
    Uplc::Unit
}
fn lam(p: &'static str, b: Uplc) -> Uplc {
    Uplc::Lam(p, Box::new(b))
}
fn lams(ps: &[&'static str], mut b: Uplc) -> Uplc {
    for &p in ps.iter().rev() {
        b = lam(p, b);
    }
    b
}
fn app(f: Uplc, a: Uplc) -> Uplc {
    Uplc::App(Box::new(f), Box::new(a))
}
fn apps(mut f: Uplc, args: &[Uplc]) -> Uplc {
    for a in args {
        f = app(f, a.clone());
    }
    f
}
fn force(e: Uplc) -> Uplc {
    Uplc::Force(Box::new(e))
}
fn delay(e: Uplc) -> Uplc {
    Uplc::Delay(Box::new(e))
}
fn constr(tag: u64, fields: Vec<Uplc>) -> Uplc {
    Uplc::Constr(tag, fields)
}
fn case_c(scrut: Uplc, params: &[&'static str], body: Uplc) -> Uplc {
    Uplc::Case(Box::new(scrut), vec![lams(params, body)])
}
fn let_(name: &'static str, rhs: Uplc, body: Uplc) -> Uplc {
    app(lam(name, body), rhs)
}
fn let_many(bindings: &[(&'static str, Uplc)], mut body: Uplc) -> Uplc {
    for (name, rhs) in bindings.iter().rev() {
        body = let_(name, rhs.clone(), body);
    }
    body
}
fn if_(cond: Uplc, t: Uplc, e: Uplc) -> Uplc {
    force(apps(
        force(Uplc::Builtin(Builtin::IfThenElse)),
        &[cond, delay(t), delay(e)],
    ))
}
fn bin_b(b: Builtin, a: Uplc, c: Uplc) -> Uplc {
    apps(Uplc::Builtin(b), &[a, c])
}
fn add(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::AddInteger, a, b)
}
fn sub(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::SubtractInteger, a, b)
}
fn mul(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::MultiplyInteger, a, b)
}
fn quot(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::QuotientInteger, a, b)
}
fn rem(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::RemainderInteger, a, b)
}
fn eq(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::EqualsInteger, a, b)
}
fn lt(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::LessThanInteger, a, b)
}
fn le(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::LessThanEqualsInteger, a, b)
}
fn idx_bs(bs: Uplc, idx: Uplc) -> Uplc {
    bin_b(Builtin::IndexByteString, bs, idx)
}
fn cons_bs(byte: Uplc, bs: Uplc) -> Uplc {
    bin_b(Builtin::ConsByteString, byte, bs)
}
fn app_bs(a: Uplc, b: Uplc) -> Uplc {
    bin_b(Builtin::AppendByteString, a, b)
}

/// Binary-tree integer switch `[lo..=hi]` with O(log N) depth (no heap `case` coercion).
fn switch_int<F>(expr: Uplc, lo: i64, hi: i64, f: &F) -> Uplc
where
    F: Fn(i64) -> Uplc,
{
    if lo >= hi {
        return f(lo);
    }
    let mid = lo + (hi - lo) / 2;
    if_(
        le(expr.clone(), int(mid)),
        switch_int(expr.clone(), lo, mid, f),
        switch_int(expr, mid + 1, hi, f),
    )
}

fn z_comb() -> Uplc {
    let half = lam("x", app(v("f"), lam("vv", app(app(v("x"), v("x")), v("vv")))));
    lam("f", app(half.clone(), half))
}

fn z_loop(self_name: &'static str, params: &[&'static str], body: Uplc, init: &[Uplc]) -> Uplc {
    apps(app(v("z"), lam(self_name, lams(params, body))), init)
}

fn z_fn(self_name: &'static str, params: &[&'static str], body: Uplc) -> Uplc {
    app(v("z"), lam(self_name, lams(params, body)))
}

// =========================================================================
// Bitwise & Tree Memory Helpers
// =========================================================================

fn make_nibble_lut(op: u8) -> Vec<u8> {
    let mut lut = Vec::with_capacity(256);
    for a in 0..16u8 {
        for b in 0..16u8 {
            lut.push(match op {
                0 => a & b,
                1 => a | b,
                2 => a ^ b,
                _ => unreachable!(),
            });
        }
    }
    lut
}

fn make_bit_helper(lut_name: &'static str) -> Uplc {
    // Takes packed `x * 256 + y` -> 8-bit bitwise result (0 allocations).
    lam(
        "p",
        let_many(
            &[("x", quot(v("p"), int(256))), ("y", rem(v("p"), int(256)))],
            add(
                mul(
                    idx_bs(
                        v(lut_name),
                        add(mul(quot(v("x"), int(16)), int(16)), quot(v("y"), int(16))),
                    ),
                    int(16),
                ),
                idx_bs(
                    v(lut_name),
                    add(mul(rem(v("x"), int(16)), int(16)), rem(v("y"), int(16))),
                ),
            ),
        ),
    )
}

fn call_and8(a: Uplc, b: Uplc) -> Uplc {
    app(v("and8"), add(mul(a, int(256)), b))
}
fn call_or8(a: Uplc, b: Uplc) -> Uplc {
    app(v("or8"), add(mul(a, int(256)), b))
}
fn call_xor8(a: Uplc, b: Uplc) -> Uplc {
    app(v("xor8"), add(mul(a, int(256)), b))
}

fn wrap16(e: Uplc) -> Uplc {
    rem(add(e, int(65536)), int(65536))
}

fn word_get(w: Uplc, lane: Uplc) -> Uplc {
    switch_int(lane, 0, 3, &|k| match k {
        0 => rem(w.clone(), int(256)),
        1 => rem(quot(w.clone(), int(256)), int(256)),
        2 => rem(quot(w.clone(), int(65536)), int(256)),
        3 => quot(w.clone(), int(16_777_216)),
        _ => unreachable!(),
    })
}

fn word_set_fn() -> Uplc {
    // Takes `Constr 0 [w, lane, val]` -> updated 32-bit word
    lam(
        "wp",
        case_c(
            v("wp"),
            &["w", "ln", "nv"],
            switch_int(v("ln"), 0, 3, &|k| {
                let scale = match k {
                    0 => 1,
                    1 => 256,
                    2 => 65536,
                    3 => 16_777_216,
                    _ => unreachable!(),
                };
                let old_b = word_get(v("w"), int(k));
                add(v("w"), mul(sub(v("nv"), old_b), int(scale)))
            }),
        ),
    )
}

fn t8_get_fn() -> Uplc {
    const F: [&str; 8] = ["f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7"];
    lam(
        "gp",
        case_c(
            v("gp"),
            &["nd", "gi"],
            case_c(v("nd"), &F, switch_int(v("gi"), 0, 7, &|k| v(F[k as usize]))),
        ),
    )
}

fn t8_set_fn() -> Uplc {
    const F: [&str; 8] = ["f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7"];
    lam(
        "sp_pkt",
        case_c(
            v("sp_pkt"),
            &["nd", "si", "sv"],
            case_c(
                v("nd"),
                &F,
                switch_int(v("si"), 0, 7, &|k| {
                    let fields = (0..8)
                        .map(|j| if j == k { v("sv") } else { v(F[j as usize]) })
                        .collect();
                    constr(0, fields)
                }),
            ),
        ),
    )
}

fn t4_get(nd: Uplc, i: Uplc) -> Uplc {
    const F: [&str; 4] = ["p0", "p1", "p2", "p3"];
    case_c(nd, &F, switch_int(i, 0, 3, &|k| v(F[k as usize])))
}

fn t4_set(nd: Uplc, i: Uplc, sv: Uplc) -> Uplc {
    const F: [&str; 4] = ["p0", "p1", "p2", "p3"];
    case_c(
        nd,
        &F,
        switch_int(i, 0, 3, &|k| {
            let fields = (0..4)
                .map(|j| if j == k { sv.clone() } else { v(F[j as usize]) })
                .collect();
            constr(0, fields)
        }),
    )
}

fn t64_get_word(t64: Uplc, widx: Uplc) -> Uplc {
    app(
        v("t8_get"),
        constr(
            0,
            vec![
                app(
                    v("t8_get"),
                    constr(0, vec![t64, quot(widx.clone(), int(8))]),
                ),
                rem(widx, int(8)),
            ],
        ),
    )
}

fn t64_set_word(t64: Uplc, widx: Uplc, w: Uplc) -> Uplc {
    let_(
        "t64n",
        t64,
        let_many(
            &[
                ("wi", widx),
                ("oi", quot(v("wi"), int(8))),
                ("ii", rem(v("wi"), int(8))),
                ("c", app(v("t8_get"), constr(0, vec![v("t64n"), v("oi")]))),
            ],
            app(
                v("t8_set"),
                constr(
                    0,
                    vec![
                        v("t64n"),
                        v("oi"),
                        app(v("t8_set"), constr(0, vec![v("c"), v("ii"), w])),
                    ],
                ),
            ),
        ),
    )
}

fn t64_get_byte_fn() -> Uplc {
    // Takes `Constr 0 [t64, off]` (off in 0..255)
    lam(
        "p64g",
        case_c(
            v("p64g"),
            &["t", "off"],
            let_(
                "w",
                t64_get_word(v("t"), quot(v("off"), int(4))),
                word_get(v("w"), rem(v("off"), int(4))),
            ),
        ),
    )
}

fn t64_set_byte_fn() -> Uplc {
    // Takes `Constr 0 [t64, off, val]`
    lam(
        "p64s",
        case_c(
            v("p64s"),
            &["t", "off", "nv"],
            let_many(
                &[
                    ("wi", quot(v("off"), int(4))),
                    ("ln", rem(v("off"), int(4))),
                    ("oldw", t64_get_word(v("t"), v("wi"))),
                    (
                        "neww",
                        app(v("word_set"), constr(0, vec![v("oldw"), v("ln"), v("nv")])),
                    ),
                ],
                t64_set_word(v("t"), v("wi"), v("neww")),
            ),
        ),
    )
}

fn t2048_get_byte_fn() -> Uplc {
    // Takes `Constr 0 [t2048, off]` (off in 0..8191)
    lam(
        "p2g",
        case_c(
            v("p2g"),
            &["t2", "off"],
            let_many(
                &[
                    ("widx", quot(v("off"), int(4))),
                    ("ln", rem(v("off"), int(4))),
                    ("i3", quot(v("widx"), int(512))),
                    ("r3", rem(v("widx"), int(512))),
                    ("i2", quot(v("r3"), int(64))),
                    ("r2", rem(v("r3"), int(64))),
                    ("b512", t4_get(v("t2"), v("i3"))),
                    ("b64", app(v("t8_get"), constr(0, vec![v("b512"), v("i2")]))),
                    ("w", t64_get_word(v("b64"), v("r2"))),
                ],
                word_get(v("w"), v("ln")),
            ),
        ),
    )
}

fn t2048_set_byte_fn() -> Uplc {
    // Takes `Constr 0 [t2048, off, val]` (off in 0..8191)
    lam(
        "p2s",
        case_c(
            v("p2s"),
            &["t2", "off", "nv"],
            let_many(
                &[
                    ("widx", quot(v("off"), int(4))),
                    ("ln", rem(v("off"), int(4))),
                    ("i3", quot(v("widx"), int(512))),
                    ("r3", rem(v("widx"), int(512))),
                    ("i2", quot(v("r3"), int(64))),
                    ("r2", rem(v("r3"), int(64))),
                    ("b512", t4_get(v("t2"), v("i3"))),
                    ("b64", app(v("t8_get"), constr(0, vec![v("b512"), v("i2")]))),
                    ("oldw", t64_get_word(v("b64"), v("r2"))),
                    (
                        "neww",
                        app(v("word_set"), constr(0, vec![v("oldw"), v("ln"), v("nv")])),
                    ),
                    ("nb64", t64_set_word(v("b64"), v("r2"), v("neww"))),
                    (
                        "nb512",
                        app(v("t8_set"), constr(0, vec![v("b512"), v("i2"), v("nb64")])),
                    ),
                ],
                t4_set(v("t2"), v("i3"), v("nb512")),
            ),
        ),
    )
}

// =========================================================================
// Pure UPLC CPU Helpers: ALU, CB Rotates/Shifts, DAA, Bus Read/Write, OAM DMA
// =========================================================================

fn alu_exec_fn() -> Uplc {
    // Input packed int: `op * 16_777_216 + a * 65536 + f * 256 + v`
    // Output packed int: `new_a * 256 + new_f`
    lam(
        "pkt",
        let_many(
            &[
                ("op", quot(v("pkt"), int(16_777_216))),
                ("r0", rem(v("pkt"), int(16_777_216))),
                ("aa", quot(v("r0"), int(65536))),
                ("r1", rem(v("r0"), int(65536))),
                ("ff", quot(v("r1"), int(256))),
                ("vv", rem(v("r1"), int(256))),
                ("cin", rem(quot(v("ff"), int(16)), int(2))),
                ("alo", rem(v("aa"), int(16))),
                ("vlo", rem(v("vv"), int(16))),
            ],
            switch_int(v("op"), 0, 7, &|op| match op {
                0 => {
                    // ADD A, v
                    let_(
                        "raw",
                        add(v("aa"), v("vv")),
                        let_many(
                            &[
                                ("res", rem(v("raw"), int(256))),
                                (
                                    "nf",
                                    add(
                                        add(
                                            if_(eq(v("res"), int(0)), int(128), int(0)),
                                            if_(le(int(16), add(v("alo"), v("vlo"))), int(32), int(0)),
                                        ),
                                        if_(le(int(256), v("raw")), int(16), int(0)),
                                    ),
                                ),
                            ],
                            add(mul(v("res"), int(256)), v("nf")),
                        ),
                    )
                }
                1 => {
                    // ADC A, v
                    let_(
                        "raw",
                        add(add(v("aa"), v("vv")), v("cin")),
                        let_many(
                            &[
                                ("res", rem(v("raw"), int(256))),
                                (
                                    "nf",
                                    add(
                                        add(
                                            if_(eq(v("res"), int(0)), int(128), int(0)),
                                            if_(
                                                le(int(16), add(add(v("alo"), v("vlo")), v("cin"))),
                                                int(32),
                                                int(0),
                                            ),
                                        ),
                                        if_(le(int(256), v("raw")), int(16), int(0)),
                                    ),
                                ),
                            ],
                            add(mul(v("res"), int(256)), v("nf")),
                        ),
                    )
                }
                2 | 7 => {
                    // SUB (op=2) / CP (op=7)
                    let_many(
                        &[
                            ("res", rem(add(sub(v("aa"), v("vv")), int(256)), int(256))),
                            (
                                "nf",
                                add(
                                    add(int(64), if_(eq(v("res"), int(0)), int(128), int(0))),
                                    add(
                                        if_(lt(v("alo"), v("vlo")), int(32), int(0)),
                                        if_(lt(v("aa"), v("vv")), int(16), int(0)),
                                    ),
                                ),
                            ),
                        ],
                        add(
                            mul(if op == 7 { v("aa") } else { v("res") }, int(256)),
                            v("nf"),
                        ),
                    )
                }
                3 => {
                    // SBC A, v
                    let_many(
                        &[
                            ("rhs", add(v("vv"), v("cin"))),
                            ("rhslo", add(v("vlo"), v("cin"))),
                            (
                                "res",
                                rem(add(sub(v("aa"), v("rhs")), int(512)), int(256)),
                            ),
                            (
                                "nf",
                                add(
                                    add(int(64), if_(eq(v("res"), int(0)), int(128), int(0))),
                                    add(
                                        if_(lt(v("alo"), v("rhslo")), int(32), int(0)),
                                        if_(lt(v("aa"), v("rhs")), int(16), int(0)),
                                    ),
                                ),
                            ),
                        ],
                        add(mul(v("res"), int(256)), v("nf")),
                    )
                }
                4 => {
                    // AND A, v
                    let_(
                        "res",
                        call_and8(v("aa"), v("vv")),
                        add(
                            mul(v("res"), int(256)),
                            add(int(32), if_(eq(v("res"), int(0)), int(128), int(0))),
                        ),
                    )
                }
                5 => {
                    // XOR A, v
                    let_(
                        "res",
                        call_xor8(v("aa"), v("vv")),
                        add(
                            mul(v("res"), int(256)),
                            if_(eq(v("res"), int(0)), int(128), int(0)),
                        ),
                    )
                }
                6 => {
                    // OR A, v
                    let_(
                        "res",
                        call_or8(v("aa"), v("vv")),
                        add(
                            mul(v("res"), int(256)),
                            if_(eq(v("res"), int(0)), int(128), int(0)),
                        ),
                    )
                }
                _ => unreachable!(),
            }),
        ),
    )
}

fn cb_rot_shift_fn() -> Uplc {
    // Input packed int: `op * 65536 + f * 256 + v`
    // Output packed int: `new_v * 256 + new_f`
    lam(
        "pkt",
        let_many(
            &[
                ("op", quot(v("pkt"), int(65536))),
                ("r", rem(v("pkt"), int(65536))),
                ("ff", quot(v("r"), int(256))),
                ("vv", rem(v("r"), int(256))),
                ("cin", rem(quot(v("ff"), int(16)), int(2))),
                ("b7", quot(v("vv"), int(128))),
                ("b0", rem(v("vv"), int(2))),
            ],
            let_(
                "out_vc",
                switch_int(v("op"), 0, 7, &|op| match op {
                    0 => {
                        // RLC: res = ((v*2 + b7) % 256), cout = b7
                        add(
                            mul(rem(add(mul(v("vv"), int(2)), v("b7")), int(256)), int(2)),
                            v("b7"),
                        )
                    }
                    1 => {
                        // RRC: res = (v/2 + b0*128), cout = b0
                        add(
                            mul(add(quot(v("vv"), int(2)), mul(v("b0"), int(128))), int(2)),
                            v("b0"),
                        )
                    }
                    2 => {
                        // RL: res = ((v*2 + cin) % 256), cout = b7
                        add(
                            mul(rem(add(mul(v("vv"), int(2)), v("cin")), int(256)), int(2)),
                            v("b7"),
                        )
                    }
                    3 => {
                        // RR: res = (v/2 + cin*128), cout = b0
                        add(
                            mul(add(quot(v("vv"), int(2)), mul(v("cin"), int(128))), int(2)),
                            v("b0"),
                        )
                    }
                    4 => {
                        // SLA: res = ((v*2) % 256), cout = b7
                        add(mul(rem(mul(v("vv"), int(2)), int(256)), int(2)), v("b7"))
                    }
                    5 => {
                        // SRA: res = (v/2 + b7*128), cout = b0
                        add(
                            mul(add(quot(v("vv"), int(2)), mul(v("b7"), int(128))), int(2)),
                            v("b0"),
                        )
                    }
                    6 => {
                        // SWAP: res = (v%16)*16 + v/16, cout = 0
                        mul(
                            add(mul(rem(v("vv"), int(16)), int(16)), quot(v("vv"), int(16))),
                            int(2),
                        )
                    }
                    7 => {
                        // SRL: res = v/2, cout = b0
                        add(mul(quot(v("vv"), int(2)), int(2)), v("b0"))
                    }
                    _ => unreachable!(),
                }),
                let_many(
                    &[
                        ("nv", quot(v("out_vc"), int(2))),
                        ("co", rem(v("out_vc"), int(2))),
                        (
                            "nf",
                            add(
                                if_(eq(v("nv"), int(0)), int(128), int(0)),
                                mul(v("co"), int(16)),
                            ),
                        ),
                    ],
                    add(mul(v("nv"), int(256)), v("nf")),
                ),
            ),
        ),
    )
}

fn daa_exec_fn() -> Uplc {
    // Input packed int: `a * 256 + f`, output `new_a * 256 + new_f`.
    lam(
        "pkt",
        let_many(
            &[
                ("aa", quot(v("pkt"), int(256))),
                ("ff", rem(v("pkt"), int(256))),
                ("nf", rem(quot(v("ff"), int(64)), int(2))),
                ("hf", rem(quot(v("ff"), int(32)), int(2))),
                ("cf", rem(quot(v("ff"), int(16)), int(2))),
            ],
            let_(
                "ac",
                if_(
                    eq(v("nf"), int(0)),
                    let_many(
                        &[
                            (
                                "c1",
                                if_(
                                    eq(v("cf"), int(1)),
                                    int(1),
                                    if_(lt(int(0x99), v("aa")), int(1), int(0)),
                                ),
                            ),
                            (
                                "h1",
                                if_(
                                    eq(v("hf"), int(1)),
                                    int(1),
                                    if_(lt(int(9), rem(v("aa"), int(16))), int(1), int(0)),
                                ),
                            ),
                            (
                                "na",
                                rem(
                                    add(
                                        v("aa"),
                                        add(mul(v("c1"), int(0x60)), mul(v("h1"), int(0x06))),
                                    ),
                                    int(256),
                                ),
                            ),
                        ],
                        add(mul(v("na"), int(2)), v("c1")),
                    ),
                    let_many(
                        &[
                            (
                                "adj",
                                add(mul(v("cf"), int(0x60)), mul(v("hf"), int(0x06))),
                            ),
                            ("na", rem(add(sub(v("aa"), v("adj")), int(256)), int(256))),
                        ],
                        add(mul(v("na"), int(2)), v("cf")),
                    ),
                ),
                let_many(
                    &[
                        ("na", quot(v("ac"), int(2))),
                        ("cout", rem(v("ac"), int(2))),
                        (
                            "outf",
                            add(
                                add(
                                    if_(eq(v("na"), int(0)), int(128), int(0)),
                                    mul(v("nf"), int(64)),
                                ),
                                mul(v("cout"), int(16)),
                            ),
                        ),
                    ],
                    add(mul(v("na"), int(256)), v("outf")),
                ),
            ),
        ),
    )
}

fn mem_read_fn() -> Uplc {
    // Takes `Constr 0 [mem, div_ly, addr]` -> byte 0..255
    lam(
        "mrp",
        case_c(
            v("mrp"),
            &["mem", "div_ly", "addr"],
            if_(
                lt(v("addr"), int(0x8000)),
                if_(
                    lt(v("addr"), v("rom_len")),
                    idx_bs(v("rom"), v("addr")),
                    int(0x00),
                ),
                case_c(
                    v("mem"),
                    &["mvram", "mwram", "moam", "mio", "mser"],
                    if_(
                        lt(v("addr"), int(0xA000)),
                        app(v("t2048_get"), constr(0, vec![v("mvram"), sub(v("addr"), int(0x8000))])),
                        if_(
                            lt(v("addr"), int(0xC000)),
                            int(0xFF),
                            if_(
                                lt(v("addr"), int(0xFE00)),
                                app(
                                    v("t2048_get"),
                                    constr(
                                        0,
                                        vec![v("mwram"), rem(sub(v("addr"), int(0xC000)), int(0x2000))],
                                    ),
                                ),
                                if_(
                                    lt(v("addr"), int(0xFF00)),
                                    if_(
                                        lt(v("addr"), int(0xFEA0)),
                                        app(
                                            v("t64_get"),
                                            constr(0, vec![v("moam"), sub(v("addr"), int(0xFE00))]),
                                        ),
                                        int(0xFF),
                                    ),
                                    let_(
                                        "off",
                                        sub(v("addr"), int(0xFF00)),
                                        if_(
                                            eq(v("off"), int(0)),
                                            // P1/JOYP: active-low bits
                                            let_(
                                                "p1",
                                                app(v("t64_get"), constr(0, vec![v("mio"), int(0)])),
                                                let_many(
                                                    &[
                                                        ("sel_d", eq(rem(quot(v("p1"), int(16)), int(2)), int(0))),
                                                        ("sel_b", eq(rem(quot(v("p1"), int(32)), int(2)), int(0))),
                                                        (
                                                            "pressed",
                                                            call_or8(
                                                                if_(v("sel_d"), rem(v("joypad"), int(16)), int(0)),
                                                                if_(v("sel_b"), quot(v("joypad"), int(16)), int(0)),
                                                            ),
                                                        ),
                                                        ("nib", sub(int(15), v("pressed"))),
                                                    ],
                                                    add(
                                                        int(0xC0),
                                                        add(
                                                            mul(rem(quot(v("p1"), int(16)), int(4)), int(16)),
                                                            v("nib"),
                                                        ),
                                                    ),
                                                ),
                                            ),
                                            if_(
                                                eq(v("off"), int(4)),
                                                quot(v("div_ly"), int(256)),
                                                if_(
                                                    eq(v("off"), int(0x44)),
                                                    rem(v("div_ly"), int(256)),
                                                    app(v("t64_get"), constr(0, vec![v("mio"), v("off")])),
                                                ),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}

fn oam_dma_fn() -> Uplc {
    // Takes `Constr 0 [mem, src_base, io']` -> updated `oam` via tight Z1 loop over 0..159
    lam(
        "dp",
        case_c(
            v("dp"),
            &["mem", "sbase", "ooam"],
            z_loop(
                "dloop",
                &["di", "coam"],
                if_(
                    lt(v("di"), int(160)),
                    let_many(
                        &[
                            (
                                "bv",
                                app(
                                    v("mem_read"),
                                    constr(0, vec![v("mem"), int(0), add(v("sbase"), v("di"))]),
                                ),
                            ),
                            (
                                "noam",
                                app(v("t64_set"), constr(0, vec![v("coam"), v("di"), v("bv")])),
                            ),
                        ],
                        apps(v("dloop"), &[add(v("di"), int(1)), v("noam")]),
                    ),
                    v("coam"),
                ),
                &[int(0), v("ooam")],
            ),
        ),
    )
}

fn mem_write_fn() -> Uplc {
    // Takes `Constr 0 [mem, addr, val]` -> updated `Mem`
    lam(
        "mwp",
        case_c(
            v("mwp"),
            &["mem", "addr", "val"],
            if_(
                lt(v("addr"), int(0x8000)),
                v("mem"),
                case_c(
                    v("mem"),
                    &["mvram", "mwram", "moam", "mio", "mser"],
                    if_(
                        lt(v("addr"), int(0xA000)),
                        constr(
                            0,
                            vec![
                                app(
                                    v("t2048_set"),
                                    constr(0, vec![v("mvram"), sub(v("addr"), int(0x8000)), v("val")]),
                                ),
                                v("mwram"),
                                v("moam"),
                                v("mio"),
                                v("mser"),
                            ],
                        ),
                        if_(
                            lt(v("addr"), int(0xC000)),
                            v("mem"),
                            if_(
                                lt(v("addr"), int(0xFE00)),
                                constr(
                                    0,
                                    vec![
                                        v("mvram"),
                                        app(
                                            v("t2048_set"),
                                            constr(
                                                0,
                                                vec![
                                                    v("mwram"),
                                                    rem(sub(v("addr"), int(0xC000)), int(0x2000)),
                                                    v("val"),
                                                ],
                                            ),
                                        ),
                                        v("moam"),
                                        v("mio"),
                                        v("mser"),
                                    ],
                                ),
                                if_(
                                    lt(v("addr"), int(0xFF00)),
                                    if_(
                                        lt(v("addr"), int(0xFEA0)),
                                        constr(
                                            0,
                                            vec![
                                                v("mvram"),
                                                v("mwram"),
                                                app(
                                                    v("t64_set"),
                                                    constr(
                                                        0,
                                                        vec![
                                                            v("moam"),
                                                            sub(v("addr"), int(0xFE00)),
                                                            v("val"),
                                                        ],
                                                    ),
                                                ),
                                                v("mio"),
                                                v("mser"),
                                            ],
                                        ),
                                        v("mem"),
                                    ),
                                    let_(
                                        "off",
                                        sub(v("addr"), int(0xFF00)),
                                        if_(
                                            eq(v("off"), int(2)),
                                            if_(
                                                le(int(128), v("val")),
                                                let_many(
                                                    &[
                                                        (
                                                            "sb",
                                                            app(
                                                                v("t64_get"),
                                                                constr(0, vec![v("mio"), int(1)]),
                                                            ),
                                                        ),
                                                        (
                                                            "nio",
                                                            app(
                                                                v("t64_set"),
                                                                constr(
                                                                    0,
                                                                    vec![
                                                                        v("mio"),
                                                                        int(2),
                                                                        sub(v("val"), int(128)),
                                                                    ],
                                                                ),
                                                            ),
                                                        ),
                                                        (
                                                            "nser",
                                                            app_bs(
                                                                v("mser"),
                                                                cons_bs(v("sb"), bytes(vec![])),
                                                            ),
                                                        ),
                                                    ],
                                                    constr(
                                                        0,
                                                        vec![
                                                            v("mvram"),
                                                            v("mwram"),
                                                            v("moam"),
                                                            v("nio"),
                                                            v("nser"),
                                                        ],
                                                    ),
                                                ),
                                                constr(
                                                    0,
                                                    vec![
                                                        v("mvram"),
                                                        v("mwram"),
                                                        v("moam"),
                                                        app(
                                                            v("t64_set"),
                                                            constr(0, vec![v("mio"), int(2), v("val")]),
                                                        ),
                                                        v("mser"),
                                                    ],
                                                ),
                                            ),
                                            if_(
                                                eq(v("off"), int(0x46)),
                                                let_many(
                                                    &[
                                                        (
                                                            "nio",
                                                            app(
                                                                v("t64_set"),
                                                                constr(
                                                                    0,
                                                                    vec![v("mio"), int(0x46), v("val")],
                                                                ),
                                                            ),
                                                        ),
                                                        (
                                                            "noam",
                                                            app(
                                                                v("oam_dma"),
                                                                constr(
                                                                    0,
                                                                    vec![
                                                                        v("mem"),
                                                                        mul(
                                                                            rem(v("val"), int(240)),
                                                                            int(256),
                                                                        ),
                                                                        v("moam"),
                                                                    ],
                                                                ),
                                                            ),
                                                        ),
                                                    ],
                                                    constr(
                                                        0,
                                                        vec![
                                                            v("mvram"),
                                                            v("mwram"),
                                                            v("noam"),
                                                            v("nio"),
                                                            v("mser"),
                                                        ],
                                                    ),
                                                ),
                                                constr(
                                                    0,
                                                    vec![
                                                        v("mvram"),
                                                        v("mwram"),
                                                        v("moam"),
                                                        app(
                                                            v("t64_set"),
                                                            constr(0, vec![v("mio"), v("off"), v("val")]),
                                                        ),
                                                        v("mser"),
                                                    ],
                                                ),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}

// =========================================================================
// Pure UPLC 160x144 DMG PPU Renderer (Background + Window + up to 10 OAM Sprites/line)
// =========================================================================

fn apply_pal(pal: Uplc, col: Uplc) -> Uplc {
    rem(quot(pal, idx_bs(v("pow4_bs"), col)), int(4))
}

fn tile_pixel_at(vram: Uplc, tile_base: Uplc, tile_id: Uplc, tx: Uplc, ty: Uplc) -> Uplc {
    // Returns raw 2bpp color index (0..3) using unsigned (0x8000) or signed (0x8800) base.
    let_many(
        &[
            ("idx_off", if_(eq(tile_base, int(0)), mul(tile_id.clone(), int(16)), mul(if_(lt(tile_id.clone(), int(128)), add(tile_id.clone(), int(256)), tile_id), int(16)))),
            ("row_off", add(v("idx_off"), mul(ty, int(2)))),
            ("lo_b", app(v("t2048_get"), constr(0, vec![vram.clone(), v("row_off")]))),
            ("hi_b", app(v("t2048_get"), constr(0, vec![vram, add(v("row_off"), int(1))]))),
            ("mask", idx_bs(v("pow2_bs"), sub(int(7), tx))),
            ("b0", rem(quot(v("lo_b"), v("mask")), int(2))),
            ("b1", rem(quot(v("hi_b"), v("mask")), int(2))),
        ],
        add(mul(v("b1"), int(2)), v("b0")),
    )
}

fn render_frame_fn() -> Uplc {
    // Takes `Constr 0 [vram, oam, io]` -> 5,760-byte packed 2bpp framebuffer
    lam(
        "rfp",
        case_c(
            v("rfp"),
            &["vram", "oam", "io"],
            let_many(
                &[
                    ("lcdc", app(v("t64_get"), constr(0, vec![v("io"), int(0x40)]))),
                    ("scy", app(v("t64_get"), constr(0, vec![v("io"), int(0x42)]))),
                    ("scx", app(v("t64_get"), constr(0, vec![v("io"), int(0x43)]))),
                    ("bgp", app(v("t64_get"), constr(0, vec![v("io"), int(0x47)]))),
                    ("obp0", app(v("t64_get"), constr(0, vec![v("io"), int(0x48)]))),
                    ("obp1", app(v("t64_get"), constr(0, vec![v("io"), int(0x49)]))),
                    ("wy", app(v("t64_get"), constr(0, vec![v("io"), int(0x4A)]))),
                    ("wx", app(v("t64_get"), constr(0, vec![v("io"), int(0x4B)]))),
                ],
                if_(
                    lt(v("lcdc"), int(128)),
                    bytes(vec![0u8; GB_FRAMEBUFFER_BYTES]),
                    let_many(
                        &[
                            ("bg_en", eq(rem(v("lcdc"), int(2)), int(1))),
                            ("obj_en", eq(rem(quot(v("lcdc"), int(2)), int(2)), int(1))),
                            ("obj_h", if_(eq(rem(quot(v("lcdc"), int(4)), int(2)), int(1)), int(16), int(8))),
                            ("bg_map", if_(eq(rem(quot(v("lcdc"), int(8)), int(2)), int(1)), int(0x1C00), int(0x1800))),
                            ("tile_u", if_(eq(rem(quot(v("lcdc"), int(16)), int(2)), int(1)), int(0), int(1))),
                            ("win_en", eq(rem(quot(v("lcdc"), int(32)), int(2)), int(1))),
                            ("win_map", if_(eq(rem(quot(v("lcdc"), int(64)), int(2)), int(1)), int(0x1C00), int(0x1800))),
                            ("wx_s", sub(v("wx"), int(7))),
                        ],
                        let_(
                            "render_chunk",
                            lam(
                                "rcp",
                                case_c(
                                    v("rcp"),
                                    &["ystart", "ycount"],
                                    z_loop(
                                        "yloop",
                                        &["yy", "rem_rows", "fb_acc"],
                                        if_(
                                            le(v("rem_rows"), int(0)),
                                            v("fb_acc"),
                                            let_(
                                                "row_sprites",
                                                if_(
                                                    v("obj_en"),
                                                    z_loop(
                                                        "oamscan",
                                                        &["oi", "cnt", "lst"],
                                                        if_(
                                                            le(int(40), v("oi")),
                                                            v("lst"),
                                                            if_(
                                                                le(int(10), v("cnt")),
                                                                v("lst"),
                                                                let_(
                                                                    "ow",
                                                                    t64_get_word(v("oam"), v("oi")),
                                                                    let_(
                                                                        "sy",
                                                                        sub(rem(v("ow"), int(256)), int(16)),
                                                                        if_(
                                                                            le(v("sy"), v("yy")),
                                                                            if_(
                                                                                lt(v("yy"), add(v("sy"), v("obj_h"))),
                                                                                apps(
                                                                                    v("oamscan"),
                                                                                    &[
                                                                                        add(v("oi"), int(1)),
                                                                                        add(v("cnt"), int(1)),
                                                                                        constr(1, vec![v("ow"), v("lst")]),
                                                                                    ],
                                                                                ),
                                                                                apps(
                                                                                    v("oamscan"),
                                                                                    &[add(v("oi"), int(1)), v("cnt"), v("lst")],
                                                                                ),
                                                                            ),
                                                                            apps(
                                                                                v("oamscan"),
                                                                                &[add(v("oi"), int(1)), v("cnt"), v("lst")],
                                                                            ),
                                                                        ),
                                                                    ),
                                                                ),
                                                            ),
                                                        ),
                                                        &[int(0), int(0), constr(0, vec![])],
                                                    ),
                                                    constr(0, vec![]),
                                                ),
                                                let_(
                                                    "line_bs",
                                                    z_loop(
                                                        "xloop",
                                                        &["xx", "byte_acc", "line_acc"],
                                                        if_(
                                                            lt(v("xx"), int(0)),
                                                            v("line_acc"),
                                                            let_many(
                                                                &[
                                                                    (
                                                                        "in_win",
                                                                        if_(
                                                                            v("win_en"),
                                                                            if_(
                                                                                le(v("wy"), v("yy")),
                                                                                le(v("wx_s"), v("xx")),
                                                                                Uplc::Bool(false),
                                                                            ),
                                                                            Uplc::Bool(false),
                                                                        ),
                                                                    ),
                                                                    (
                                                                        "bg_col",
                                                                        if_(
                                                                            v("bg_en"),
                                                                            let_many(
                                                                                &[
                                                                                    (
                                                                                        "px",
                                                                                        if_(
                                                                                            v("in_win"),
                                                                                            sub(v("xx"), v("wx_s")),
                                                                                            rem(add(v("xx"), v("scx")), int(256)),
                                                                                        ),
                                                                                    ),
                                                                                    (
                                                                                        "py",
                                                                                        if_(
                                                                                            v("in_win"),
                                                                                            sub(v("yy"), v("wy")),
                                                                                            rem(add(v("yy"), v("scy")), int(256)),
                                                                                        ),
                                                                                    ),
                                                                                    (
                                                                                        "map_base",
                                                                                        if_(v("in_win"), v("win_map"), v("bg_map")),
                                                                                    ),
                                                                                    (
                                                                                        "tid",
                                                                                        app(
                                                                                            v("t2048_get"),
                                                                                            constr(
                                                                                                0,
                                                                                                vec![
                                                                                                    v("vram"),
                                                                                                    add(
                                                                                                        v("map_base"),
                                                                                                        add(
                                                                                                            mul(quot(v("py"), int(8)), int(32)),
                                                                                                            quot(v("px"), int(8)),
                                                                                                        ),
                                                                                                    ),
                                                                                                ],
                                                                                            ),
                                                                                        ),
                                                                                    ),
                                                                                ],
                                                                                tile_pixel_at(
                                                                                    v("vram"),
                                                                                    v("tile_u"),
                                                                                    v("tid"),
                                                                                    rem(v("px"), int(8)),
                                                                                    rem(v("py"), int(8)),
                                                                                ),
                                                                            ),
                                                                            int(0),
                                                                        ),
                                                                    ),
                                                                    ("bg_shade", apply_pal(v("bgp"), v("bg_col"))),
                                                                    (
                                                                        "px_shade",
                                                                        z_loop(
                                                                            "sloop",
                                                                            &["node", "cur_sh"],
                                                                            Uplc::Case(
                                                                                Box::new(v("node")),
                                                                                vec![
                                                                                    v("cur_sh"),
                                                                                    lams(
                                                                                        &["ow", "nxt"],
                                                                                        let_many(
                                                                                            &[
                                                                                                ("sy", sub(rem(v("ow"), int(256)), int(16))),
                                                                                                ("sx", sub(rem(quot(v("ow"), int(256)), int(256)), int(8))),
                                                                                            ],
                                                                                            if_(
                                                                                                le(v("sx"), v("xx")),
                                                                                                if_(
                                                                                                    lt(v("xx"), add(v("sx"), int(8))),
                                                                                                    let_many(
                                                                                                        &[
                                                                                                            ("st", rem(quot(v("ow"), int(65536)), int(256))),
                                                                                                            ("sa", quot(v("ow"), int(16_777_216))),
                                                                                                            ("yflip", eq(rem(quot(v("sa"), int(64)), int(2)), int(1))),
                                                                                                            ("xflip", eq(rem(quot(v("sa"), int(32)), int(2)), int(1))),
                                                                                                            ("prio", eq(quot(v("sa"), int(128)), int(1))),
                                                                                                            ("pal", if_(eq(rem(quot(v("sa"), int(16)), int(2)), int(1)), v("obp1"), v("obp0"))),
                                                                                                            ("spy_raw", sub(v("yy"), v("sy"))),
                                                                                                            ("spy", if_(v("yflip"), sub(sub(v("obj_h"), int(1)), v("spy_raw")), v("spy_raw"))),
                                                                                                            ("spx_raw", sub(v("xx"), v("sx"))),
                                                                                                            ("spx", if_(v("xflip"), sub(int(7), v("spx_raw")), v("spx_raw"))),
                                                                                                            ("st_use", if_(eq(v("obj_h"), int(16)), if_(le(int(8), v("spy")), add(sub(v("st"), rem(v("st"), int(2))), int(1)), sub(v("st"), rem(v("st"), int(2)))), v("st"))),
                                                                                                            ("scol", tile_pixel_at(v("vram"), int(0), v("st_use"), v("spx"), rem(v("spy"), int(8)))),
                                                                                                            (
                                                                                                                "nsh",
                                                                                                                if_(
                                                                                                                    eq(v("scol"), int(0)),
                                                                                                                    v("cur_sh"),
                                                                                                                    if_(
                                                                                                                        v("prio"),
                                                                                                                        if_(eq(v("bg_col"), int(0)), apply_pal(v("pal"), v("scol")), v("cur_sh")),
                                                                                                                        apply_pal(v("pal"), v("scol")),
                                                                                                                    ),
                                                                                                                ),
                                                                                                            ),
                                                                                                        ],
                                                                                                        apps(v("sloop"), &[v("nxt"), v("nsh")]),
                                                                                                    ),
                                                                                                    apps(v("sloop"), &[v("nxt"), v("cur_sh")]),
                                                                                                ),
                                                                                                apps(v("sloop"), &[v("nxt"), v("cur_sh")]),
                                                                                            ),
                                                                                        ),
                                                                                    ),
                                                                                ],
                                                                            ),
                                                                            &[v("row_sprites"), v("bg_shade")],
                                                                        ),
                                                                    ),
                                                                    ("lane", rem(v("xx"), int(4))),
                                                                    (
                                                                        "nbyte",
                                                                        add(
                                                                            v("byte_acc"),
                                                                            mul(v("px_shade"), idx_bs(v("pow4_bs"), sub(int(3), v("lane")))),
                                                                        ),
                                                                    ),
                                                                ],
                                                                if_(
                                                                    eq(v("lane"), int(0)),
                                                                    apps(
                                                                        v("xloop"),
                                                                        &[
                                                                            sub(v("xx"), int(1)),
                                                                            int(0),
                                                                            cons_bs(v("nbyte"), v("line_acc")),
                                                                        ],
                                                                    ),
                                                                    apps(
                                                                        v("xloop"),
                                                                        &[sub(v("xx"), int(1)), v("nbyte"), v("line_acc")],
                                                                    ),
                                                                ),
                                                            ),
                                                        ),
                                                        &[int(159), int(0), bytes(vec![])],
                                                    ),
                                                    apps(
                                                        v("yloop"),
                                                        &[
                                                            sub(v("yy"), int(1)),
                                                            sub(v("rem_rows"), int(1)),
                                                            app_bs(v("line_bs"), v("fb_acc")),
                                                        ],
                                                    ),
                                                ),
                                            ),
                                        ),
                                        &[sub(add(v("ystart"), v("ycount")), int(1)), v("ycount"), bytes(vec![])],
                                    ),
                                ),
                            ),
                            // Concatenate 4 chunks of 36 scanlines each (= 144 rows) cleanly.
                            app_bs(
                                app(v("render_chunk"), constr(0, vec![int(0), int(36)])),
                                app_bs(
                                    app(v("render_chunk"), constr(0, vec![int(36), int(36)])),
                                    app_bs(
                                        app(v("render_chunk"), constr(0, vec![int(72), int(36)])),
                                        app(v("render_chunk"), constr(0, vec![int(108), int(36)])),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}

// =========================================================================
// Main Pure UPLC Game Boy Builder (`build_gameboy_uplc`)
// =========================================================================

pub fn build_gameboy_uplc(rom: &[u8], frames: u32, joypad: u8, render: bool) -> Uplc {
    // Trim trailing zeroes only beyond minimum ROM area if huge, keep exact up to 32768
    let max_rom = rom.len().min(32768);
    let mut trimmed_end = max_rom;
    while trimmed_end > 0 && rom[trimmed_end - 1] == 0 {
        trimmed_end -= 1;
    }
    let rom_const = rom[..trimmed_end].to_vec();
    let rom_len = rom_const.len() as i64;
    let target_cycles = (frames.max(1) as i64) * (GB_FRAME_CYCLES as i64);

    let z8 = constr(0, vec![int(0); 8]);
    let z64 = constr(0, vec![v("z8"); 8]);
    let z512 = constr(0, vec![v("z64"); 8]);
    let z2048 = constr(0, vec![v("z512"); 4]);

    // Register 8-way read helper inside cpu_loop (0=B,1=C,2=D,3=E,4=H,5=L,6=(HL),7=A)
    let get_r8 = |idx: Uplc| {
        switch_int(idx, 0, 7, &|k| match k {
            0 => v("b"),
            1 => v("c"),
            2 => v("d"),
            3 => v("e"),
            4 => v("h"),
            5 => v("l"),
            6 => app(
                v("mem_read"),
                constr(
                    0,
                    vec![v("mem"), v("div_ly"), add(mul(v("h"), int(256)), v("l"))],
                ),
            ),
            7 => v("a"),
            _ => unreachable!(),
        })
    };

    // Helpers for continuing cpu_loop with VBlank / frame wrap updates
    let cont_full = |a: Uplc,
                     f: Uplc,
                     b: Uplc,
                     c: Uplc,
                     d: Uplc,
                     e: Uplc,
                     h: Uplc,
                     l: Uplc,
                     sp: Uplc,
                     pc: Uplc,
                     ctrl: Uplc,
                     cyc: Uplc,
                     mem: Uplc| {
        let_(
            "mc_fcyc",
            add(v("frame_cyc"), cyc.clone()),
            let_(
                "mc_mem2",
                if_(
                    lt(v("frame_cyc"), int(65664)),
                    if_(
                        le(int(65664), v("mc_fcyc")),
                        case_c(
                            mem.clone(),
                            &["mv", "mw", "mo", "mi", "ms"],
                            let_(
                                "old_if",
                                app(v("t64_get"), constr(0, vec![v("mi"), int(0x0F)])),
                                let_(
                                    "nif",
                                    call_or8(v("old_if"), int(1)),
                                    constr(
                                        0,
                                        vec![
                                            v("mv"),
                                            v("mw"),
                                            v("mo"),
                                            app(v("t64_set"), constr(0, vec![v("mi"), int(0x0F), v("nif")])),
                                            v("ms"),
                                        ],
                                    ),
                                ),
                            ),
                        ),
                        mem.clone(),
                    ),
                    mem,
                ),
                apps(
                    v("cpu"),
                    &[
                        a,
                        f,
                        b,
                        c,
                        d,
                        e,
                        h,
                        l,
                        sp,
                        pc,
                        ctrl,
                        if_(
                            le(int(70224), v("mc_fcyc")),
                            sub(v("mc_fcyc"), int(70224)),
                            v("mc_fcyc"),
                        ),
                        add(v("total_cyc"), cyc),
                        v("mc_mem2"),
                    ],
                ),
            ),
        )
    };

    // Promote EI delay after an ordinary opcode:
    // ctrl bits: bit0=halt, bit1=ime, bit2=ei_delay -> if ctrl >= 2 { 2 } else { 0 }
    let norm_ctrl = || if_(lt(int(1), v("ctrl")), int(2), int(0));
    let halt_ctrl = || if_(lt(int(1), v("ctrl")), int(3), int(1));

    // Read/write 8-bit register `idx` (0..7) and advance CPU state
    let write_r8_and_step = |idx: Uplc, val: Uplc, nf: Uplc, npc: Uplc, cyc: Uplc| {
        let nc = norm_ctrl();
        switch_int(idx, 0, 7, &|k| match k {
            0 => cont_full(v("a"), nf.clone(), val.clone(), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            1 => cont_full(v("a"), nf.clone(), v("b"), val.clone(), v("d"), v("e"), v("h"), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            2 => cont_full(v("a"), nf.clone(), v("b"), v("c"), val.clone(), v("e"), v("h"), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            3 => cont_full(v("a"), nf.clone(), v("b"), v("c"), v("d"), val.clone(), v("h"), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            4 => cont_full(v("a"), nf.clone(), v("b"), v("c"), v("d"), v("e"), val.clone(), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            5 => cont_full(v("a"), nf.clone(), v("b"), v("c"), v("d"), v("e"), v("h"), val.clone(), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            6 => cont_full(
                v("a"),
                nf.clone(),
                v("b"),
                v("c"),
                v("d"),
                v("e"),
                v("h"),
                v("l"),
                v("sp"),
                npc.clone(),
                nc.clone(),
                cyc.clone(),
                app(
                    v("mem_write"),
                    constr(
                        0,
                        vec![v("mem"), add(mul(v("h"), int(256)), v("l")), val.clone()],
                    ),
                ),
            ),
            7 => cont_full(val.clone(), nf.clone(), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), npc.clone(), nc.clone(), cyc.clone(), v("mem")),
            _ => unreachable!(),
        })
    };

    // Helper expressions for bus read relative to PC / SP
    let rd = |addr: Uplc| app(v("mem_read"), constr(0, vec![v("mem"), v("div_ly"), addr]));
    let rd16 = |addr: Uplc| {
        let_(
            "r16a",
            addr,
            add(
                app(v("mem_read"), constr(0, vec![v("mem"), v("div_ly"), v("r16a")])),
                mul(
                    app(v("mem_read"), constr(0, vec![v("mem"), v("div_ly"), wrap16(add(v("r16a"), int(1)))])),
                    int(256),
                ),
            ),
        )
    };
    let wr = |m: Uplc, addr: Uplc, val: Uplc| app(v("mem_write"), constr(0, vec![m, addr, val]));
    let wr16 = |m: Uplc, sp_lo: Uplc, hi_byte: Uplc, lo_byte: Uplc| {
        let_many(
            &[
                ("w_splo", sp_lo),
                ("w_m1", app(v("mem_write"), constr(0, vec![m, v("w_splo"), lo_byte]))),
            ],
            app(
                v("mem_write"),
                constr(0, vec![v("w_m1"), wrap16(add(v("w_splo"), int(1))), hi_byte]),
            ),
        )
    };
    let check_cc = |cc: Uplc| {
        switch_int(cc, 0, 3, &|k| match k {
            0 => eq(quot(v("f"), int(128)), int(0)),                // NZ
            1 => eq(quot(v("f"), int(128)), int(1)),                // Z
            2 => eq(rem(quot(v("f"), int(16)), int(2)), int(0)),    // NC
            3 => eq(rem(quot(v("f"), int(16)), int(2)), int(1)),    // C
            _ => unreachable!(),
        })
    };
    let signed_i8 = |u: Uplc| {
        let_("su", u, if_(le(int(128), v("su")), sub(v("su"), int(256)), v("su")))
    };

    let pc1 = wrap16(add(v("pc"), int(1)));
    let pc2 = wrap16(add(v("pc"), int(2)));
    let pc3 = wrap16(add(v("pc"), int(3)));
    let hl_val = add(mul(v("h"), int(256)), v("l"));

    // Group 0 (0x00..0x3F)
    let group0 = switch_int(v("zz"), 0, 7, &|z| match z {
        0 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
            1 => {
                // LD (a16), SP
                let_(
                    "da",
                    rd16(pc1.clone()),
                    cont_full(
                        v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
                        pc3.clone(),
                        norm_ctrl(),
                        int(20),
                        wr16(v("mem"), v("da"), quot(v("sp"), int(256)), rem(v("sp"), int(256))),
                    ),
                )
            }
            2 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc2.clone(), norm_ctrl(), int(4), v("mem")),
            3 => {
                // JR r8
                let_(
                    "rel",
                    signed_i8(rd(pc1.clone())),
                    cont_full(
                        v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
                        wrap16(add(pc2.clone(), v("rel"))),
                        norm_ctrl(),
                        int(12),
                        v("mem"),
                    ),
                )
            }
            4..=7 => {
                // JR cc, r8
                let_(
                    "rel",
                    signed_i8(rd(pc1.clone())),
                    if_(
                        check_cc(int(y - 4)),
                        cont_full(
                            v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
                            wrap16(add(pc2.clone(), v("rel"))),
                            norm_ctrl(),
                            int(12),
                            v("mem"),
                        ),
                        cont_full(
                            v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
                            pc2.clone(),
                            norm_ctrl(),
                            int(8),
                            v("mem"),
                        ),
                    ),
                )
            }
            _ => unreachable!(),
        }),
        1 => {
            // y even: LD rp, d16; y odd: ADD HL, rp
            let get_rp = |rp: i64| match rp {
                0 => add(mul(v("b"), int(256)), v("c")),
                1 => add(mul(v("d"), int(256)), v("e")),
                2 => hl_val.clone(),
                3 => v("sp"),
                _ => unreachable!(),
            };
            switch_int(v("yy"), 0, 7, &|y| {
                let rp = y / 2;
                if y % 2 == 0 {
                    let_(
                        "imm",
                        rd16(pc1.clone()),
                        let_many(
                            &[("ih", quot(v("imm"), int(256))), ("il", rem(v("imm"), int(256)))],
                            match rp {
                                0 => cont_full(v("a"), v("f"), v("ih"), v("il"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
                                1 => cont_full(v("a"), v("f"), v("b"), v("c"), v("ih"), v("il"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
                                2 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("ih"), v("il"), v("sp"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
                                3 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("imm"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
                                _ => unreachable!(),
                            },
                        ),
                    )
                } else {
                    let_many(
                        &[
                            ("cur_hl", hl_val.clone()),
                            ("rhs", get_rp(rp)),
                            ("sum", add(v("cur_hl"), v("rhs"))),
                            ("res16", rem(v("sum"), int(65536))),
                            (
                                "nf",
                                add(
                                    mul(quot(v("f"), int(128)), int(128)),
                                    add(
                                        if_(
                                            le(int(4096), add(rem(v("cur_hl"), int(4096)), rem(v("rhs"), int(4096)))),
                                            int(32),
                                            int(0),
                                        ),
                                        if_(le(int(65536), v("sum")), int(16), int(0)),
                                    ),
                                ),
                            ),
                        ],
                        cont_full(
                            v("a"),
                            v("nf"),
                            v("b"),
                            v("c"),
                            v("d"),
                            v("e"),
                            quot(v("res16"), int(256)),
                            rem(v("res16"), int(256)),
                            v("sp"),
                            pc1.clone(),
                            norm_ctrl(),
                            int(8),
                            v("mem"),
                        ),
                    )
                }
            })
        }
        2 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), wr(v("mem"), add(mul(v("b"), int(256)), v("c")), v("a"))),
            1 => cont_full(rd(add(mul(v("b"), int(256)), v("c"))), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem")),
            2 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), wr(v("mem"), add(mul(v("d"), int(256)), v("e")), v("a"))),
            3 => cont_full(rd(add(mul(v("d"), int(256)), v("e"))), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem")),
            4 | 6 => {
                let step = if y == 4 { 1 } else { 65535 };
                let_(
                    "nhl",
                    wrap16(add(hl_val.clone(), int(step))),
                    cont_full(
                        v("a"), v("f"), v("b"), v("c"), v("d"), v("e"),
                        quot(v("nhl"), int(256)), rem(v("nhl"), int(256)),
                        v("sp"), pc1.clone(), norm_ctrl(), int(8),
                        wr(v("mem"), hl_val.clone(), v("a")),
                    ),
                )
            }
            5 | 7 => {
                let step = if y == 5 { 1 } else { 65535 };
                let_many(
                    &[
                        ("na", rd(hl_val.clone())),
                        ("nhl", wrap16(add(hl_val.clone(), int(step)))),
                    ],
                    cont_full(
                        v("na"), v("f"), v("b"), v("c"), v("d"), v("e"),
                        quot(v("nhl"), int(256)), rem(v("nhl"), int(256)),
                        v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem"),
                    ),
                )
            }
            _ => unreachable!(),
        }),
        3 => switch_int(v("yy"), 0, 7, &|y| {
            let rp = y / 2;
            let delta = if y % 2 == 0 { 1 } else { 65535 };
            match rp {
                0 => let_("nv", wrap16(add(add(mul(v("b"), int(256)), v("c")), int(delta))), cont_full(v("a"), v("f"), quot(v("nv"), int(256)), rem(v("nv"), int(256)), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem"))),
                1 => let_("nv", wrap16(add(add(mul(v("d"), int(256)), v("e")), int(delta))), cont_full(v("a"), v("f"), v("b"), v("c"), quot(v("nv"), int(256)), rem(v("nv"), int(256)), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem"))),
                2 => let_("nv", wrap16(add(hl_val.clone(), int(delta))), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), quot(v("nv"), int(256)), rem(v("nv"), int(256)), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem"))),
                3 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(delta))), pc1.clone(), norm_ctrl(), int(8), v("mem")),
                _ => unreachable!(),
            }
        }),
        4 => {
            // INC r8(yy)
            let_many(
                &[
                    ("oldv", get_r8(v("yy"))),
                    ("res", rem(add(v("oldv"), int(1)), int(256))),
                    (
                        "nf",
                        add(
                            add(
                                if_(eq(v("res"), int(0)), int(128), int(0)),
                                if_(eq(rem(v("oldv"), int(16)), int(15)), int(32), int(0)),
                            ),
                            mul(rem(quot(v("f"), int(16)), int(2)), int(16)),
                        ),
                    ),
                ],
                write_r8_and_step(v("yy"), v("res"), v("nf"), pc1.clone(), if_(eq(v("yy"), int(6)), int(12), int(4))),
            )
        }
        5 => {
            // DEC r8(yy)
            let_many(
                &[
                    ("oldv", get_r8(v("yy"))),
                    ("res", rem(add(v("oldv"), int(255)), int(256))),
                    (
                        "nf",
                        add(
                            add(
                                int(64),
                                if_(eq(v("res"), int(0)), int(128), int(0)),
                            ),
                            add(
                                if_(eq(rem(v("oldv"), int(16)), int(0)), int(32), int(0)),
                                mul(rem(quot(v("f"), int(16)), int(2)), int(16)),
                            ),
                        ),
                    ),
                ],
                write_r8_and_step(v("yy"), v("res"), v("nf"), pc1.clone(), if_(eq(v("yy"), int(6)), int(12), int(4))),
            )
        }
        6 => {
            // LD r8(yy), d8
            let_(
                "d8",
                rd(pc1.clone()),
                write_r8_and_step(v("yy"), v("d8"), v("f"), pc2.clone(), if_(eq(v("yy"), int(6)), int(12), int(8))),
            )
        }
        7 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => {
                // RLCA
                let_("b7", quot(v("a"), int(128)), cont_full(rem(add(mul(v("a"), int(2)), v("b7")), int(256)), mul(v("b7"), int(16)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")))
            }
            1 => {
                // RRCA
                let_("b0", rem(v("a"), int(2)), cont_full(add(quot(v("a"), int(2)), mul(v("b0"), int(128))), mul(v("b0"), int(16)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")))
            }
            2 => {
                // RLA
                let_many(
                    &[("b7", quot(v("a"), int(128))), ("co", rem(quot(v("f"), int(16)), int(2)))],
                    cont_full(rem(add(mul(v("a"), int(2)), v("co")), int(256)), mul(v("b7"), int(16)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
                )
            }
            3 => {
                // RRA
                let_many(
                    &[("b0", rem(v("a"), int(2))), ("co", rem(quot(v("f"), int(16)), int(2)))],
                    cont_full(add(quot(v("a"), int(2)), mul(v("co"), int(128))), mul(v("b0"), int(16)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
                )
            }
            4 => {
                // DAA
                let_(
                    "dr",
                    app(v("daa_exec"), add(mul(v("a"), int(256)), v("f"))),
                    cont_full(quot(v("dr"), int(256)), rem(v("dr"), int(256)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
                )
            }
            5 => {
                // CPL
                let_(
                    "nf",
                    add(add(mul(quot(v("f"), int(128)), int(128)), int(96)), mul(rem(quot(v("f"), int(16)), int(2)), int(16))),
                    cont_full(sub(int(255), v("a")), v("nf"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
                )
            }
            6 => {
                // SCF
                let_("nf", add(mul(quot(v("f"), int(128)), int(128)), int(16)), cont_full(v("a"), v("nf"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")))
            }
            7 => {
                // CCF
                let_(
                    "nf",
                    add(mul(quot(v("f"), int(128)), int(128)), mul(sub(int(1), rem(quot(v("f"), int(16)), int(2))), int(16))),
                    cont_full(v("a"), v("nf"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
                )
            }
            _ => unreachable!(),
        }),
        _ => unreachable!(),
    });

    // Group 1 (0x40..0x7F): LD r, r' and HALT (0x76)
    let group1 = if_(
        eq(v("op"), int(0x76)),
        cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), halt_ctrl(), int(4), v("mem")),
        let_(
            "sv",
            get_r8(v("zz")),
            write_r8_and_step(
                v("yy"),
                v("sv"),
                v("f"),
                pc1.clone(),
                if_(eq(v("zz"), int(6)), int(8), if_(eq(v("yy"), int(6)), int(8), int(4))),
            ),
        ),
    );

    // Group 2 (0x80..0xBF): ALU A, r
    let group2 = let_many(
        &[
            ("rv", get_r8(v("zz"))),
            (
                "ares",
                app(
                    v("alu_exec"),
                    add(
                        add(mul(v("yy"), int(16_777_216)), mul(v("a"), int(65536))),
                        add(mul(v("f"), int(256)), v("rv")),
                    ),
                ),
            ),
        ],
        cont_full(
            quot(v("ares"), int(256)),
            rem(v("ares"), int(256)),
            v("b"),
            v("c"),
            v("d"),
            v("e"),
            v("h"),
            v("l"),
            v("sp"),
            pc1.clone(),
            norm_ctrl(),
            if_(eq(v("zz"), int(6)), int(8), int(4)),
            v("mem"),
        ),
    );

    // Group 3 (0xC0..0xFF): branches, stack, IO, CALL/RET, CB prefix
    let do_cb = let_many(
        &[
            ("cbop", rd(pc1.clone())),
            ("cby", quot(v("cbop"), int(64))),
            ("cbb", rem(quot(v("cbop"), int(8)), int(8))),
            ("cbr", rem(v("cbop"), int(8))),
            ("cbv", get_r8(v("cbr"))),
            ("c_hl", eq(v("cbr"), int(6))),
        ],
        if_(
            eq(v("cby"), int(0)),
            let_(
                "cbo",
                app(
                    v("cb_rot"),
                    add(add(mul(v("cbb"), int(65536)), mul(v("f"), int(256))), v("cbv")),
                ),
                write_r8_and_step(
                    v("cbr"),
                    quot(v("cbo"), int(256)),
                    rem(v("cbo"), int(256)),
                    pc2.clone(),
                    if_(v("c_hl"), int(16), int(8)),
                ),
            ),
            if_(
                eq(v("cby"), int(1)),
                let_many(
                    &[
                        ("mask", idx_bs(v("pow2_bs"), v("cbb"))),
                        ("bit", rem(quot(v("cbv"), v("mask")), int(2))),
                        (
                            "nf",
                            add(
                                add(if_(eq(v("bit"), int(0)), int(128), int(0)), int(32)),
                                mul(rem(quot(v("f"), int(16)), int(2)), int(16)),
                            ),
                        ),
                    ],
                    cont_full(
                        v("a"),
                        v("nf"),
                        v("b"),
                        v("c"),
                        v("d"),
                        v("e"),
                        v("h"),
                        v("l"),
                        v("sp"),
                        pc2.clone(),
                        norm_ctrl(),
                        if_(v("c_hl"), int(12), int(8)),
                        v("mem"),
                    ),
                ),
                let_many(
                    &[
                        ("mask", idx_bs(v("pow2_bs"), v("cbb"))),
                        ("bit", rem(quot(v("cbv"), v("mask")), int(2))),
                        (
                            "nv",
                            if_(
                                eq(v("cby"), int(2)),
                                sub(v("cbv"), mul(v("bit"), v("mask"))),
                                add(v("cbv"), mul(sub(int(1), v("bit")), v("mask"))),
                            ),
                        ),
                    ],
                    write_r8_and_step(
                        v("cbr"),
                        v("nv"),
                        v("f"),
                        pc2.clone(),
                        if_(v("c_hl"), int(16), int(8)),
                    ),
                ),
            ),
        ),
    );

    let group3 = switch_int(v("zz"), 0, 7, &|z| match z {
        0 => switch_int(v("yy"), 0, 7, &|y| match y {
            0..=3 => if_(
                check_cc(int(y)),
                let_(
                    "np",
                    rd16(v("sp")),
                    cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), v("np"), norm_ctrl(), int(20), v("mem")),
                ),
                cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem")),
            ),
            4 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc2.clone(), norm_ctrl(), int(12), wr(v("mem"), add(int(0xFF00), rd(pc1.clone())), v("a"))),
            5 => {
                // ADD SP, r8
                let_many(
                    &[
                        ("u8", rd(pc1.clone())),
                        ("s8", if_(le(int(128), v("u8")), sub(v("u8"), int(256)), v("u8"))),
                        (
                            "nf",
                            add(
                                if_(le(int(16), add(rem(v("sp"), int(16)), rem(v("u8"), int(16)))), int(32), int(0)),
                                if_(le(int(256), add(rem(v("sp"), int(256)), v("u8"))), int(16), int(0)),
                            ),
                        ),
                    ],
                    cont_full(v("a"), v("nf"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), v("s8"))), pc2.clone(), norm_ctrl(), int(16), v("mem")),
                )
            }
            6 => cont_full(rd(add(int(0xFF00), rd(pc1.clone()))), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc2.clone(), norm_ctrl(), int(12), v("mem")),
            7 => {
                // LD HL, SP+r8
                let_many(
                    &[
                        ("u8", rd(pc1.clone())),
                        ("s8", if_(le(int(128), v("u8")), sub(v("u8"), int(256)), v("u8"))),
                        ("nhl", wrap16(add(v("sp"), v("s8")))),
                        (
                            "nf",
                            add(
                                if_(le(int(16), add(rem(v("sp"), int(16)), rem(v("u8"), int(16)))), int(32), int(0)),
                                if_(le(int(256), add(rem(v("sp"), int(256)), v("u8"))), int(16), int(0)),
                            ),
                        ),
                    ],
                    cont_full(v("a"), v("nf"), v("b"), v("c"), v("d"), v("e"), quot(v("nhl"), int(256)), rem(v("nhl"), int(256)), v("sp"), pc2.clone(), norm_ctrl(), int(12), v("mem")),
                )
            }
            _ => unreachable!(),
        }),
        1 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => let_many(&[("lo", rd(v("sp"))), ("hi", rd(wrap16(add(v("sp"), int(1)))))], cont_full(v("a"), v("f"), v("hi"), v("lo"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), pc1.clone(), norm_ctrl(), int(12), v("mem"))),
            1 => let_("np", rd16(v("sp")), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), v("np"), norm_ctrl(), int(16), v("mem"))),
            2 => let_many(&[("lo", rd(v("sp"))), ("hi", rd(wrap16(add(v("sp"), int(1)))))], cont_full(v("a"), v("f"), v("b"), v("c"), v("hi"), v("lo"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), pc1.clone(), norm_ctrl(), int(12), v("mem"))),
            3 => let_("np", rd16(v("sp")), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), v("np"), int(2), int(16), v("mem"))),
            4 => let_many(&[("lo", rd(v("sp"))), ("hi", rd(wrap16(add(v("sp"), int(1)))))], cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("hi"), v("lo"), wrap16(add(v("sp"), int(2))), pc1.clone(), norm_ctrl(), int(12), v("mem"))),
            5 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), hl_val.clone(), norm_ctrl(), int(4), v("mem")),
            6 => let_many(&[("fl", rd(v("sp"))), ("hi", rd(wrap16(add(v("sp"), int(1)))))], cont_full(v("hi"), mul(quot(v("fl"), int(16)), int(16)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), wrap16(add(v("sp"), int(2))), pc1.clone(), norm_ctrl(), int(12), v("mem"))),
            7 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), hl_val.clone(), pc1.clone(), norm_ctrl(), int(8), v("mem")),
            _ => unreachable!(),
        }),
        2 => switch_int(v("yy"), 0, 7, &|y| match y {
            0..=3 => if_(
                check_cc(int(y)),
                cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), rd16(pc1.clone()), norm_ctrl(), int(16), v("mem")),
                cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
            ),
            4 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), wr(v("mem"), add(int(0xFF00), v("c")), v("a"))),
            5 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(16), wr(v("mem"), rd16(pc1.clone()), v("a"))),
            6 => cont_full(rd(add(int(0xFF00), v("c"))), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(8), v("mem")),
            7 => cont_full(rd(rd16(pc1.clone())), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(16), v("mem")),
            _ => unreachable!(),
        }),
        3 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), rd16(pc1.clone()), norm_ctrl(), int(16), v("mem")),
            1 => do_cb.clone(),
            6 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), int(0), int(4), v("mem")),
            7 => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), add(int(4), mul(rem(quot(v("ctrl"), int(2)), int(2)), int(2))), int(4), v("mem")),
            _ => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
        }),
        4 => switch_int(v("yy"), 0, 7, &|y| match y {
            0..=3 => if_(
                check_cc(int(y)),
                let_(
                    "nsp",
                    wrap16(sub(v("sp"), int(2))),
                    cont_full(
                        v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"),
                        rd16(pc1.clone()), norm_ctrl(), int(24),
                        wr16(v("mem"), v("nsp"), quot(pc3.clone(), int(256)), rem(pc3.clone(), int(256))),
                    ),
                ),
                cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc3.clone(), norm_ctrl(), int(12), v("mem")),
            ),
            _ => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
        }),
        5 => switch_int(v("yy"), 0, 7, &|y| match y {
            0 => let_("nsp", wrap16(sub(v("sp"), int(2))), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"), pc1.clone(), norm_ctrl(), int(16), wr16(v("mem"), v("nsp"), v("b"), v("c")))),
            1 => let_(
                "nsp",
                wrap16(sub(v("sp"), int(2))),
                cont_full(
                    v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"),
                    rd16(pc1.clone()), norm_ctrl(), int(24),
                    wr16(v("mem"), v("nsp"), quot(pc3.clone(), int(256)), rem(pc3.clone(), int(256))),
                ),
            ),
            2 => let_("nsp", wrap16(sub(v("sp"), int(2))), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"), pc1.clone(), norm_ctrl(), int(16), wr16(v("mem"), v("nsp"), v("d"), v("e")))),
            4 => let_("nsp", wrap16(sub(v("sp"), int(2))), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"), pc1.clone(), norm_ctrl(), int(16), wr16(v("mem"), v("nsp"), v("h"), v("l")))),
            6 => let_("nsp", wrap16(sub(v("sp"), int(2))), cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"), pc1.clone(), norm_ctrl(), int(16), wr16(v("mem"), v("nsp"), v("a"), v("f")))),
            _ => cont_full(v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc1.clone(), norm_ctrl(), int(4), v("mem")),
        }),
        6 => {
            // ALU A, d8
            let_many(
                &[
                    ("d8", rd(pc1.clone())),
                    (
                        "ares",
                        app(
                            v("alu_exec"),
                            add(
                                add(mul(v("yy"), int(16_777_216)), mul(v("a"), int(65536))),
                                add(mul(v("f"), int(256)), v("d8")),
                            ),
                        ),
                    ),
                ],
                cont_full(quot(v("ares"), int(256)), rem(v("ares"), int(256)), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"), pc2.clone(), norm_ctrl(), int(8), v("mem")),
            )
        }
        7 => {
            // RST y*8
            let_(
                "nsp",
                wrap16(sub(v("sp"), int(2))),
                cont_full(
                    v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"),
                    mul(v("yy"), int(8)), norm_ctrl(), int(16),
                    wr16(v("mem"), v("nsp"), quot(pc1.clone(), int(256)), rem(pc1.clone(), int(256))),
                ),
            )
        }
        _ => unreachable!(),
    });

    // Decode & run one instruction at current PC
    let exec_opcode = let_many(
        &[
            ("op", rd(v("pc"))),
            ("xx", quot(v("op"), int(64))),
            ("yy", rem(quot(v("op"), int(8)), int(8))),
            ("zz", rem(v("op"), int(8))),
        ],
        if_(
            eq(v("xx"), int(0)),
            group0,
            if_(eq(v("xx"), int(1)), group1, if_(eq(v("xx"), int(2)), group2, group3)),
        ),
    );

    // Top of cpu_loop body: check target cycles, interrupts, HALT skip, else opcode
    let cpu_body = if_(
        le(v("target_cyc"), v("total_cyc")),
        case_c(
            v("mem"),
            &["fvram", "fwram", "foam", "fio", "fser"],
            constr(
                0,
                vec![
                    if render {
                        app(v("render_frame"), constr(0, vec![v("fvram"), v("foam"), v("fio")]))
                    } else {
                        bytes(vec![])
                    },
                    v("fser"),
                    v("pc"),
                    v("a"),
                    v("f"),
                    v("b"),
                    v("c"),
                    v("d"),
                    v("e"),
                    v("h"),
                    v("l"),
                    v("sp"),
                    v("total_cyc"),
                ],
            ),
        ),
        let_(
            "div_ly",
            add(
                mul(rem(quot(v("total_cyc"), int(256)), int(256)), int(256)),
                quot(v("frame_cyc"), int(456)),
            ),
            case_c(
                v("mem"),
                &["ivram", "iwram", "ioam", "iio", "iser"],
                let_many(
                    &[
                        ("ie_v", app(v("t64_get"), constr(0, vec![v("iio"), int(0xFF)]))),
                        ("if_v", app(v("t64_get"), constr(0, vec![v("iio"), int(0x0F)]))),
                        ("pend", call_and8(call_and8(v("ie_v"), v("if_v")), int(0x1F))),
                    ],
                    if_(
                        eq(v("pend"), int(0)),
                        if_(
                            eq(rem(v("ctrl"), int(2)), int(1)),
                            // Fast-forward idle HALT cleanly to next VBlank (65664) or frame wrap (70224) or target_cyc
                            let_many(
                                &[
                                    (
                                        "to_vb",
                                        if_(
                                            lt(v("frame_cyc"), int(65664)),
                                            sub(int(65664), v("frame_cyc")),
                                            sub(int(70224), v("frame_cyc")),
                                        ),
                                    ),
                                    ("to_end", sub(v("target_cyc"), v("total_cyc"))),
                                    ("raw_sk", if_(le(v("to_vb"), v("to_end")), v("to_vb"), v("to_end"))),
                                    ("sk", if_(le(v("raw_sk"), int(4)), int(4), v("raw_sk"))),
                                ],
                                cont_full(
                                    v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
                                    v("pc"), v("ctrl"), v("sk"), v("mem"),
                                ),
                            ),
                            exec_opcode.clone(),
                        ),
                        // Pending interrupt != 0
                        if_(
                            eq(rem(quot(v("ctrl"), int(2)), int(2)), int(1)),
                            // Service highest priority bit (0..4)
                            let_many(
                                &[
                                    (
                                        "irq_idx",
                                        if_(
                                            eq(rem(v("pend"), int(2)), int(1)),
                                            int(0),
                                            if_(
                                                eq(rem(quot(v("pend"), int(2)), int(2)), int(1)),
                                                int(1),
                                                if_(
                                                    eq(rem(quot(v("pend"), int(4)), int(2)), int(1)),
                                                    int(2),
                                                    if_(eq(rem(quot(v("pend"), int(8)), int(2)), int(1)), int(3), int(4)),
                                                ),
                                            ),
                                        ),
                                    ),
                                    ("vec", add(int(0x40), mul(v("irq_idx"), int(8)))),
                                    ("nif", sub(v("if_v"), idx_bs(v("pow2_bs"), v("irq_idx")))),
                                    (
                                        "nmem0",
                                        constr(
                                            0,
                                            vec![
                                                v("ivram"),
                                                v("iwram"),
                                                v("ioam"),
                                                app(v("t64_set"), constr(0, vec![v("iio"), int(0x0F), v("nif")])),
                                                v("iser"),
                                            ],
                                        ),
                                    ),
                                    ("nsp", wrap16(sub(v("sp"), int(2)))),
                                    (
                                        "nmem1",
                                        wr16(v("nmem0"), v("nsp"), quot(v("pc"), int(256)), rem(v("pc"), int(256))),
                                    ),
                                ],
                                cont_full(
                                    v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("nsp"),
                                    v("vec"),
                                    int(0), // IME cleared, HALT cleared
                                    int(20),
                                    v("nmem1"),
                                ),
                            ),
                            // IME == 0 with pending IRQ: wake HALT and run opcode at pc
                            exec_opcode,
                        ),
                    ),
                ),
            ),
        ),
    );

    // Initialize default IO registers in a single shared `t64_set` chain
    let init_io = {
        let s = |io: Uplc, a: i64, val: i64| app(v("t64_set"), constr(0, vec![io, int(a), int(val)]));
        let io0 = s(v("z64"), 0x40, 0x91);
        let io1 = s(io0, 0x47, 0xFC);
        let io2 = s(io1, 0x48, 0xFF);
        s(io2, 0x49, 0xFF)
    };

    let_many(
        &[
            ("z", z_comb()),
            ("rom", bytes(rom_const)),
            ("rom_len", int(rom_len)),
            ("joypad", int(joypad as i64)),
            ("target_cyc", int(target_cycles)),
            ("and_lut", bytes(make_nibble_lut(0))),
            ("or_lut", bytes(make_nibble_lut(1))),
            ("xor_lut", bytes(make_nibble_lut(2))),
            ("pow2_bs", bytes(vec![1, 2, 4, 8, 16, 32, 64, 128])),
            ("pow4_bs", bytes(vec![1, 4, 16, 64])),
            ("z8", z8),
            ("z64", z64),
            ("z512", z512),
            ("z2048", z2048),
            ("and8", make_bit_helper("and_lut")),
            ("or8", make_bit_helper("or_lut")),
            ("xor8", make_bit_helper("xor_lut")),
            ("word_set", word_set_fn()),
            ("t8_get", t8_get_fn()),
            ("t8_set", t8_set_fn()),
            ("t64_get", t64_get_byte_fn()),
            ("t64_set", t64_set_byte_fn()),
            ("t2048_get", t2048_get_byte_fn()),
            ("t2048_set", t2048_set_byte_fn()),
            ("alu_exec", alu_exec_fn()),
            ("cb_rot", cb_rot_shift_fn()),
            ("daa_exec", daa_exec_fn()),
            ("mem_read", mem_read_fn()),
            ("oam_dma", oam_dma_fn()),
            ("mem_write", mem_write_fn()),
            ("render_frame", if render { render_frame_fn() } else { unit() }),
            ("init_io", init_io),
            (
                "init_mem",
                constr(0, vec![v("z2048"), v("z2048"), v("z64"), v("init_io"), bytes(vec![])]),
            ),
            (
                "cpu_fn",
                z_fn(
                    "cpu",
                    &[
                        "a",
                        "f",
                        "b",
                        "c",
                        "d",
                        "e",
                        "h",
                        "l",
                        "sp",
                        "pc",
                        "ctrl",
                        "frame_cyc",
                        "total_cyc",
                        "mem",
                    ],
                    cpu_body,
                ),
            ),
        ],
        apps(
            v("cpu_fn"),
            &[
                int(0x01), // A
                int(0xB0), // F
                int(0x00), // B
                int(0x13), // C
                int(0x00), // D
                int(0xD8), // E
                int(0x01), // H
                int(0x4D), // L
                int(0xFFFE),
                int(0x0100),
                int(0),    // ctrl: ime=0, halt=0
                int(0),    // frame_cyc
                int(0),    // total_cyc
                v("init_mem"),
            ],
        ),
    )
}

// =========================================================================
// Miniature Sharp LR35902 Assembler & Built-in Real DMG ROMs
// =========================================================================

pub struct GbAsm {
    buf: Vec<u8>,
    written: Vec<bool>,
    labels: BTreeMap<String, usize>,
    fixups_u16: Vec<(usize, String)>,
    fixups_i8: Vec<(usize, String)>,
}

impl GbAsm {
    pub fn new(size: usize) -> Self {
        Self {
            buf: vec![0u8; size],
            written: vec![false; size],
            labels: BTreeMap::new(),
            fixups_u16: Vec::new(),
            fixups_i8: Vec::new(),
        }
    }

    pub fn at(mut self, addr: usize, f: impl FnOnce(&mut AsmCursor<'_>)) -> Self {
        let mut cur = AsmCursor { asm: &mut self, pc: addr };
        f(&mut cur);
        self
    }

    pub fn place_bytes(mut self, addr: usize, data: &[u8]) -> Self {
        for (i, &byte) in data.iter().enumerate() {
            assert!(
                !self.written[addr + i],
                "ROM address overlap at 0x{:04X}",
                addr + i
            );
            self.written[addr + i] = true;
            self.buf[addr + i] = byte;
        }
        self
    }

    pub fn finish_dmg_rom(mut self, title: &str) -> Vec<u8> {
        for (pos, name) in &self.fixups_u16 {
            let target = *self
                .labels
                .get(name)
                .unwrap_or_else(|| panic!("missing label '{name}'"));
            self.buf[*pos] = (target & 0xFF) as u8;
            self.buf[*pos + 1] = ((target >> 8) & 0xFF) as u8;
        }
        for (pos, name) in &self.fixups_i8 {
            let target = *self
                .labels
                .get(name)
                .unwrap_or_else(|| panic!("missing label '{name}'"));
            let rel = (target as isize) - ((*pos as isize) + 1);
            assert!(
                (-128..=127).contains(&rel),
                "jr target '{name}' out of range: {rel}"
            );
            self.buf[*pos] = rel as i8 as u8;
        }
        // Official Nintendo logo bytes at 0x0104..0x0133
        const NINTENDO_LOGO: [u8; 48] = [
            0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C,
            0x00, 0x0D, 0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6,
            0xDD, 0xDD, 0xD9, 0x99, 0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC,
            0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
        ];
        self.buf[0x0104..0x0134].copy_from_slice(&NINTENDO_LOGO);
        let tb = title.as_bytes();
        let tlen = tb.len().min(16);
        self.buf[0x0134..0x0134 + tlen].copy_from_slice(&tb[..tlen]);
        let mut hchk = 0u8;
        for &b in &self.buf[0x0134..=0x014C] {
            hchk = hchk.wrapping_sub(b).wrapping_sub(1);
        }
        self.buf[0x014D] = hchk;
        let gchk: u16 = self
            .buf
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != 0x014E && i != 0x014F)
            .fold(0u16, |acc, (_, &b)| acc.wrapping_add(b as u16));
        self.buf[0x014E] = (gchk >> 8) as u8;
        self.buf[0x014F] = (gchk & 0xFF) as u8;
        self.buf
    }
}

pub struct AsmCursor<'a> {
    asm: &'a mut GbAsm,
    pc: usize,
}

#[allow(dead_code)]
impl<'a> AsmCursor<'a> {
    pub fn label(&mut self, name: &str) {
        self.asm.labels.insert(name.to_string(), self.pc);
    }
    pub fn b(&mut self, byte: u8) {
        assert!(
            !self.asm.written[self.pc],
            "ROM code overlap at 0x{:04X}",
            self.pc
        );
        self.asm.written[self.pc] = true;
        self.asm.buf[self.pc] = byte;
        self.pc += 1;
    }
    pub fn u16(&mut self, val: u16) {
        self.b((val & 0xFF) as u8);
        self.b((val >> 8) as u8);
    }
    pub fn bytes(&mut self, xs: &[u8]) {
        for &x in xs {
            self.b(x);
        }
    }
    pub fn nop(&mut self) {
        self.b(0x00);
    }
    pub fn halt(&mut self) {
        self.b(0x76);
    }
    pub fn di(&mut self) {
        self.b(0xF3);
    }
    pub fn ei(&mut self) {
        self.b(0xFB);
    }
    pub fn ret(&mut self) {
        self.b(0xC9);
    }
    pub fn reti(&mut self) {
        self.b(0xD9);
    }
    pub fn jp_lbl(&mut self, lbl: &str) {
        self.b(0xC3);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn jp_cc_lbl(&mut self, op: u8, lbl: &str) {
        self.b(op);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn jr_lbl(&mut self, lbl: &str) {
        self.b(0x18);
        self.asm.fixups_i8.push((self.pc, lbl.to_string()));
        self.b(0);
    }
    pub fn jr_cc_lbl(&mut self, op: u8, lbl: &str) {
        self.b(op);
        self.asm.fixups_i8.push((self.pc, lbl.to_string()));
        self.b(0);
    }
    pub fn call_lbl(&mut self, lbl: &str) {
        self.b(0xCD);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn ld_a_n(&mut self, n: u8) {
        self.bytes(&[0x3E, n]);
    }
    pub fn ld_b_n(&mut self, n: u8) {
        self.bytes(&[0x06, n]);
    }
    pub fn ld_c_n(&mut self, n: u8) {
        self.bytes(&[0x0E, n]);
    }
    pub fn ld_bc_nn(&mut self, v: u16) {
        self.b(0x01);
        self.u16(v);
    }
    pub fn ld_de_nn(&mut self, v: u16) {
        self.b(0x11);
        self.u16(v);
    }
    pub fn ld_hl_nn(&mut self, v: u16) {
        self.b(0x21);
        self.u16(v);
    }
    pub fn ld_sp_nn(&mut self, v: u16) {
        self.b(0x31);
        self.u16(v);
    }
    pub fn ld_bc_lbl(&mut self, lbl: &str) {
        self.b(0x01);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn ld_de_lbl(&mut self, lbl: &str) {
        self.b(0x11);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn ld_hl_lbl(&mut self, lbl: &str) {
        self.b(0x21);
        self.asm.fixups_u16.push((self.pc, lbl.to_string()));
        self.u16(0);
    }
    pub fn ldh_out(&mut self, port: u8) {
        self.bytes(&[0xE0, port]);
    }
    pub fn ldh_in(&mut self, port: u8) {
        self.bytes(&[0xF0, port]);
    }
    pub fn ld_a16_a(&mut self, addr: u16) {
        self.b(0xEA);
        self.u16(addr);
    }
    pub fn ld_a_a16(&mut self, addr: u16) {
        self.b(0xFA);
        self.u16(addr);
    }
}

/// Converts 8x8 ASCII art (`'.'`=0, `'+'`=1, `'o'`=2, `'#'`=3) into 16-byte Game Boy 2bpp tile.
fn tile_2bpp(rows: [&str; 8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (r, row) in rows.iter().enumerate() {
        let mut lo = 0u8;
        let mut hi = 0u8;
        for (c, ch) in row.bytes().take(8).enumerate() {
            let col = match ch {
                b'.' | b' ' => 0u8,
                b'+' => 1u8,
                b'o' => 2u8,
                _ => 3u8,
            };
            let bit = 7 - c;
            lo |= (col & 1) << bit;
            hi |= ((col >> 1) & 1) << bit;
        }
        out[r * 2] = lo;
        out[r * 2 + 1] = hi;
    }
    out
}

/// Real 32 KB Sharp LR35902 animated demo ROM ("UPLC BOY") exercising BG scrolling,
/// Window HUD, VBlank IRQ, WRAM sprite physics, OAM DMA, and serial output.
pub fn build_demo_rom() -> Vec<u8> {
    let mut tiles = Vec::new();
    // Tile 0: Blank
    tiles.extend_from_slice(&[0u8; 16]);
    // Tile 1: Scrolling star/dot pattern (background texture in shade 1 & 2)
    tiles.extend_from_slice(&tile_2bpp([
        "........",
        ".+......",
        "...o....",
        "........",
        ".....+..",
        ".......o",
        "..+.....",
        "........",
    ]));
    // Tile 2: Checker brick border
    tiles.extend_from_slice(&tile_2bpp([
        "########",
        "#oo++oo#",
        "#o++++o#",
        "#++++++#",
        "#++oo++#",
        "#o++++o#",
        "#oooooo#",
        "########",
    ]));
    // Tile 3: Horizontal bar / divider
    tiles.extend_from_slice(&tile_2bpp([
        "########",
        "oooooooo",
        "++++++++",
        "........",
        "........",
        "........",
        "++++++++",
        "########",
    ]));
    // Tile 4: Sprite 0 - Space Invader (2bpp)
    tiles.extend_from_slice(&tile_2bpp([
        "..#..#..",
        ".#oooo#.",
        "###oo###",
        "##.##.##",
        "########",
        ".##oo##.",
        "#......#",
        ".#....#.",
    ]));
    // Tile 5: Sprite 1 - Star / Orb
    tiles.extend_from_slice(&tile_2bpp([
        "...##...",
        "..#oo#..",
        ".##++##.",
        "###oo###",
        "##+oo+##",
        ".##++##.",
        "..#oo#..",
        "...##...",
    ]));
    // Tiles 6..21: Bold 8x8 Pixel Font ('U','P','L','C','B','O','Y','J','I','T','1','.','0','-','D','M','G')
    let glyphs: [[&str; 8]; 17] = [
        // 6: U
        ["##....##", "##....##", "##....##", "##....##", "##....##", "##....##", ".######.", "........"],
        // 7: P
        ["#######.", "##....##", "##....##", "#######.", "##......", "##......", "##......", "........"],
        // 8: L
        ["##......", "##......", "##......", "##......", "##......", "##......", "########", "........"],
        // 9: C
        [".######.", "##....##", "##......", "##......", "##......", "##....##", ".######.", "........"],
        // 10: B
        ["#######.", "##....##", "##....##", "#######.", "##....##", "##....##", "#######.", "........"],
        // 11: O
        [".######.", "##....##", "##....##", "##....##", "##....##", "##....##", ".######.", "........"],
        // 12: Y
        ["##....##", "##....##", ".##..##.", "..####..", "...##...", "...##...", "...##...", "........"],
        // 13: J
        ["..######", ".....##.", ".....##.", ".....##.", "##...##.", "##...##.", ".#####..", "........"],
        // 14: I
        [".######.", "...##...", "...##...", "...##...", "...##...", "...##...", ".######.", "........"],
        // 15: T
        ["########", "...##...", "...##...", "...##...", "...##...", "...##...", "...##...", "........"],
        // 16: 1
        ["...##...", "..###...", "...##...", "...##...", "...##...", "...##...", ".######.", "........"],
        // 17: .
        ["........", "........", "........", "........", "........", "..##....", "..##....", "........"],
        // 18: 0
        [".######.", "##...###", "##..#.##", "##.#..##", "###...##", "##....##", ".######.", "........"],
        // 19: -
        ["........", "........", "........", ".######.", "........", "........", "........", "........"],
        // 20: D
        ["######..", "##...##.", "##....##", "##....##", "##....##", "##...##.", "######..", "........"],
        // 21: M
        ["##....##", "###..###", "########", "##.##.##", "##....##", "##....##", "##....##", "........"],
        // 22: G
        [".######.", "##....##", "##......", "##..####", "##....##", "##....##", ".######.", "........"],
    ];
    for g in &glyphs {
        tiles.extend_from_slice(&tile_2bpp(*g));
    }

    // Window tilemap (4 rows x 20 cols at 0x9C00):
    // Row 0: divider bars (tile 3)
    // Row 1: "    U P L C  B O Y    " (tiles: 2, 0, U(6),P(7),L(8),C(9), 0, B(10),O(11),Y(12), ...)
    // Row 2: "   D M G - 0 1  J I T "
    // Row 3: brick border (tile 2)
    let win_row0: [u8; 20] = [3; 20];
    let win_row1: [u8; 20] = [2, 0, 0, 6, 7, 8, 9, 0, 10, 11, 12, 0, 13, 14, 15, 0, 0, 0, 0, 2];
    let win_row2: [u8; 20] = [2, 0, 0, 20, 21, 22, 19, 18, 16, 0, 16, 17, 16, 17, 18, 0, 0, 0, 0, 2];
    let win_row3: [u8; 20] = [2; 20];
    let mut win_rows = [0u8; 128];
    win_rows[0..20].copy_from_slice(&win_row0);
    win_rows[32..52].copy_from_slice(&win_row1);
    win_rows[64..84].copy_from_slice(&win_row2);
    win_rows[96..116].copy_from_slice(&win_row3);

    // Initial WRAM sprite table at 0x0500 (copied to 0xC100, then OAM DMA -> 0xFE00)
    // State at 0xC000: frame_lo, vx0, vy0, vx1, vy1, vx2, vy2, vx3, vy3
    // Sprites (0..3) at 0xC100: [y, x, tile, attr]
    let init_oam: [u8; 16] = [
        40, 32, 4, 0x00,  // Sprite 0: Invader, OBP0
        72, 110, 5, 0x10, // Sprite 1: Star, OBP1
        56, 76, 4, 0x10,  // Sprite 2: Invader, OBP1
        88, 52, 5, 0x00,  // Sprite 3: Star, OBP0
    ];
    let init_vel: [u8; 8] = [
        1, 1,       // Sprite 0: (+1, +1)
        0xFE, 1,    // Sprite 1: (-2, +1)
        1, 0xFF,    // Sprite 2: (+1, -1)
        0xFF, 0xFE, // Sprite 3: (-1, -2)
    ];

    GbAsm::new(0x1000)
        // VBlank ISR at 0x0040
        .at(0x0040, |c| {
            c.bytes(&[0xF5, 0xC5, 0xD5, 0xE5]); // PUSH AF, BC, DE, HL
            c.call_lbl("vblank_tick");
            c.bytes(&[0xE1, 0xD1, 0xC1, 0xF1]); // POP HL, DE, BC, AF
            c.reti();
        })
        // Entry at 0x0100
        .at(0x0100, |c| {
            c.nop();
            c.jp_lbl("start");
        })
        .at(0x0150, |c| {
            c.label("start");
            c.di();
            c.ld_sp_nn(0xFFFE);
            c.ld_a_n(0x00);
            c.ldh_out(0x40); // LCD off while loading VRAM safely

            // Copy tiles from 0x0800 -> VRAM 0x8000 (tiles.len() bytes)
            c.ld_hl_nn(0x8000);
            c.ld_de_nn(0x0800);
            c.ld_bc_nn(tiles.len() as u16);
            c.call_lbl("memcpy");

            // Fill BG map (0x9800..0x9BFF = 1024 bytes) with sparse stars (tile 1)
            c.ld_hl_nn(0x9800);
            c.ld_bc_nn(1024);
            c.label("bg_fill_loop");
            c.b(0x79); // LD A, C
            c.b(0xA8); // XOR B
            c.bytes(&[0xE6, 0x03]); // AND 3
            c.jr_cc_lbl(0x28, "put_star"); // JR Z
            c.bytes(&[0xAF]); // XOR A -> tile 0
            c.jr_lbl("put_bg");
            c.label("put_star");
            c.ld_a_n(1);
            c.label("put_bg");
            c.bytes(&[0x22]); // LD (HL+), A
            c.bytes(&[0x0B]); // DEC BC
            c.bytes(&[0x78, 0xB1]); // LD A, B; OR C
            c.jr_cc_lbl(0x20, "bg_fill_loop"); // JR NZ

            // Place top border in BG row 0 (0x9800..0x9820 = tile 2)
            c.ld_hl_nn(0x9800);
            c.ld_b_n(32);
            c.ld_a_n(2);
            c.label("top_border");
            c.b(0x22); // LD (HL+), A
            c.b(0x05); // DEC B
            c.jr_cc_lbl(0x20, "top_border");

            // Copy Window HUD map from 0x0A00 -> 0x9C00 (128 bytes)
            c.ld_hl_nn(0x9C00);
            c.ld_de_nn(0x0A00);
            c.ld_bc_nn(128);
            c.call_lbl("memcpy");

            // Copy initial 4 sprites from 0x0A90 -> shadow OAM WRAM 0xC100 (16 bytes)
            c.ld_hl_nn(0xC100);
            c.ld_de_nn(0x0A90);
            c.ld_bc_nn(16);
            c.call_lbl("memcpy");

            // Clear rest of shadow OAM 0xC110..0xC1A0 (144 bytes)
            c.ld_hl_nn(0xC110);
            c.ld_b_n(144);
            c.bytes(&[0xAF]); // XOR A
            c.label("clr_oam");
            c.b(0x22);
            c.b(0x05);
            c.jr_cc_lbl(0x20, "clr_oam");

            // Copy initial velocities from 0x0AA0 -> WRAM 0xC002 (8 bytes)
            c.ld_hl_nn(0xC002);
            c.ld_de_nn(0x0AA0);
            c.ld_bc_nn(8);
            c.call_lbl("memcpy");

            // Trigger initial OAM DMA (0xC1 -> 0xFF46)
            c.ld_a_n(0xC1);
            c.ldh_out(0x46);

            // Init frame counter WRAM 0xC000 = 0
            c.bytes(&[0xAF]);
            c.ld_a16_a(0xC000);

            // Write "UPLC BOY" to serial port once at startup
            c.ld_hl_nn(0x0AB0);
            c.label("ser_loop");
            c.b(0x2A); // LD A, (HL+)
            c.bytes(&[0xB7]); // OR A
            c.jr_cc_lbl(0x28, "ser_done"); // JR Z
            c.ldh_out(0x01);
            c.ld_a_n(0x81);
            c.ldh_out(0x02);
            c.jr_lbl("ser_loop");
            c.label("ser_done");

            // Configure PPU palettes & Window position & LCDC
            c.ld_a_n(0xE4); // 11 10 01 00
            c.ldh_out(0x47); // BGP
            c.ld_a_n(0xE4);
            c.ldh_out(0x48); // OBP0
            c.ld_a_n(0xD2); // inverted alt sprite palette
            c.ldh_out(0x49); // OBP1
            c.ld_a_n(112);
            c.ldh_out(0x4A); // WY = 112
            c.ld_a_n(7);
            c.ldh_out(0x4B); // WX = 7 (left edge)
            c.bytes(&[0xAF]);
            c.ldh_out(0x42); // SCY = 0
            c.ldh_out(0x43); // SCX = 0
            c.ld_a_n(0xF3); // LCD on | Win map 0x9C00 | Win on | Tiles 0x8000 | OBJ on | BG on
            c.ldh_out(0x40);

            c.ld_a_n(0x01); // Enable VBlank IRQ in IE
            c.ldh_out(0xFF);
            c.ei();

            c.label("main_loop");
            c.halt();
            c.nop();
            c.jr_lbl("main_loop");

            // memcpy(HL=dst, DE=src, BC=len)
            c.label("memcpy");
            c.b(0x1A); // LD A, (DE)
            c.b(0x22); // LD (HL+), A
            c.b(0x13); // INC DE
            c.b(0x0B); // DEC BC
            c.bytes(&[0x78, 0xB1]); // LD A, B; OR C
            c.jr_cc_lbl(0x20, "memcpy");
            c.ret();

            // VBlank tick: scroll SCX every 2 frames, bounce 4 OAM sprites, run OAM DMA
            c.label("vblank_tick");
            c.ld_a_a16(0xC000);
            c.b(0x3C); // INC A
            c.ld_a16_a(0xC000);
            // Scroll SCX smoothly (+1 px/frame)
            c.ldh_in(0x43);
            c.b(0x3C);
            c.ldh_out(0x43);

            // Update 4 sprites: HL = shadow OAM (0xC100), DE = velocities (0xC002), B = 4
            c.ld_hl_nn(0xC100);
            c.ld_de_nn(0xC002);
            c.ld_b_n(4);
            c.label("spr_loop");
            // Y += vy; bounce cleanly within [25..111] (DMG Y+16 coords)
            c.b(0x1A); // LD A, (DE) -> vy
            c.bytes(&[0x86]); // ADD A, (HL) -> y + vy
            c.b(0x77); // LD (HL), A
            c.bytes(&[0xFE, 25]); // CP 25
            c.jr_cc_lbl(0x38, "clamp_top_y"); // JR C
            c.bytes(&[0xFE, 112]); // CP 112
            c.jr_cc_lbl(0x30, "clamp_bot_y"); // JR NC
            c.jr_lbl("y_done");
            c.label("clamp_top_y");
            c.ld_a_n(25);
            c.b(0x77);
            c.jr_lbl("flip_y");
            c.label("clamp_bot_y");
            c.ld_a_n(111);
            c.b(0x77);
            c.label("flip_y");
            c.b(0x1A);
            c.bytes(&[0x2F, 0x3C]); // CPL; INC A -> -vy
            c.b(0x12); // LD (DE), A
            c.label("y_done");

            c.b(0x23); // INC HL -> X
            c.b(0x13); // INC DE -> vx
            c.b(0x1A); // LD A, (DE) -> vx
            c.bytes(&[0x86]); // ADD A, (HL)
            c.b(0x77); // LD (HL), A
            c.bytes(&[0xFE, 12]); // CP 12
            c.jr_cc_lbl(0x38, "clamp_left_x");
            c.bytes(&[0xFE, 152]); // CP 152
            c.jr_cc_lbl(0x30, "clamp_right_x");
            c.jr_lbl("x_done");
            c.label("clamp_left_x");
            c.ld_a_n(12);
            c.b(0x77);
            c.jr_lbl("flip_x");
            c.label("clamp_right_x");
            c.ld_a_n(151);
            c.b(0x77);
            c.label("flip_x");
            c.b(0x1A);
            c.bytes(&[0x2F, 0x3C]);
            c.b(0x12);
            c.label("x_done");

            c.bytes(&[0x23, 0x23, 0x23]); // skip tile, attr, next sprite
            c.b(0x13); // next vy
            c.b(0x05); // DEC B
            c.jr_cc_lbl(0x20, "spr_loop");

            // OAM DMA from 0xC100 -> 0xFE00
            c.ld_a_n(0xC1);
            c.ldh_out(0x46);
            c.ret();
        })
        .place_bytes(0x0800, &tiles)
        .place_bytes(0x0A00, &win_rows)
        .place_bytes(0x0A90, &init_oam)
        .place_bytes(0x0AA0, &init_vel)
        .place_bytes(0x0AB0, b"UPLC BOY\0")
        .finish_dmg_rom("UPLC BOY")
}

/// Real Sharp LR35902 CPU instruction & memory bus verification ROM.
/// Writes `"PASS"` to serial (`0xFF01`/`0xFF02`) if all checks succeed, else `"FAIL"`.
pub fn build_selftest_rom() -> Vec<u8> {
    GbAsm::new(0x1000)
        .at(0x0100, |c| {
            c.nop();
            c.jp_lbl("test_main");
        })
        .at(0x0018, |c| {
            // RST 0x18 test target: A += 7; RET
            c.bytes(&[0xC6, 0x07]);
            c.ret();
        })
        .at(0x0150, |c| {
            c.label("test_main");
            c.di();
            c.ld_sp_nn(0xFFFE);

            // 1. 8-bit & 16-bit loads + HL+/HL- + Echo RAM + WRAM
            c.ld_hl_nn(0xC050);
            c.ld_a_n(0x5A);
            c.b(0x22); // LD (HL+), A -> 0xC050 = 0x5A, HL = 0xC051
            c.ld_a_n(0xA5);
            c.b(0x32); // LD (HL-), A -> 0xC051 = 0xA5, HL = 0xC050
            c.ld_a_a16(0xE050); // Read back through Echo RAM
            c.bytes(&[0xFE, 0x5A]); // CP 0x5A
            c.jp_cc_lbl(0xC2, "fail");
            c.b(0x23); // INC HL -> 0xC051
            c.b(0x7E); // LD A, (HL)
            c.bytes(&[0xFE, 0xA5]);
            c.jp_cc_lbl(0xC2, "fail");

            // 2. ADD / ADC / SUB / SBC + flags check via PUSH AF; POP BC (C holds F)
            c.ld_a_n(0x0F);
            c.bytes(&[0xC6, 0x01]); // ADD A, 1 -> 0x10, H=1 (0x20)
            c.b(0xF5); // PUSH AF
            c.b(0xC1); // POP BC
            c.bytes(&[0xFE, 0x10]);
            c.jp_cc_lbl(0xC2, "fail");
            c.b(0x79); // LD A, C (flags)
            c.bytes(&[0xFE, 0x20]); // only H set
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_a_n(0xFF);
            c.bytes(&[0xC6, 0x02]); // ADD A, 2 -> 0x01, H=1, C=1 (0x30)
            c.b(0xF5);
            c.b(0xC1);
            c.ld_a_n(0x10);
            c.bytes(&[0xCE, 0x01]); // ADC A, 1 -> 0x12 (uses C=1!)
            c.bytes(&[0xFE, 0x12]);
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_a_n(0x10);
            c.bytes(&[0xD6, 0x10]); // SUB 0x10 -> 0x00, Z=1, N=1 (0xC0)
            c.b(0xF5);
            c.b(0xC1);
            c.b(0x79);
            c.bytes(&[0xFE, 0xC0]);
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_a_n(0x05);
            c.bytes(&[0xD6, 0x10]); // SUB 0x10 -> C=1
            c.ld_a_n(0x20);
            c.bytes(&[0xDE, 0x01]); // SBC 1 -> 0x1E
            c.bytes(&[0xFE, 0x1E]);
            c.jp_cc_lbl(0xC2, "fail");

            // 3. DAA (addition & subtraction)
            c.ld_a_n(0x19);
            c.ld_b_n(0x28);
            c.b(0x80); // ADD A, B -> 0x41 (H=1)
            c.b(0x27); // DAA -> 0x47
            c.bytes(&[0xFE, 0x47]);
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_a_n(0x42);
            c.ld_b_n(0x19);
            c.b(0x90); // SUB B -> 0x29 (H=1, N=1)
            c.b(0x27); // DAA -> 0x23 (42 - 19 = 23 BCD!)
            c.bytes(&[0xFE, 0x23]);
            c.jp_cc_lbl(0xC2, "fail");

            // 4. INC preserves C flag, updates H/Z
            c.b(0x37); // SCF (C=1)
            c.ld_b_n(0x0F);
            c.b(0x04); // INC B -> 0x10 (H=1, C=1 preserved)
            c.b(0xF5);
            c.b(0xC1); // C reg = F
            c.b(0x79);
            c.bytes(&[0xFE, 0x30]); // H=0x20 | C=0x10
            c.jp_cc_lbl(0xC2, "fail");

            // 5. CB ops: SWAP, RLC, BIT, SET, RES
            c.ld_b_n(0xA3);
            c.bytes(&[0xCB, 0x30]); // SWAP B -> 0x3A
            c.bytes(&[0xCB, 0xD0]); // SET 2, B -> 0x3E
            c.bytes(&[0xCB, 0x98]); // RES 3, B -> 0x36
            c.b(0x78); // LD A, B
            c.bytes(&[0xFE, 0x36]);
            c.jp_cc_lbl(0xC2, "fail");
            c.bytes(&[0xCB, 0x50]); // BIT 2, B (0x36 bit 2 is 1 -> Z=0)
            c.jp_cc_lbl(0xCA, "fail"); // JP Z fail

            // 6. CALL / RST / ADD SP / LD HL, SP+r8
            c.ld_a_n(10);
            c.b(0xDF); // RST 0x18 -> A = 17
            c.bytes(&[0xFE, 17]);
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_sp_nn(0xDFF0);
            c.bytes(&[0xF8, 0x15]); // LD HL, SP+0x15 -> HL = 0xE005, C=1 (0xF0+0x15>=0x100)
            c.jp_cc_lbl(0xD2, "fail"); // JP NC fail
            c.b(0x7C); // LD A, H
            c.bytes(&[0xFE, 0xE0]);
            c.jp_cc_lbl(0xC2, "fail");
            c.b(0x7D); // LD A, L
            c.bytes(&[0xFE, 0x05]);
            c.jp_cc_lbl(0xC2, "fail");

            c.ld_sp_nn(0xDFF0);
            c.bytes(&[0xE8, 0xFD]); // ADD SP, -3 -> SP = 0xDFED, H=1, C=1
            c.ld_hl_nn(0x0000);
            c.b(0x39); // ADD HL, SP -> HL = 0xDFED
            c.b(0x7D); // LD A, L
            c.bytes(&[0xFE, 0xED]);
            c.jp_cc_lbl(0xC2, "fail");

            // 7. OAM DMA test (WRAM 0xC200..0xC203 -> 0xFE00..0xFE03)
            c.ld_sp_nn(0xFFFE);
            c.ld_hl_nn(0xC200);
            c.ld_a_n(0x42);
            c.b(0x22);
            c.ld_a_n(0x77);
            c.b(0x22);
            c.ld_a_n(0xC2);
            c.ldh_out(0x46); // OAM DMA from 0xC200
            c.ld_a_a16(0xFE01);
            c.bytes(&[0xFE, 0x77]);
            c.jp_cc_lbl(0xC2, "fail");

            // All checks passed -> print "PASS"
            c.ld_hl_lbl("msg_pass");
            c.label("out_loop");
            c.b(0x2A);
            c.bytes(&[0xB7]);
            c.jr_cc_lbl(0x28, "done");
            c.ldh_out(0x01);
            c.ld_a_n(0x81);
            c.ldh_out(0x02);
            c.jr_lbl("out_loop");

            c.label("fail");
            c.ld_hl_lbl("msg_fail");
            c.label("fail_loop");
            c.b(0x2A);
            c.bytes(&[0xB7]);
            c.jr_cc_lbl(0x28, "done");
            c.ldh_out(0x01);
            c.ld_a_n(0x81);
            c.ldh_out(0x02);
            c.jr_lbl("fail_loop");

            c.label("done");
            c.halt();
            c.jr_lbl("done");

            c.label("msg_pass");
            c.bytes(b"PASS\0");
            c.label("msg_fail");
            c.bytes(b"FAIL\0");
        })
        .finish_dmg_rom("SELFTEST")
}

// =========================================================================
// Terminal ANSI DMG-Green Renderer & Minimal Self-Contained PNG Exporter
// =========================================================================

#[inline]
pub fn fb_shade(fb: &[u8], x: usize, y: usize) -> u8 {
    let idx = y * 40 + (x >> 2);
    if idx >= fb.len() {
        return 0;
    }
    let shift = (3 - (x & 3)) * 2;
    (fb[idx] >> shift) & 0x03
}

const DMG_PALETTE_RGB: [[u8; 3]; 4] = [
    [0x9B, 0xBC, 0x0F], // 0: Lightest DMG green
    [0x8B, 0xAC, 0x0F], // 1: Light olive
    [0x30, 0x62, 0x30], // 2: Dark green
    [0x0F, 0x38, 0x0F], // 3: Darkest forest
];

pub fn render_ansi_dmg(fb: &[u8], full_res: bool) -> String {
    use std::fmt::Write;
    let x_step = if full_res { 1 } else { 2 };
    let y_step = if full_res { 2 } else { 4 };
    let y_delta = if full_res { 1 } else { 2 };
    let mut out = String::with_capacity(8192);
    let mut y = 0;
    while y < GB_HEIGHT {
        let mut x = 0;
        while x < GB_WIDTH {
            let [r1, g1, b1] = DMG_PALETTE_RGB[fb_shade(fb, x, y) as usize];
            let [r2, g2, b2] =
                DMG_PALETTE_RGB[fb_shade(fb, x, (y + y_delta).min(GB_HEIGHT - 1)) as usize];
            let _ = write!(out, "\x1b[38;2;{r1};{g1};{b1};48;2;{r2};{g2};{b2}m▀");
            x += x_step;
        }
        out.push_str("\x1b[0m\n");
        y += y_step;
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

/// Writes an exact RGB PNG scaled by `scale` (e.g. `scale = 3` -> 480x432) without external deps.
pub fn write_png_dmg(path: &Path, fb: &[u8], scale: u32) -> io::Result<()> {
    let s = scale.max(1) as usize;
    let w = GB_WIDTH * s;
    let h = GB_HEIGHT * s;
    let stride = 1 + w * 3;
    let mut raw = Vec::with_capacity(stride * h);
    for py in 0..h {
        let sy = py / s;
        raw.push(0); // filter 0 (None)
        for px in 0..w {
            let sx = px / s;
            let [r, g, b] = DMG_PALETTE_RGB[fb_shade(fb, sx, sy) as usize];
            raw.push(r);
            raw.push(g);
            raw.push(b);
        }
    }

    // Wrap `raw` in uncompressed zlib stored DEFLATE blocks (each <= 65535 bytes)
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut pos = 0usize;
    while pos < raw.len() {
        let chunk_len = (raw.len() - pos).min(65535);
        let is_final = if pos + chunk_len == raw.len() { 1u8 } else { 0u8 };
        zlib.push(is_final);
        let len16 = chunk_len as u16;
        zlib.extend_from_slice(&len16.to_le_bytes());
        zlib.extend_from_slice(&(!len16).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 128);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zlib);
    push_png_chunk(&mut png, b"IEND", &[]);
    fs::write(path, png)
}
