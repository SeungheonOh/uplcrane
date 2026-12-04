use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use num_traits::ToPrimitive;

use uplcrane::ast::{Builtin, Constant, EvalResult, ExBudget, Name, OutputValue, Program, Term, Version};
use uplcrane::baseline_jit::BaselineCompiledProgram;
use uplcrane::flat_ast::FlatAst;
use uplcrane::ir::lower_program;
use uplcrane::jit::{CompiledProgram, JitConfig, JitEngine, OptLevel};
use uplcrane::runtime::{RuntimeCtx, VAL_ERR, Val, encode_fixnum};

pub const GB_WIDTH: usize = 160;
pub const GB_HEIGHT: usize = 144;
pub const GB_FRAMEBUFFER_BYTES: usize = (GB_WIDTH * GB_HEIGHT) / 4; // 5,760 bytes (2bpp packed)
pub const GB_FRAME_CYCLES: u64 = 70_224;
pub const GB_CPU_HZ: f64 = 4_194_304.0;

pub const JOY_RIGHT: u8 = 1 << 0;
pub const JOY_LEFT: u8 = 1 << 1;
pub const JOY_UP: u8 = 1 << 2;
pub const JOY_DOWN: u8 = 1 << 3;
pub const JOY_A: u8 = 1 << 4;
pub const JOY_B: u8 = 1 << 5;
pub const JOY_SELECT: u8 = 1 << 6;
pub const JOY_START: u8 = 1 << 7;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBoyStateInfo {
    pub pc: u16,
    pub sp: u16,
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub total_cycles: u64,
    pub serial: Vec<u8>,
}

pub struct GameBoyBuildMetrics {
    pub node_count: usize,
    pub build_time: Duration,
    pub compile_time: Duration,
}

enum SessionProgram {
    Cranelift(CompiledProgram),
    Baseline(BaselineCompiledProgram),
}

/// Interactive host session calling pure UPLC `step_fn` and `render_fn` on demand,
/// backed by double-buffered `RuntimeCtx` arena compaction for unbounded playtime.
pub struct GameBoySession {
    program: SessionProgram,
    ctx_front: RuntimeCtx,
    ctx_back: RuntimeCtx,
    init_state_val: Val,
    state_val: Val,
    step_fn_val: Val,
    render_fn_val: Val,
    compactions: usize,
}

impl GameBoySession {
    pub fn new(rom: &[u8], use_baseline: bool) -> Result<(Self, GameBoyBuildMetrics), String> {
        let tb = Instant::now();
        let uplc = build_interactive_gameboy_uplc(rom);
        let node_count = uplc.node_count();
        let prog = uplc.to_program();
        let build_time = tb.elapsed();

        let engine = JitEngine::new().map_err(|e| format!("JitEngine init: {e}"))?;
        let budget = ExBudget::unlimited();
        let cfg = JitConfig {
            track_budget: false,
            capture_clif: false,
            opt_level: if use_baseline { OptLevel::None } else { OptLevel::Speed },
        };

        let tc = Instant::now();
        let (program, mut ctx_front, ctx_back) = if use_baseline {
            let compiled = engine
                .compile_baseline(FlatAst::from_program(&prog), cfg)
                .map_err(|e| format!("baseline compile: {e}"))?;
            let f = compiled.new_ctx(budget);
            let b = compiled.new_ctx(budget);
            (SessionProgram::Baseline(compiled), f, b)
        } else {
            let ir = lower_program(&prog).map_err(|e| format!("IR lower: {e}"))?;
            let compiled = engine
                .compile(&ir, cfg)
                .map_err(|e| format!("JIT compile: {e}"))?;
            let f = compiled.new_ctx(budget);
            let b = compiled.new_ctx(budget);
            (SessionProgram::Cranelift(compiled), f, b)
        };
        let compile_time = tc.elapsed();

        let root_val = match &program {
            SessionProgram::Cranelift(p) => p.execute_val_in_ctx(&mut ctx_front, budget),
            SessionProgram::Baseline(p) => p.execute_val_in_ctx(&mut ctx_front, budget),
        };
        let (tag, fields) = ctx_front
            .raw_constr_fields(root_val)
            .map_err(|e| format!("interactive entry did not return Constr: {e}"))?;
        if tag != 0 || fields.len() != 3 {
            return Err(format!(
                "expected Constr 0 [init_state, step_fn, render_fn], got Constr {tag} ({} fields)",
                fields.len()
            ));
        }
        let init_state_val = fields[0];
        let step_fn_val = fields[1];
        let render_fn_val = fields[2];

        Ok((
            Self {
                program,
                ctx_front,
                ctx_back,
                init_state_val,
                state_val: init_state_val,
                step_fn_val,
                render_fn_val,
                compactions: 0,
            },
            GameBoyBuildMetrics {
                node_count,
                build_time,
                compile_time,
            },
        ))
    }

    pub fn engine_name(&self) -> &'static str {
        match &self.program {
            SessionProgram::Cranelift(_) => "Tier-2 Cranelift",
            SessionProgram::Baseline(_) => "Tier-1 Baseline",
        }
    }

    pub fn arena_bytes(&self) -> usize {
        self.ctx_front.arena_bytes_used()
    }

    pub fn compactions(&self) -> usize {
        self.compactions
    }

    pub fn reset(&mut self) {
        self.state_val = self.init_state_val;
    }

    /// Deep-copies live roots (`state`, `init_state`, `step_fn`, `render_fn`) into `ctx_back`
    /// and swaps arenas so unbounded per-cycle execution stays bounded in RAM.
    pub fn compact(&mut self) {
        self.ctx_back.reset(ExBudget::unlimited(), false);
        self.ctx_back.lazy_inner = self.ctx_front.lazy_inner;
        let mut memo = HashMap::with_capacity(512);
        let new_init =
            RuntimeCtx::clone_val_into(&self.ctx_front, &mut self.ctx_back, self.init_state_val, &mut memo);
        let new_state =
            RuntimeCtx::clone_val_into(&self.ctx_front, &mut self.ctx_back, self.state_val, &mut memo);
        let new_step =
            RuntimeCtx::clone_val_into(&self.ctx_front, &mut self.ctx_back, self.step_fn_val, &mut memo);
        let new_render =
            RuntimeCtx::clone_val_into(&self.ctx_front, &mut self.ctx_back, self.render_fn_val, &mut memo);
        self.init_state_val = new_init;
        self.state_val = new_state;
        self.step_fn_val = new_step;
        self.render_fn_val = new_render;
        std::mem::swap(&mut self.ctx_front, &mut self.ctx_back);
        self.compactions += 1;
    }

    #[inline]
    fn call_fn(&mut self, func: Val, arg: Val) -> Val {
        match &self.program {
            SessionProgram::Cranelift(p) => p.call_closure_in_ctx(&mut self.ctx_front, func, arg),
            SessionProgram::Baseline(p) => p.call_closure_in_ctx(&mut self.ctx_front, func, arg),
        }
    }

    #[inline]
    pub fn step(&mut self, joypad: u8, max_cycles: u64) -> Result<u64, String> {
        // Keep a generous 32 MiB compaction watermark so live tree sharing survives cleanly.
        if self.ctx_front.arena_bytes_used() > 32 * 1024 * 1024 {
            self.compact();
        }
        let pkt = self.ctx_front.alloc_constr(
            0,
            &[
                self.state_val,
                encode_fixnum(joypad as i64),
                encode_fixnum(max_cycles as i64),
            ],
        );
        let next_state = self.call_fn(self.step_fn_val, pkt);
        if next_state == VAL_ERR {
            return Err(format!(
                "UPLC step error: {:?}",
                self.ctx_front.error
            ));
        }
        self.state_val = next_state;
        let (_, fields) = self
            .ctx_front
            .raw_constr_fields(self.state_val)
            .map_err(|e| format!("invalid State returned by step_fn: {e}"))?;
        if fields.len() != 14 {
            return Err(format!("expected 14 State fields, got {}", fields.len()));
        }
        let tc = ((fields[12] as i64) >> 1) as u64;
        Ok(tc)
    }

    pub fn step_frame(&mut self, joypad: u8, cycles_per_call: u64) -> Result<(usize, u64), String> {
        let start_cyc = self.total_cycles()?;
        let target = start_cyc + GB_FRAME_CYCLES;
        let chunk = cycles_per_call.max(1);
        let mut calls = 0usize;
        let mut cur = start_cyc;
        while cur < target {
            let rem = target - cur;
            let step_budget = rem.min(chunk);
            cur = self.step(joypad, step_budget)?;
            calls += 1;
        }
        Ok((calls, cur - start_cyc))
    }

    pub fn render_framebuffer(&mut self) -> Result<Vec<u8>, String> {
        if self.ctx_front.arena_bytes_used() > 32 * 1024 * 1024 {
            self.compact();
        }
        let fb_val = self.call_fn(self.render_fn_val, self.state_val);
        let bytes = self
            .ctx_front
            .raw_bytestring(fb_val)
            .map_err(|e| format!("render_fn error: {e}"))?;
        Ok(bytes.to_vec())
    }

    #[inline]
    pub fn total_cycles(&self) -> Result<u64, String> {
        let (_, fields) = self
            .ctx_front
            .raw_constr_fields(self.state_val)
            .map_err(|e| format!("invalid State: {e}"))?;
        Ok(((fields[12] as i64) >> 1) as u64)
    }

    pub fn state_info(&self) -> Result<GameBoyStateInfo, String> {
        let (_, f) = self
            .ctx_front
            .raw_constr_fields(self.state_val)
            .map_err(|e| format!("invalid State: {e}"))?;
        let (_, mem_fields) = self
            .ctx_front
            .raw_constr_fields(f[13])
            .map_err(|e| format!("invalid Mem: {e}"))?;
        let serial = self
            .ctx_front
            .raw_bytestring(mem_fields[4])
            .map_err(|e| format!("invalid serial ByteString: {e}"))?
            .to_vec();
        let fx = |idx: usize| -> i64 { (f[idx] as i64) >> 1 };
        Ok(GameBoyStateInfo {
            a: fx(0) as u8,
            f: fx(1) as u8,
            b: fx(2) as u8,
            c: fx(3) as u8,
            d: fx(4) as u8,
            e: fx(5) as u8,
            h: fx(6) as u8,
            l: fx(7) as u8,
            sp: fx(8) as u16,
            pc: fx(9) as u16,
            total_cycles: fx(12) as u64,
            serial,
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

    pub fn to_uplc_pretty(&self) -> String {
        let mut out = String::with_capacity(256 * 1024);
        out.push_str("(program 1.1.0\n  ");
        self.write_pretty(&mut out, 2);
        out.push_str(")\n");
        out
    }

    fn inline_len(&self, limit: usize) -> Option<usize> {
        let mut len = match self {
            Uplc::Var(n) => n.len(),
            Uplc::Int(v) => 16 + if *v < 0 { 1 } else { 0 } + v.unsigned_abs().max(1).ilog10() as usize,
            Uplc::Bool(b) => if *b { 15 } else { 16 },
            Uplc::Bytes(bs) => 18 + bs.len() * 2,
            Uplc::Unit => 13,
            Uplc::Builtin(_) => 24,
            Uplc::Lam(p, b) => 7 + p.len() + b.inline_len(limit.saturating_sub(7 + p.len()))?,
            Uplc::App(f, a) => {
                let fl = f.inline_len(limit.saturating_sub(3))?;
                let al = a.inline_len(limit.saturating_sub(3 + fl))?;
                3 + fl + al
            }
            Uplc::Force(e) | Uplc::Delay(e) => 8 + e.inline_len(limit.saturating_sub(8))?,
            Uplc::Constr(tag, fs) => {
                let mut acc = 10 + (*tag).max(1).ilog10() as usize;
                for f in fs {
                    acc += 1 + f.inline_len(limit.saturating_sub(acc + 1))?;
                }
                acc
            }
            Uplc::Case(s, bs) => {
                let mut acc = 7 + s.inline_len(limit.saturating_sub(7))?;
                for b in bs {
                    acc += 1 + b.inline_len(limit.saturating_sub(acc + 1))?;
                }
                acc
            }
        };
        if let Uplc::Constr(_, _) = self {
            len = len.max(10);
        }
        (len <= limit).then_some(len)
    }

    fn write_pretty(&self, out: &mut String, indent: usize) {
        use std::fmt::Write;
        fn push_indent(out: &mut String, indent: usize) {
            for _ in 0..indent.min(40) {
                out.push(' ');
            }
        }
        if self.inline_len(80).is_some() {
            self.write_text(out);
            return;
        }
        match self {
            Uplc::Lam(p, b) => {
                let _ = write!(out, "(lam {p}\n");
                push_indent(out, indent + 2);
                b.write_pretty(out, indent + 2);
                out.push(')');
            }
            Uplc::App(f, a) => {
                if let Uplc::Lam(p, body) = f.as_ref() {
                    let _ = write!(out, "[(lam {p}\n");
                    push_indent(out, indent + 2);
                    body.write_pretty(out, indent + 2);
                    out.push_str(")\n");
                    push_indent(out, indent + 2);
                    a.write_pretty(out, indent + 2);
                    out.push(']');
                } else {
                    out.push('[');
                    f.write_pretty(out, indent + 2);
                    out.push('\n');
                    push_indent(out, indent + 2);
                    a.write_pretty(out, indent + 2);
                    out.push(']');
                }
            }
            Uplc::Force(e) => {
                out.push_str("(force\n");
                push_indent(out, indent + 2);
                e.write_pretty(out, indent + 2);
                out.push(')');
            }
            Uplc::Delay(e) => {
                out.push_str("(delay\n");
                push_indent(out, indent + 2);
                e.write_pretty(out, indent + 2);
                out.push(')');
            }
            Uplc::Constr(tag, fs) => {
                let _ = write!(out, "(constr {tag}");
                for f in fs {
                    out.push('\n');
                    push_indent(out, indent + 2);
                    f.write_pretty(out, indent + 2);
                }
                out.push(')');
            }
            Uplc::Case(s, bs) => {
                out.push_str("(case ");
                if s.inline_len(60).is_some() {
                    s.write_text(out);
                } else {
                    out.push('\n');
                    push_indent(out, indent + 2);
                    s.write_pretty(out, indent + 2);
                }
                for b in bs {
                    out.push('\n');
                    push_indent(out, indent + 2);
                    b.write_pretty(out, indent + 2);
                }
                out.push(')');
            }
            _ => self.write_text(out),
        }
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

fn t256_get_word(t256: Uplc, widx: Uplc) -> Uplc {
    app(
        v("t64_get_word_fn"),
        constr(
            0,
            vec![
                t4_get(t256, quot(widx.clone(), int(64))),
                rem(widx, int(64)),
            ],
        ),
    )
}

fn t256_set_word(t256: Uplc, widx: Uplc, w: Uplc) -> Uplc {
    let_many(
        &[
            ("t256n", t256),
            ("wi256", widx),
            ("q256", quot(v("wi256"), int(64))),
            ("r256", rem(v("wi256"), int(64))),
            ("c64", t4_get(v("t256n"), v("q256"))),
            (
                "nc64",
                app(
                    v("t64_set_word_fn"),
                    constr(0, vec![v("c64"), v("r256"), w]),
                ),
            ),
        ],
        t4_set(v("t256n"), v("q256"), v("nc64")),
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

fn t64_get_word_fn() -> Uplc {
    // Takes `Constr 0 [t64, widx]` (widx in 0..63)
    lam(
        "p64wg",
        case_c(
            v("p64wg"),
            &["t", "wi"],
            t64_get_word(v("t"), v("wi")),
        ),
    )
}

fn t64_set_word_fn() -> Uplc {
    // Takes `Constr 0 [t64, widx, w]` (widx in 0..63)
    lam(
        "p64ws",
        case_c(
            v("p64ws"),
            &["t", "wi", "w"],
            t64_set_word(v("t"), v("wi"), v("w")),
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
    // Takes `Constr 0 [mem, ppu_info, joy_in, addr]` -> byte 0..255
    // `ppu_info = div_v * 1024 + ly_v * 4 + mode_v`
    lam(
        "mrp",
        case_c(
            v("mrp"),
            &["mem", "div_ly", "joy_in", "addr"],
            if_(
                lt(v("addr"), int(0x4000)),
                if_(
                    lt(v("addr"), v("rom_len")),
                    idx_bs(v("rom"), v("addr")),
                    int(0x00),
                ),
                case_c(
                    v("mem"),
                    &["mvram", "mwram", "moam", "mio", "mser", "mcfg", "mlines"],
                    if_(
                        lt(v("addr"), int(0x8000)),
                        let_many(
                            &[
                                ("bank", rem(v("mcfg"), int(256))),
                                ("raddr", add(mul(v("bank"), int(16384)), sub(v("addr"), int(16384)))),
                            ],
                            if_(
                                lt(v("raddr"), v("rom_len")),
                                idx_bs(v("rom"), v("raddr")),
                                int(0x00),
                            ),
                        ),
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
                                                // P1/JOYP: active-low bits from dynamic joy_in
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
                                                                    if_(v("sel_d"), rem(v("joy_in"), int(16)), int(0)),
                                                                    if_(v("sel_b"), quot(v("joy_in"), int(16)), int(0)),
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
                                                    quot(v("div_ly"), int(1024)),
                                                    if_(
                                                        eq(v("off"), int(0x41)),
                                                        let_many(
                                                            &[
                                                                ("st", app(v("t64_get"), constr(0, vec![v("mio"), int(0x41)]))),
                                                                ("lcdc", app(v("t64_get"), constr(0, vec![v("mio"), int(0x40)]))),
                                                                ("base", add(int(0x80), mul(rem(quot(v("st"), int(8)), int(16)), int(8)))),
                                                            ],
                                                            if_(
                                                                lt(v("lcdc"), int(128)),
                                                                v("base"),
                                                                let_many(
                                                                    &[
                                                                        ("ly", rem(quot(v("div_ly"), int(4)), int(256))),
                                                                        ("mode", rem(v("div_ly"), int(4))),
                                                                        ("lyc", app(v("t64_get"), constr(0, vec![v("mio"), int(0x45)]))),
                                                                    ],
                                                                    add(
                                                                        add(v("base"), if_(eq(v("ly"), v("lyc")), int(4), int(0))),
                                                                        v("mode"),
                                                                    ),
                                                                ),
                                                            ),
                                                        ),
                                                        if_(
                                                            eq(v("off"), int(0x44)),
                                                            let_(
                                                                "lcdc",
                                                                app(v("t64_get"), constr(0, vec![v("mio"), int(0x40)])),
                                                                if_(
                                                                    lt(v("lcdc"), int(128)),
                                                                    int(0),
                                                                    rem(quot(v("div_ly"), int(4)), int(256)),
                                                                ),
                                                            ),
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
                                    constr(0, vec![v("mem"), int(0), int(0), add(v("sbase"), v("di"))]),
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

fn mem_write_fn(has_mbc: bool) -> Uplc {
    // Takes `Constr 0 [mem, addr, val]` -> updated `Mem`
    let rom_write_expr = if has_mbc {
        if_(
            le(int(0x2000), v("addr")),
            if_(
                lt(v("addr"), int(0x4000)),
                let_many(
                    &[
                        ("raw5", rem(v("val"), int(32))),
                        ("b0", if_(eq(v("raw5"), int(0)), int(1), v("raw5"))),
                        ("nbank", rem(v("b0"), v("rom_banks"))),
                        ("ncfg", add(mul(quot(v("mcfg"), int(256)), int(256)), v("nbank"))),
                    ],
                    constr(
                        0,
                        vec![
                            v("mvram"),
                            v("mwram"),
                            v("moam"),
                            v("mio"),
                            v("mser"),
                            v("ncfg"),
                            v("mlines"),
                        ],
                    ),
                ),
                v("mem"),
            ),
            v("mem"),
        )
    } else {
        v("mem")
    };
    lam(
        "mwp",
        case_c(
            v("mwp"),
            &["mem", "addr", "val"],
            case_c(
                v("mem"),
                &["mvram", "mwram", "moam", "mio", "mser", "mcfg", "mlines"],
                if_(
                    lt(v("addr"), int(0x8000)),
                    rom_write_expr,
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
                                v("mcfg"),
                                v("mlines"),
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
                                        v("mcfg"),
                                        v("mlines"),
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
                                                v("mcfg"),
                                                v("mlines"),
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
                                                            v("mcfg"),
                                                            v("mlines"),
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
                                                        v("mcfg"),
                                                        v("mlines"),
                                                    ],
                                                ),
                                            ),
                                            if_(
                                                eq(v("off"), int(7)),
                                                constr(
                                                    0,
                                                    vec![
                                                        v("mvram"),
                                                        v("mwram"),
                                                        v("moam"),
                                                        app(
                                                            v("t64_set"),
                                                            constr(0, vec![v("mio"), int(7), v("val")]),
                                                        ),
                                                        v("mser"),
                                                        add(
                                                            rem(v("mcfg"), int(256)),
                                                            mul(rem(v("val"), int(8)), int(256)),
                                                        ),
                                                        v("mlines"),
                                                    ],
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
                                                                v("mcfg"),
                                                                v("mlines"),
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
                                                            v("mcfg"),
                                                            v("mlines"),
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
        ),
    )
}

fn hw_tick_fn() -> Uplc {
    // Takes `Constr 0 [old_fcyc, old_tcyc, cyc, mem]` -> updated `Mem`
    lam(
        "hwp",
        case_c(
            v("hwp"),
            &["old_fcyc", "old_tcyc", "cyc", "mem"],
            let_many(
                &[
                    ("old_ly", quot(v("old_fcyc"), int(456))),
                    ("raw_fc", add(v("old_fcyc"), v("cyc"))),
                    (
                        "new_fc",
                        if_(
                            le(int(70224), v("raw_fc")),
                            sub(v("raw_fc"), int(70224)),
                            v("raw_fc"),
                        ),
                    ),
                    ("new_ly", quot(v("new_fc"), int(456))),
                    ("old_dot", rem(v("old_fcyc"), int(456))),
                    ("new_dot", add(v("old_dot"), v("cyc"))),
                    (
                        "line_changed",
                        if_(eq(v("old_ly"), v("new_ly")), Uplc::Bool(false), Uplc::Bool(true)),
                    ),
                    (
                        "hblank_hit",
                        if_(
                            v("line_changed"),
                            Uplc::Bool(false),
                            if_(
                                lt(v("old_ly"), int(144)),
                                if_(
                                    lt(v("old_dot"), int(252)),
                                    le(int(252), v("new_dot")),
                                    Uplc::Bool(false),
                                ),
                                Uplc::Bool(false),
                            ),
                        ),
                    ),
                ],
                case_c(
                    v("mem"),
                    &["mvram", "mwram", "moam", "mio", "mser", "mcfg", "mlines"],
                    let_many(
                        &[
                            ("tac", quot(v("mcfg"), int(256))),
                            (
                                "t_ticks",
                                if_(
                                    eq(rem(quot(v("tac"), int(4)), int(2)), int(1)),
                                    let_(
                                        "tdiv",
                                        switch_int(rem(v("tac"), int(4)), 0, 3, &|k| match k {
                                            0 => int(1024),
                                            1 => int(16),
                                            2 => int(64),
                                            3 => int(256),
                                            _ => unreachable!(),
                                        }),
                                        sub(
                                            quot(add(v("old_tcyc"), v("cyc")), v("tdiv")),
                                            quot(v("old_tcyc"), v("tdiv")),
                                        ),
                                    ),
                                    int(0),
                                ),
                            ),
                        ],
                        if_(
                            if_(
                                v("line_changed"),
                                Uplc::Bool(false),
                                if_(v("hblank_hit"), Uplc::Bool(false), eq(v("t_ticks"), int(0))),
                            ),
                            v("mem"),
                            let_many(
                                &[
                                    (
                                        "io_tir",
                                        if_(
                                            lt(int(0), v("t_ticks")),
                                            let_many(
                                                &[
                                                    ("tima", app(v("t64_get"), constr(0, vec![v("mio"), int(0x05)]))),
                                                    ("tsum", add(v("tima"), v("t_ticks"))),
                                                ],
                                                if_(
                                                    le(int(256), v("tsum")),
                                                    let_many(
                                                        &[
                                                            ("tma", app(v("t64_get"), constr(0, vec![v("mio"), int(0x06)]))),
                                                            ("ntima", rem(add(v("tma"), sub(v("tsum"), int(256))), int(256))),
                                                            ("nio", app(v("t64_set"), constr(0, vec![v("mio"), int(0x05), v("ntima")]))),
                                                        ],
                                                        constr(0, vec![v("nio"), int(4)]),
                                                    ),
                                                    constr(
                                                        0,
                                                        vec![
                                                            app(v("t64_set"), constr(0, vec![v("mio"), int(0x05), v("tsum")])),
                                                            int(0),
                                                        ],
                                                    ),
                                                ),
                                            ),
                                            constr(0, vec![v("mio"), int(0)]),
                                        ),
                                    ),
                                ],
                                case_c(
                                    v("io_tir"),
                                    &["io1", "t_irq"],
                                    let_(
                                        "ppu_res",
                                        if_(
                                            if_(v("line_changed"), Uplc::Bool(true), v("hblank_hit")),
                                            let_(
                                                "lcdc",
                                                app(v("t64_get"), constr(0, vec![v("io1"), int(0x40)])),
                                                if_(
                                                    le(int(128), v("lcdc")),
                                                    let_(
                                                        "stat",
                                                        app(v("t64_get"), constr(0, vec![v("io1"), int(0x41)])),
                                                        if_(
                                                            v("line_changed"),
                                                            let_many(
                                                                &[
                                                                    (
                                                                        "nlines",
                                                                        if_(
                                                                            lt(v("new_ly"), int(144)),
                                                                            let_many(
                                                                                &[
                                                                                    ("scx", app(v("t64_get"), constr(0, vec![v("io1"), int(0x43)]))),
                                                                                    ("scy", app(v("t64_get"), constr(0, vec![v("io1"), int(0x42)]))),
                                                                                    ("bgp", app(v("t64_get"), constr(0, vec![v("io1"), int(0x47)]))),
                                                                                    (
                                                                                        "lw",
                                                                                        add(
                                                                                            add(v("scx"), mul(v("scy"), int(256))),
                                                                                            add(mul(v("lcdc"), int(65536)), mul(v("bgp"), int(16_777_216))),
                                                                                        ),
                                                                                    ),
                                                                                ],
                                                                                t256_set_word(v("mlines"), v("new_ly"), v("lw")),
                                                                            ),
                                                                            v("mlines"),
                                                                        ),
                                                                    ),
                                                                    (
                                                                        "vb",
                                                                        if_(
                                                                            lt(v("old_ly"), int(144)),
                                                                            if_(le(int(144), v("new_ly")), int(1), int(0)),
                                                                            int(0),
                                                                        ),
                                                                    ),
                                                                    ("lyc", app(v("t64_get"), constr(0, vec![v("io1"), int(0x45)]))),
                                                                    (
                                                                        "st_trig",
                                                                        if_(
                                                                            if_(eq(v("vb"), int(1)), eq(rem(quot(v("stat"), int(16)), int(2)), int(1)), Uplc::Bool(false)),
                                                                            Uplc::Bool(true),
                                                                            if_(
                                                                                if_(eq(v("new_ly"), v("lyc")), eq(rem(quot(v("stat"), int(64)), int(2)), int(1)), Uplc::Bool(false)),
                                                                                Uplc::Bool(true),
                                                                                if_(lt(v("new_ly"), int(144)), eq(rem(quot(v("stat"), int(32)), int(2)), int(1)), Uplc::Bool(false)),
                                                                            ),
                                                                        ),
                                                                    ),
                                                                ],
                                                                constr(0, vec![v("nlines"), add(v("vb"), if_(v("st_trig"), int(2), int(0)))]),
                                                            ),
                                                            constr(
                                                                0,
                                                                vec![
                                                                    v("mlines"),
                                                                    if_(eq(rem(quot(v("stat"), int(8)), int(2)), int(1)), int(2), int(0)),
                                                                ],
                                                            ),
                                                        ),
                                                    ),
                                                    constr(0, vec![v("mlines"), int(0)]),
                                                ),
                                            ),
                                            constr(0, vec![v("mlines"), int(0)]),
                                        ),
                                        case_c(
                                            v("ppu_res"),
                                            &["nlines", "ppu_irq"],
                                            let_many(
                                                &[
                                                    ("irq_mask", add(v("t_irq"), v("ppu_irq"))),
                                                    (
                                                        "io2",
                                                        if_(
                                                            eq(v("irq_mask"), int(0)),
                                                            v("io1"),
                                                            app(
                                                                v("t64_set"),
                                                                constr(
                                                                    0,
                                                                    vec![
                                                                        v("io1"),
                                                                        int(0x0F),
                                                                        call_or8(
                                                                            app(v("t64_get"), constr(0, vec![v("io1"), int(0x0F)])),
                                                                            v("irq_mask"),
                                                                        ),
                                                                    ],
                                                                ),
                                                            ),
                                                        ),
                                                    ),
                                                ],
                                                constr(
                                                    0,
                                                    vec![
                                                        v("mvram"),
                                                        v("mwram"),
                                                        v("moam"),
                                                        v("io2"),
                                                        v("mser"),
                                                        v("mcfg"),
                                                        v("nlines"),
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
    // Takes `Constr 0 [vram, oam, io, line_regs]` -> 5,760-byte packed 2bpp framebuffer
    lam(
        "rfp",
        case_c(
            v("rfp"),
            &["vram", "oam", "io", "line_regs"],
            let_many(
                &[
                    ("f_lcdc", app(v("t64_get"), constr(0, vec![v("io"), int(0x40)]))),
                    ("f_scy", app(v("t64_get"), constr(0, vec![v("io"), int(0x42)]))),
                    ("f_scx", app(v("t64_get"), constr(0, vec![v("io"), int(0x43)]))),
                    ("f_bgp", app(v("t64_get"), constr(0, vec![v("io"), int(0x47)]))),
                    ("obp0", app(v("t64_get"), constr(0, vec![v("io"), int(0x48)]))),
                    ("obp1", app(v("t64_get"), constr(0, vec![v("io"), int(0x49)]))),
                    ("wy", app(v("t64_get"), constr(0, vec![v("io"), int(0x4A)]))),
                    ("wx", app(v("t64_get"), constr(0, vec![v("io"), int(0x4B)]))),
                    ("wx_s", sub(v("wx"), int(7))),
                ],
                if_(
                    lt(v("f_lcdc"), int(128)),
                    bytes(vec![0u8; GB_FRAMEBUFFER_BYTES]),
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
                                        let_many(
                                            &[
                                                ("lw", t256_get_word(v("line_regs"), v("yy"))),
                                                ("no_lw", eq(v("lw"), int(0))),
                                                ("scx", if_(v("no_lw"), v("f_scx"), rem(v("lw"), int(256)))),
                                                ("scy", if_(v("no_lw"), v("f_scy"), rem(quot(v("lw"), int(256)), int(256)))),
                                                ("lcdc", if_(v("no_lw"), v("f_lcdc"), rem(quot(v("lw"), int(65536)), int(256)))),
                                                ("bgp", if_(v("no_lw"), v("f_bgp"), quot(v("lw"), int(16_777_216)))),
                                                ("bg_en", eq(rem(v("lcdc"), int(2)), int(1))),
                                                ("obj_en", eq(rem(quot(v("lcdc"), int(2)), int(2)), int(1))),
                                                ("obj_h", if_(eq(rem(quot(v("lcdc"), int(4)), int(2)), int(1)), int(16), int(8))),
                                                ("bg_map", if_(eq(rem(quot(v("lcdc"), int(8)), int(2)), int(1)), int(0x1C00), int(0x1800))),
                                                ("tile_u", if_(eq(rem(quot(v("lcdc"), int(16)), int(2)), int(1)), int(0), int(1))),
                                                ("win_en", eq(rem(quot(v("lcdc"), int(32)), int(2)), int(1))),
                                                ("win_map", if_(eq(rem(quot(v("lcdc"), int(64)), int(2)), int(1)), int(0x1C00), int(0x1800))),
                                            ],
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
    )
}

// =========================================================================
// Main Pure UPLC Game Boy Builders (Batch + Interactive State-Transition)
// =========================================================================

pub fn build_gameboy_uplc(rom: &[u8], frames: u32, joypad: u8, render: bool) -> Uplc {
    build_gb_system_uplc(rom, false, frames, joypad, render)
}

/// Pure UPLC 1.1.0 interactive Game Boy module returning:
///   `Constr 0 [init_state, step_fn, render_fn]`
/// where:
///   - `step_fn(Constr 0 [state, joypad, max_cycles]) -> next_state`
///   - `render_fn(state) -> ByteString(5760)` (160x144 2bpp packed DMG frame)
pub fn build_interactive_gameboy_uplc(rom: &[u8]) -> Uplc {
    build_gb_system_uplc(rom, true, 1, 0, true)
}

fn build_gb_system_uplc(
    rom: &[u8],
    interactive: bool,
    frames: u32,
    joypad: u8,
    render: bool,
) -> Uplc {
    let rom_banks = ((rom.len().max(32768) + 16383) / 16384) as i64;
    let has_mbc = rom.len() > 32768 || rom.get(0x147).copied().unwrap_or(0) != 0;
    let mut trimmed_end = rom.len();
    while trimmed_end > 0 && rom[trimmed_end - 1] == 0 {
        trimmed_end -= 1;
    }
    let rom_const = rom[..trimmed_end].to_vec();
    let rom_len = rom_const.len() as i64;
    let target_cycles = (frames.max(1) as i64) * (GB_FRAME_CYCLES as i64);

    let z8 = constr(0, vec![int(0); 8]);
    let z64 = constr(0, vec![v("z8"); 8]);
    let z256 = constr(0, vec![v("z64"); 4]);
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
                    vec![
                        v("mem"),
                        v("div_ly"),
                        v("joypad"),
                        add(mul(v("h"), int(256)), v("l")),
                    ],
                ),
            ),
            7 => v("a"),
            _ => unreachable!(),
        })
    };

    // Helpers for continuing cpu_loop with Timer / STAT / LYC / VBlank / scanline latch updates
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
        let_many(
            &[
                ("mc_fcyc", add(v("frame_cyc"), cyc.clone())),
                (
                    "mc_mem2",
                    app(
                        v("hw_tick"),
                        constr(0, vec![v("frame_cyc"), v("total_cyc"), cyc.clone(), mem]),
                    ),
                ),
            ],
            apps(
                v("cpu"),
                &[
                    v("joypad"),
                    v("target_cyc"),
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
    let rd = |addr: Uplc| app(v("mem_read"), constr(0, vec![v("mem"), v("div_ly"), v("joypad"), addr]));
    let rd16 = |addr: Uplc| {
        let_(
            "r16a",
            addr,
            add(
                app(v("mem_read"), constr(0, vec![v("mem"), v("div_ly"), v("joypad"), v("r16a")])),
                mul(
                    app(
                        v("mem_read"),
                        constr(0, vec![v("mem"), v("div_ly"), v("joypad"), wrap16(add(v("r16a"), int(1)))]),
                    ),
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

    let exit_expr = if interactive {
        constr(
            0,
            vec![
                v("a"),
                v("f"),
                v("b"),
                v("c"),
                v("d"),
                v("e"),
                v("h"),
                v("l"),
                v("sp"),
                v("pc"),
                v("ctrl"),
                v("frame_cyc"),
                v("total_cyc"),
                v("mem"),
            ],
        )
    } else {
        case_c(
            v("mem"),
            &["fvram", "fwram", "foam", "fio", "fser", "fcfg", "flines"],
            constr(
                0,
                vec![
                    if render {
                        app(
                            v("render_frame"),
                            constr(0, vec![v("fvram"), v("foam"), v("fio"), v("flines")]),
                        )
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
        )
    };

    // Exact 4 T-cycle HALT cadence so Timer, LYC, HBlank STAT, and VBlank interrupts fire accurately
    // and interactive per-cycle granularity stays identical to batch mode.
    let halt_step_expr = cont_full(
        v("a"), v("f"), v("b"), v("c"), v("d"), v("e"), v("h"), v("l"), v("sp"),
        v("pc"), v("ctrl"), int(4), v("mem"),
    );

    // Top of cpu_loop body: check target cycles, interrupts, HALT, else opcode
    let cpu_body = if_(
        le(v("target_cyc"), v("total_cyc")),
        exit_expr,
        let_many(
            &[
                ("div_v", rem(quot(v("total_cyc"), int(256)), int(256))),
                ("ly_v", quot(v("frame_cyc"), int(456))),
                ("dot_v", rem(v("frame_cyc"), int(456))),
                (
                    "mode_v",
                    if_(
                        le(int(144), v("ly_v")),
                        int(1),
                        if_(lt(v("dot_v"), int(80)), int(2), if_(lt(v("dot_v"), int(252)), int(3), int(0))),
                    ),
                ),
                (
                    "div_ly",
                    add(add(mul(v("div_v"), int(1024)), mul(v("ly_v"), int(4))), v("mode_v")),
                ),
            ],
            case_c(
                v("mem"),
                &["ivram", "iwram", "ioam", "iio", "iser", "icfg", "ilines"],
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
                            halt_step_expr,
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
                                                v("icfg"),
                                                v("ilines"),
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

    let final_body = if interactive {
        let init_state = constr(
            0,
            vec![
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
        );
        let step_fn = lam(
            "pkt",
            case_c(
                v("pkt"),
                &["st", "jp", "mc"],
                case_c(
                    v("st"),
                    &[
                        "a", "f", "b", "c", "d", "e", "h", "l", "sp", "pc", "ctrl", "frame_cyc",
                        "total_cyc", "mem",
                    ],
                    apps(
                        v("cpu_fn"),
                        &[
                            v("jp"),
                            add(v("total_cyc"), v("mc")),
                            v("a"),
                            v("f"),
                            v("b"),
                            v("c"),
                            v("d"),
                            v("e"),
                            v("h"),
                            v("l"),
                            v("sp"),
                            v("pc"),
                            v("ctrl"),
                            v("frame_cyc"),
                            v("total_cyc"),
                            v("mem"),
                        ],
                    ),
                ),
            ),
        );
        let render_fn = lam(
            "st",
            case_c(
                v("st"),
                &[
                    "a", "f", "b", "c", "d", "e", "h", "l", "sp", "pc", "ctrl", "frame_cyc",
                    "total_cyc", "mem",
                ],
                case_c(
                    v("mem"),
                    &["fvram", "fwram", "foam", "fio", "fser", "fcfg", "flines"],
                    app(
                        v("render_frame"),
                        constr(0, vec![v("fvram"), v("foam"), v("fio"), v("flines")]),
                    ),
                ),
            ),
        );
        constr(0, vec![init_state, step_fn, render_fn])
    } else {
        apps(
            v("cpu_fn"),
            &[
                int(joypad as i64),
                int(target_cycles),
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
        )
    };

    let_many(
        &[
            ("z", z_comb()),
            ("rom", bytes(rom_const)),
            ("rom_len", int(rom_len)),
            ("rom_banks", int(rom_banks)),
            ("and_lut", bytes(make_nibble_lut(0))),
            ("or_lut", bytes(make_nibble_lut(1))),
            ("xor_lut", bytes(make_nibble_lut(2))),
            ("pow2_bs", bytes(vec![1, 2, 4, 8, 16, 32, 64, 128])),
            ("pow4_bs", bytes(vec![1, 4, 16, 64])),
            ("z8", z8),
            ("z64", z64),
            ("z256", z256),
            ("z512", z512),
            ("z2048", z2048),
            ("and8", make_bit_helper("and_lut")),
            ("or8", make_bit_helper("or_lut")),
            ("xor8", make_bit_helper("xor_lut")),
            ("word_set", word_set_fn()),
            ("t8_get", t8_get_fn()),
            ("t8_set", t8_set_fn()),
            ("t64_get_word_fn", t64_get_word_fn()),
            ("t64_set_word_fn", t64_set_word_fn()),
            ("t64_get", t64_get_byte_fn()),
            ("t64_set", t64_set_byte_fn()),
            ("t2048_get", t2048_get_byte_fn()),
            ("t2048_set", t2048_set_byte_fn()),
            ("alu_exec", alu_exec_fn()),
            ("cb_rot", cb_rot_shift_fn()),
            ("daa_exec", daa_exec_fn()),
            ("mem_read", mem_read_fn()),
            ("oam_dma", oam_dma_fn()),
            ("mem_write", mem_write_fn(has_mbc)),
            ("hw_tick", hw_tick_fn()),
            ("render_frame", if render { render_frame_fn() } else { unit() }),
            ("init_io", init_io),
            (
                "init_mem",
                constr(
                    0,
                    vec![
                        v("z2048"),
                        v("z2048"),
                        v("z64"),
                        v("init_io"),
                        bytes(vec![]),
                        int(1), // hw_cfg: rom_bank = 1, tac = 0
                        v("z256"),
                    ],
                ),
            ),
            (
                "cpu_fn",
                z_fn(
                    "cpu",
                    &[
                        "joypad",
                        "target_cyc",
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
        final_body,
    )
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

pub const DMG_PALETTE_RGB: [[u8; 3]; 4] = [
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
