//! First-class WebAssembly backend for `uplcrane`.
//!
//! Lowers an [`IrModule`] (see `src/ir.rs`) directly into a self-contained
//! `.wasm` binary using `wasm-encoder` — no imports, no WASI. The module is
//! designed for hosts that embed a UPLC program as a guest with a large
//! linear memory (the DOOM guest in `doom/` is the motivating case):
//!
//! * **Values** keep `uplcrane`'s tagged `Val` representation in an `i64`:
//!   fixnum `n << 1`, `VAL_UNIT=1`, `VAL_FALSE=9`, `VAL_TRUE=17`,
//!   `VAL_ERR=25`, closures `ptr|3`, delays `ptr|5`, heap objects `ptr|7`
//!   (header words: Constr=1, Pair=2, List=3, BigInt=4, ByteString=5,
//!   String=6, Data=7, PartialBuiltin=8, Array=16, Value=17 — mirroring
//!   `runtime.rs`, except variable-size payloads are stored inline).
//! * **Memory layout** (one `WebAssembly.Memory`):
//!   `[0, 64 MiB)` guest linear memory (the DOOM guest's WAD slot is at
//!   16 MiB; JS writes the WAD there before `init`), then a read-only
//!   constant region built from `IrModule::constants`, then a bump arena.
//!   `arena_reset` rewinds the bump pointer to the watermark saved at the
//!   end of `init`, exactly like `ArenaWatermark` on the native host.
//! * **Functions**: every non-inlined `IrFunc` becomes one WASM function
//!   `(env: i64, arg: i64) -> i64` (loops: `(env, args...) -> i64`).
//!   Closures/delays are objects `{table_idx, env_len, captures...}` in the
//!   arena and dispatch through a `funcref` table with `call_indirect`;
//!   `Apply` of a statically-known closure and `CallLoop`/`CallCaseTarget`
//!   use direct `call`s. `FuncKind::Loop` bodies compile to a native WASM
//!   `loop`/`br` whose header locals are the loop-carried variables, so
//!   `LoopContinue` never grows the call stack; tail-position applies use
//!   `return_call`/`return_call_indirect`.
//! * **Case targets** that are only reached from a `Case` branch with a
//!   direct target may be inlined at the branch under a strict size
//!   budget. The per-branch currying shim closures synthesized by
//!   the lowerer (`lower_case_branch` step 2) are never emitted:
//!   materializing one instead builds a closure for the shared
//!   `case_curry` helper, and field-count mismatches call the target
//!   directly (excess) or materialize that curry closure (partial).
//!   `Case` dispatch resolves the scrutinee object pointer once and
//!   dispatches a single time.
//! * **Builtins**: integer/i32/float/memory ops get inline fixnum fast
//!   paths identical to the Cranelift JIT's (same overflow/div rules),
//!   falling back to generated WASM helpers (`builtin_slow`, limb-based
//!   bigint incl. `expModInteger`, bytestring/string/list/pair/data ops,
//!   `memCmp`, case coercion, partial-builtin application). Linear-memory
//!   builtins lower to native `i32.load`/`store`/`memory.copy`/`fill`
//!   over the guest region. Errors (explicit `Error`, type errors,
//!   division by zero, out-of-bounds) trap (`unreachable`) after setting
//!   the exported `last_error` code — the DOOM guest never triggers them.
//!   BLS12-381 and the hash/signature/FFI-call builtins trap with a
//!   dedicated code (they need the native `bls`/`verify` features); the
//!   DOOM guest uses none of them.
//!
//! Exports: `memory`, `init(wad_ptr, wad_len)`, `tick(tic)`,
//! `fb_info() -> (fb_ptr, gametic)`, `run_entry() -> i64`,
//! `arena_reset()`, `arena_watermark() -> i32`, `key_down(code)`,
//! `key_up(code)`, `key_mask() -> i32`, `last_error() -> i32`.
//! `init` evaluates the entry, expects `Constr 0 [init, tick, fb_info,
//! key_down?, key_up?]` (extra fields optional), calls
//! `init(Constr 0 [wad_ptr, wad_len])`, then saves the arena watermark.

use std::collections::HashMap;

use wasm_encoder::{
    BlockType, ConstExpr, Elements, ExportKind, Function, FunctionSection, GlobalSection, GlobalType, MemorySection,
    MemoryType, Module, RefType, TableSection, TableType, TypeSection, ValType,
};

use crate::ast::{Builtin, Constant, PlutusData, Program, Type};
use crate::ir::{FuncKind, IrExpr, IrFunc, IrModule, VarRef};
use crate::runtime::{
    HEAP_ARRAY, HEAP_BIGINT, HEAP_BYTESTRING, HEAP_CONSTR, HEAP_DATA, HEAP_LIST,
    HEAP_PARTIAL_BUILTIN, HEAP_PAIR, HEAP_STRING, HEAP_VALUE, MAX_FIXNUM, MIN_FIXNUM, VAL_ERR,
    VAL_FALSE, VAL_TRUE, VAL_UNIT,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmBackendError(pub String);
impl std::fmt::Display for WasmBackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "wasm backend: {}", self.0)
    }
}
impl std::error::Error for WasmBackendError {}
fn err<T>(m: impl Into<String>) -> Result<T, WasmBackendError> {
    Err(WasmBackendError(m.into()))
}

/// Guest linear-memory size (bytes): the wasm2uplc guest was lowered with
/// `--mem-size 67108864`, WAD at 16 MiB.
pub const GUEST_MEM_SIZE: u64 = 64 * 1024 * 1024;
/// Bump-arena size after the constant region.
pub const ARENA_SIZE: u64 = 64 * 1024 * 1024;
const PAGE: u64 = 65536;
/// Maximum linear-memory size (pages): 2 GiB growable headroom.
pub const MAX_MEMORY_PAGES: u64 = 32768;

// Error codes reported through `last_error` before trapping.
const E_ERROR: i32 = 1;
const E_TYPE: i32 = 2;
const E_DIV_ZERO: i32 = 3;
const E_OOB: i32 = 4;
const E_UNBOUND: i32 = 5;
const E_UNSUPPORTED: i32 = 6;
const E_OVERFLOW: i32 = 7;
const E_NOT_INT: i32 = 8;

fn align8(n: usize) -> usize {
    (n + 7) & !7
}

/// Thin delegating wrapper around `wasm_encoder::Function`: the encoder's
/// instruction methods live on `InstructionSink`, obtained per-call via
/// `Function::instructions()`. This wrapper lets emitter code call
/// `f.i64_add()` etc. directly on an owned function body.
pub struct FB {
    fun: Function,
}
impl FB {
    pub fn new<L>(locals: L) -> Self
    where
        L: IntoIterator<Item = (u32, ValType)>,
        L::IntoIter: ExactSizeIterator,
    {
        Self {
            fun: Function::new(locals),
        }
    }
    pub fn finish(mut self) -> Function {
        self.fun.instructions().end();
        self.fun
    }
    fn sink(&mut self) -> wasm_encoder::InstructionSink<'_> {
        self.fun.instructions()
    }
}
macro_rules! fb_noarg {
    ($($m:ident),*) => {
        $(pub fn $m(&mut self) -> &mut Self { self.sink().$m(); self })*
    };
}
macro_rules! fb_u32 {
    ($($m:ident),*) => {
        $(pub fn $m(&mut self, a: u32) -> &mut Self { self.sink().$m(a); self })*
    };
}
macro_rules! fb_u32_2 {
    ($($m:ident),*) => {
        $(pub fn $m(&mut self, a: u32, b: u32) -> &mut Self { self.sink().$m(a, b); self })*
    };
}
macro_rules! fb_memarg {
    ($($m:ident),*) => {
        $(pub fn $m(&mut self, a: wasm_encoder::MemArg) -> &mut Self { self.sink().$m(a); self })*
    };
}
impl FB {
    pub fn i32_const(&mut self, a: i32) -> &mut Self {
        self.sink().i32_const(a);
        self
    }
    pub fn i64_const(&mut self, a: i64) -> &mut Self {
        self.sink().i64_const(a);
        self
    }
    pub fn block(&mut self, a: BlockType) -> &mut Self {
        self.sink().block(a);
        self
    }
    pub fn loop_(&mut self, a: BlockType) -> &mut Self {
        self.sink().loop_(a);
        self
    }
    pub fn if_(&mut self, a: BlockType) -> &mut Self {
        self.sink().if_(a);
        self
    }
    fb_noarg!(
        else_, end, return_, unreachable, drop, select
    );
    fb_u32!(local_get, local_set, global_get, global_set, call, return_call, br, br_if, memory_fill, memory_grow);
    fb_u32_2!(call_indirect, return_call_indirect, memory_copy);
    fb_memarg!(
        i32_load, i32_load8_s, i32_load8_u, i32_load16_s, i32_load16_u, i32_store,
        i32_store8, i32_store16, i64_load, i64_store
    );
    fb_noarg!(
        f32_add, f32_div, f32_lt, f32_mul, f32_reinterpret_i32, f32_sub, f64_add,
        f64_div, f64_lt, f64_mul, f64_reinterpret_i64, f64_sub, i32_add, i32_and,
        i32_div_s, i32_div_u, i32_eq, i32_eqz, i32_lt_s, i32_le_s, i32_gt_s, i32_ge_s,
        i32_mul, i32_ne, i32_or, i32_popcnt, i32_reinterpret_f32, i32_rem_s, i32_rem_u,
        i32_shl, i32_shr_s, i32_shr_u, i32_sub, i32_wrap_i64, i32_xor, i64_add,
        i64_and, i64_div_s, i64_div_u, i64_eq, i64_extend_i32_s, i64_extend_i32_u, i64_ge_s,
        i64_ge_u, i64_gt_s, i64_gt_u, i64_le_s, i64_le_u, i64_lt_s, i64_lt_u, i64_mul,
        i64_ne, i64_or, i64_reinterpret_f64, i64_rem_s, i64_shl, i64_shr_s, i64_shr_u,
        i64_sub, i64_xor
    );
}

/// Builds the read-only constant region image; returns per-constant `Val`s
/// (fixnums/bools/unit encoded directly, everything else heap pointers
/// into the image at `base`).
struct ConstBuilder {
    img: Vec<u8>,
    base: u64,
    ty_ids: HashMap<Type, i64>,
    n_ty: i64,
}
impl ConstBuilder {
    fn new(base: u64) -> Self {
        let mut b = Self {
            img: Vec::new(),
            base,
            ty_ids: HashMap::new(),
            n_ty: 0,
        };
        for ty in [
            Type::Integer,
            Type::ByteString,
            Type::String,
            Type::Unit,
            Type::Bool,
            Type::Data,
            Type::Bls12_381G1Element,
            Type::Bls12_381G2Element,
            Type::Bls12_381MlResult,
            Type::Value,
        ] {
            b.intern(&ty);
        }
        b
    }
    fn intern(&mut self, ty: &Type) -> i64 {
        if let Some(&id) = self.ty_ids.get(ty) {
            return id;
        }
        let id = self.n_ty;
        self.n_ty += 1;
        self.ty_ids.insert(ty.clone(), id);
        id
    }
    fn alloc(&mut self, bytes: &[u8]) -> u64 {
        let off = self.base + self.img.len() as u64;
        self.img.extend_from_slice(bytes);
        while self.img.len() % 8 != 0 {
            self.img.push(0);
        }
        off
    }
    fn words(&mut self, ws: &[i64]) -> u64 {
        let mut b = Vec::with_capacity(ws.len() * 8);
        for w in ws {
            b.extend_from_slice(&w.to_le_bytes());
        }
        self.alloc(&b)
    }
    fn bigint(&mut self, n: &num_bigint::BigInt) -> i64 {
        use num_traits::ToPrimitive;
        if let Some(s) = n.to_i64() {
            if (MIN_FIXNUM..=MAX_FIXNUM).contains(&s) {
                return s << 1;
            }
        }
        let sign = n.sign();
        let sign_i = match sign {
            num_bigint::Sign::Minus => -1i64,
            num_bigint::Sign::NoSign => 0,
            num_bigint::Sign::Plus => 1,
        };
        let (_, mag) = n.to_bytes_le();
        let mut limbs: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < mag.len() {
            let mut limb = [0u8; 4];
            let take = (mag.len() - i).min(4);
            limb[..take].copy_from_slice(&mag[i..i + take]);
            limbs.extend_from_slice(&limb);
            i += take;
        }
        let nlimbs = (limbs.len() / 4) as i64;
        let mut ws: Vec<i64> = vec![HEAP_BIGINT as i64, sign_i, nlimbs];
        let mut b = Vec::new();
        for w in ws.drain(..) {
            b.extend_from_slice(&w.to_le_bytes());
        }
        b.extend_from_slice(&limbs);
        let off = self.alloc(&b);
        (off as i64) | 7
    }
    fn bytestring(&mut self, bs: &[u8]) -> i64 {
        let mut b = Vec::new();
        b.extend_from_slice(&(HEAP_BYTESTRING as i64).to_le_bytes());
        b.extend_from_slice(&(bs.len() as i64).to_le_bytes());
        b.extend_from_slice(bs);
        (self.alloc(&b) as i64) | 7
    }
    fn string(&mut self, s: &str) -> i64 {
        let mut b = Vec::new();
        b.extend_from_slice(&(HEAP_STRING as i64).to_le_bytes());
        b.extend_from_slice(&(s.len() as i64).to_le_bytes());
        b.extend_from_slice(s.as_bytes());
        (self.alloc(&b) as i64) | 7
    }
    fn value(&mut self, v: &crate::ast::PlutusValue) -> i64 {
        let mut b = Vec::new();
        b.extend_from_slice(&(HEAP_VALUE as i64).to_le_bytes());
        b.extend_from_slice(&(v.map.len() as i64).to_le_bytes());
        for (cs, tokens) in &v.map {
            b.extend_from_slice(&(cs.len() as i64).to_le_bytes());
            b.extend_from_slice(cs);
            while b.len() % 8 != 0 {
                b.push(0);
            }
            b.extend_from_slice(&(tokens.len() as i64).to_le_bytes());
            for (tn, qty) in tokens {
                b.extend_from_slice(&(tn.len() as i64).to_le_bytes());
                b.extend_from_slice(tn);
                while b.len() % 8 != 0 {
                    b.push(0);
                }
                b.extend_from_slice(&qty.to_le_bytes());
            }
        }
        (self.alloc(&b) as i64) | 7
    }
    fn data(&mut self, d: &PlutusData) -> i64 {
        match d {
            PlutusData::Constr(tag, fields) => {
                let flds: Vec<i64> = fields.iter().map(|f| self.data(f)).collect();
                let mut ws = vec![HEAP_DATA as i64, 0, *tag as i64, flds.len() as i64];
                ws.extend_from_slice(&flds);
                (self.words(&ws) as i64) | 7
            }
            PlutusData::Map(entries) => {
                let mut ws = vec![HEAP_DATA as i64, 1, entries.len() as i64];
                let mut flat: Vec<i64> = Vec::new();
                for (k, v) in entries {
                    flat.push(self.data(k));
                    flat.push(self.data(v));
                }
                ws.extend_from_slice(&flat);
                (self.words(&ws) as i64) | 7
            }
            PlutusData::List(items) => {
                let vals: Vec<i64> = items.iter().map(|f| self.data(f)).collect();
                let mut ws = vec![HEAP_DATA as i64, 2, vals.len() as i64];
                ws.extend_from_slice(&vals);
                (self.words(&ws) as i64) | 7
            }
            PlutusData::Integer(n) => {
                let v = self.bigint(n);
                (self.words(&[HEAP_DATA as i64, 3, v]) as i64) | 7
            }
            PlutusData::Bytes(bs) => {
                let v = self.bytestring(bs);
                (self.words(&[HEAP_DATA as i64, 4, v]) as i64) | 7
            }
        }
    }
    fn constant(&mut self, c: &Constant) -> i64 {
        match c {
            Constant::Integer(n) => self.bigint(n),
            Constant::ByteString(bs) => self.bytestring(bs),
            Constant::String(s) => self.string(s),
            Constant::Unit => VAL_UNIT as i64,
            Constant::Bool(b) => {
                if *b {
                    VAL_TRUE as i64
                } else {
                    VAL_FALSE as i64
                }
            }
            Constant::ProtoList(ty, items) => {
                let ty_id = self.intern(ty);
                let mut head: i64 = 0;
                for item in items.iter().rev() {
                    let v = self.constant(item);
                    let node = self.words(&[v, head]);
                    head = node as i64;
                }
                (self.words(&[HEAP_LIST as i64, ty_id, head]) as i64) | 7
            }
            Constant::ProtoPair(a, b, fst, snd) => {
                let (fa, fb) = (self.intern(a), self.intern(b));
                let (fv, sv) = (self.constant(fst), self.constant(snd));
                (self.words(&[HEAP_PAIR as i64, fv, sv, fa, fb]) as i64) | 7
            }
            Constant::Data(d) => self.data(d),
            Constant::Bls12_381G1(g) => {
                let bytes = g.compress();
                let mut b = Vec::new();
                b.extend_from_slice(&13i64.to_le_bytes());
                b.extend_from_slice(&bytes);
                (self.alloc(&b) as i64) | 7
            }
            Constant::Bls12_381G2(g) => {
                let bytes = g.compress();
                let mut b = Vec::new();
                b.extend_from_slice(&14i64.to_le_bytes());
                b.extend_from_slice(&bytes);
                (self.alloc(&b) as i64) | 7
            }
            Constant::Bls12_381MlResult(_) => {
                (self.words(&[15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]) as i64) | 7
            }
            Constant::Array(ty, items) => {
                let ty_id = self.intern(ty);
                let vals: Vec<i64> = items.iter().map(|i| self.constant(i)).collect();
                let mut ws = vec![HEAP_ARRAY as i64, ty_id, vals.len() as i64];
                ws.extend_from_slice(&vals);
                (self.words(&ws) as i64) | 7
            }
            Constant::Value(v) => self.value(v),
        }
    }
}

// ---------------------------------------------------------------------
// Planning: structural dedup, function/table indices, case inlining.
// ---------------------------------------------------------------------

fn hash_func(f: &IrFunc) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", f.kind).hash(&mut h);
    f.param.hash(&mut h);
    f.env_len.hash(&mut h);
    // Debug of the body is deterministic for a given IR tree.
    format!("{:?}", f.body).hash(&mut h);
    h.finish()
}

/// A function that will be emitted as a real WASM function.
struct Plan {
    /// canonical (deduped) source func id -> wasm func index.
    wasm_of: HashMap<u32, u32>,
    /// wasm func index -> canonical source func id.
    func_of_wasm: Vec<u32>,
    /// CaseTarget funcs inlined at their `Case` branch (not emitted
    /// unless also called via `CallCaseTarget`).
    inline_case: std::collections::HashSet<u32>,
    /// loop arity -> wasm type index for `(env, args...) -> i64`.
    loop_ty: HashMap<usize, u32>,
    /// source func id -> canonical func id.
    alias: Vec<u32>,
    /// Curry-stage closure canon -> (target canon, arity, target env
    /// len). These are the tiny shim closures the IR lowerer builds
    /// per `Case` branch (`lower_case_branch` step 2); they are never
    /// emitted as WASM functions. Materializing one instead builds a
    /// closure for the shared `case_curry` helper (see
    /// `helper_case_curry`), which walks the chain at runtime.
    curry_stage: HashMap<u32, (u32, usize, usize)>,
}

const TY_CLOSURE: u32 = 0; // (i64, i64) -> i64
const TY_DELAY: u32 = 1; // (i64) -> i64

fn collect_refs(e: &IrExpr, case_direct: &mut Vec<u32>, callcase: &mut Vec<u32>) {
    match e {
        IrExpr::Let { rhs, body, .. } => {
            collect_refs(rhs, case_direct, callcase);
            collect_refs(body, case_direct, callcase)
        }
        IrExpr::AddSteps { inner, .. } => collect_refs(inner, case_direct, callcase),
        IrExpr::Apply { func, arg } => {
            collect_refs(func, case_direct, callcase);
            collect_refs(arg, case_direct, callcase)
        }
        IrExpr::Force { expr } => collect_refs(expr, case_direct, callcase),
        IrExpr::SaturatedBuiltin { args, .. } => {
            for a in args {
                collect_refs(a, case_direct, callcase);
            }
        }
        IrExpr::IfThenElse {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            collect_refs(cond, case_direct, callcase);
            collect_refs(then_branch, case_direct, callcase);
            collect_refs(else_branch, case_direct, callcase)
        }
        IrExpr::ChooseList {
            list,
            nil_branch,
            cons_branch,
            ..
        } => {
            collect_refs(list, case_direct, callcase);
            collect_refs(nil_branch, case_direct, callcase);
            collect_refs(cons_branch, case_direct, callcase)
        }
        IrExpr::Constr { fields, .. } => {
            for f in fields {
                collect_refs(f, case_direct, callcase);
            }
        }
        IrExpr::Case { scrutinee, branches } => {
            collect_refs(scrutinee, case_direct, callcase);
            for b in branches {
                if let Some(d) = &b.direct {
                    case_direct.push(d.func_id);
                }
                collect_refs(&b.fallback, case_direct, callcase);
            }
        }
        IrExpr::InlineCase {
            scrutinee, branches,
        } => {
            collect_refs(scrutinee, case_direct, callcase);
            for b in branches {
                collect_refs(&b.body, case_direct, callcase);
                if let Some(f) = &b.fallback {
                    collect_refs(f, case_direct, callcase);
                }
            }
        }
        IrExpr::CallCaseTarget { func_id, .. } => callcase.push(*func_id),
        IrExpr::LoopContinue { args, .. } | IrExpr::CallLoop { args, .. } => {
            for a in args {
                collect_refs(a, case_direct, callcase);
            }
        }
        _ => {}
    }
}


/// Collect every func_id referenced by `e` (Make/CallLoop/direct/
/// CallCaseTarget), tagged by whether it is a Make* site.
fn collect_all_refs(e: &IrExpr, all: &mut Vec<u32>, makes: &mut Vec<u32>) {
    match e {
        IrExpr::MakeClosure { func_id, captures } | IrExpr::MakeDelay { func_id, captures } => {
            all.push(*func_id);
            makes.push(*func_id);
            for c in captures {
                let _ = c;
            }
        }
        IrExpr::CallLoop { func_id, args, .. } => {
            all.push(*func_id);
            for a in args {
                collect_all_refs(a, all, makes);
            }
        }
        IrExpr::CallCaseTarget { func_id, env_captures, arg_vars, .. } => {
            all.push(*func_id);
            for v in env_captures.iter().chain(arg_vars.iter()) {
                let _ = v;
            }
        }
        _ => collect_refs_sube(e, all, makes),
    }
}

fn collect_refs_sube(e: &IrExpr, all: &mut Vec<u32>, makes: &mut Vec<u32>) {
    match e {
        IrExpr::Let { rhs, body, .. } => {
            collect_all_refs(rhs, all, makes);
            collect_all_refs(body, all, makes);
        }
        IrExpr::AddSteps { inner, .. } => collect_all_refs(inner, all, makes),
        IrExpr::Apply { func, arg } => {
            collect_all_refs(func, all, makes);
            collect_all_refs(arg, all, makes);
        }
        IrExpr::Force { expr } => collect_all_refs(expr, all, makes),
        IrExpr::SaturatedBuiltin { args, .. } => {
            for a in args {
                collect_all_refs(a, all, makes);
            }
        }
        IrExpr::IfThenElse { cond, then_branch, else_branch, .. } => {
            collect_all_refs(cond, all, makes);
            collect_all_refs(then_branch, all, makes);
            collect_all_refs(else_branch, all, makes);
        }
        IrExpr::ChooseList { list, nil_branch, cons_branch, .. } => {
            collect_all_refs(list, all, makes);
            collect_all_refs(nil_branch, all, makes);
            collect_all_refs(cons_branch, all, makes);
        }
        IrExpr::Constr { fields, .. } => {
            for f in fields {
                collect_all_refs(f, all, makes);
            }
        }
        IrExpr::Case { scrutinee, branches } => {
            collect_all_refs(scrutinee, all, makes);
            for b in branches {
                if let Some(d) = &b.direct {
                    all.push(d.func_id);
                }
                collect_all_refs(&b.fallback, all, makes);
            }
        }
        IrExpr::InlineCase { scrutinee, branches } => {
            collect_all_refs(scrutinee, all, makes);
            for b in branches {
                collect_all_refs(&b.body, all, makes);
                if let Some(f) = &b.fallback {
                    collect_all_refs(f, all, makes);
                }
            }
        }
        IrExpr::LoopContinue { args, .. } => {
            for a in args {
                collect_all_refs(a, all, makes);
            }
        }
        IrExpr::MakeClosure { captures, .. } | IrExpr::MakeDelay { captures, .. } => {
            for _c in captures {}
        }
        _ => {}
    }
}


/// Iterative Tarjan SCC over `nodes` following `edges` (restricted to
/// nodes satisfying `keep`). Returns components (each a Vec of nodes).
fn tarjan_scc(
    nodes: &[u32],
    edges: &HashMap<u32, Vec<u32>>,
    keep: &dyn Fn(u32) -> bool,
) -> Vec<Vec<u32>> {
    let mut index: HashMap<u32, u32> = HashMap::new();
    let mut low: HashMap<u32, u32> = HashMap::new();
    let mut on_stack: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut st: Vec<u32> = Vec::new();
    let mut counter: u32 = 0;
    let mut out: Vec<Vec<u32>> = Vec::new();
    for &start in nodes {
        if !keep(start) || index.contains_key(&start) {
            continue;
        }
        // explicit DFS stack: (node, child_pos)
        let mut call: Vec<(u32, usize)> = vec![(start, 0)];
        index.insert(start, counter);
        low.insert(start, counter);
        counter += 1;
        st.push(start);
        on_stack.insert(start);
        while let Some(&(v, pos)) = call.last() {
            let succ: &[u32] = edges.get(&v).map(|e| e.as_slice()).unwrap_or(&[]);
            if pos < succ.len() {
                call.last_mut().unwrap().1 += 1;
                let w = succ[pos];
                if !keep(w) {
                    continue;
                }
                if !index.contains_key(&w) {
                    index.insert(w, counter);
                    low.insert(w, counter);
                    counter += 1;
                    st.push(w);
                    on_stack.insert(w);
                    call.push((w, 0));
                } else if on_stack.contains(&w) {
                    let li = index[&w];
                    let lv = low.get_mut(&v).unwrap();
                    if li < *lv {
                        *lv = li;
                    }
                }
            } else {
                call.pop();
                if let Some(&(parent, _)) = call.last() {
                    let lv = low[&v];
                    let lp = low.get_mut(&parent).unwrap();
                    if lv < *lp {
                        *lp = lv;
                    }
                }
                if low[&v] == index[&v] {
                    let mut comp = Vec::new();
                    loop {
                        let w = st.pop().unwrap();
                        on_stack.remove(&w);
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    out.push(comp);
                }
            }
        }
    }
    out
}

fn plan(ir: &IrModule) -> Plan {
    // Dedup identical functions (exact body+kind+param+env match).
    let mut by_hash: HashMap<u64, u32> = HashMap::new();
    let mut alias: Vec<u32> = vec![0; ir.functions.len()];
    let mut canonical: Vec<u32> = Vec::new();
    for f in &ir.functions {
        let h = hash_func(f);
        if let Some(&c) = by_hash.get(&h) {
            alias[f.id as usize] = c;
        } else {
            by_hash.insert(h, f.id);
            alias[f.id as usize] = f.id;
            canonical.push(f.id);
        }
    }
    let alias_of = |id: u32| alias[id as usize];

    // ---- Curry-stage recognition (lower_case_branch step 2) ----
    // Final stage: Closure body = CallCaseTarget{T, [Env(0..c)],
    // [Env(c..c+i), Local(0)]} with env_len == c+i.
    // Outer stages: Closure body = MakeClosure{child, [Env(0..e-1),
    // Local(0)]} with env_len == e-1.
    let is_env_seq = |vs: &[VarRef], start: u32| -> bool {
        vs.iter().enumerate().all(|(j, v)| *v == VarRef::Env(start + j as u32))
    };
    let mut curry_stage: HashMap<u32, (u32, usize, usize)> = HashMap::new();
    let mut curry_pending: Vec<(u32, u32)> = Vec::new(); // (stage canon, child canon)
    for &cid in &canonical {
        let f = &ir.functions[cid as usize];
        if !matches!(f.kind, FuncKind::Closure) {
            continue;
        }
        match &f.body {
            IrExpr::CallCaseTarget { func_id, env_captures, arg_vars } => {
                let c = env_captures.len();
                let i = arg_vars.len().saturating_sub(1);
                let ok = !arg_vars.is_empty()
                    && is_env_seq(env_captures, 0)
                    && is_env_seq(&arg_vars[..arg_vars.len() - 1], c as u32)
                    && arg_vars[arg_vars.len() - 1] == VarRef::Local(0)
                    && f.env_len as usize == c + i
                    && matches!(ir.functions[alias_of(*func_id) as usize].kind, FuncKind::CaseTarget(_));
                if ok {
                    curry_stage.insert(cid, (alias_of(*func_id), arg_vars.len(), c));
                }
            }
            IrExpr::MakeClosure { func_id, captures } => {
                let e = f.env_len as usize;
                let ok = captures.len() == e + 1
                    && is_env_seq(&captures[..e], 0)
                    && captures[e] == VarRef::Local(0);
                if ok {
                    curry_pending.push((cid, alias_of(*func_id)));
                }
            }
            _ => {}
        }
    }
    loop {
        let mut progress = false;
        let mut rest = Vec::new();
        for (stage, child) in curry_pending {
            if let Some(&(t, arity, _)) = curry_stage.get(&child) {
                curry_stage.insert(stage, (t, arity, curry_stage[&child].2));
                progress = true;
            } else {
                rest.push((stage, child));
            }
        }
        curry_pending = rest;
        if !progress {
            break;
        }
    }
    let curry_targets: std::collections::HashSet<u32> =
        curry_stage.values().map(|v| v.0).collect();

    // ---- CaseTarget inlining + dead-function pruning ----
    // Per-canonical-func reference lists (alias bodies are identical
    // by dedup hashing, so scanning canonical bodies suffices).
    let mut all_refs: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut make_refs: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut target_refs: HashMap<u32, Vec<u32>> = HashMap::new();
    for &cid in &canonical {
        let f = &ir.functions[cid as usize];
        let mut all: Vec<u32> = Vec::new();
        let mut makes: Vec<u32> = Vec::new();
        collect_all_refs(&f.body, &mut all, &mut makes);
        for &m in &makes {
            make_refs.insert(alias_of(m));
        }
        all_refs.insert(cid, all.iter().map(|&i| alias_of(i)).collect());
        let mut direct: Vec<u32> = Vec::new();
        let mut callcase: Vec<u32> = Vec::new();
        collect_refs(&f.body, &mut direct, &mut callcase);
        let mut edges: Vec<u32> = direct
            .iter()
            .chain(callcase.iter())
            .map(|&i| alias_of(i))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        target_refs.insert(cid, edges);
    }
    // CaseTargets in trivial SCCs (no cycles, no self-edge) and never
    // materialized via Make* can be inlined at every use site.
    let is_target = |cid: u32| matches!(ir.functions[cid as usize].kind, FuncKind::CaseTarget(_));
    let sccs = tarjan_scc(&canonical, &target_refs, &is_target);
    let mut inline_case = std::collections::HashSet::new();
    for comp in &sccs {
        if comp.len() == 1 {
            let c = comp[0];
            if is_target(c) && !make_refs.contains(&c) && !curry_targets.contains(&c) {
                let self_edge = target_refs
                    .get(&c)
                    .map(|es| es.contains(&c))
                    .unwrap_or(false);
                if !self_edge {
                    inline_case.insert(c);
                }
            }
        }
    }
    // Site counts per canonical target over non-stage bodies:
    // inlining a target referenced from many sites (possible after
    // dedup merging) multiplies its body by the site count.
    let mut target_sites: HashMap<u32, usize> = HashMap::new();
    for &cid in &canonical {
        if curry_stage.contains_key(&cid) {
            continue;
        }
        let f = &ir.functions[cid as usize];
        let mut direct: Vec<u32> = Vec::new();
        let mut callcase: Vec<u32> = Vec::new();
        collect_refs(&f.body, &mut direct, &mut callcase);
        for r in direct.iter().chain(callcase.iter()) {
            *target_sites.entry(alias_of(*r)).or_default() += 1;
        }
    }
    // Expansion budget: a target is inlinable only if its fully
    // expanded inline size/depth stay bounded (emission duplicates
    // bodies per site; unbounded chains blow up code size).
    {
        fn measure(
            c: u32,
            ir: &IrModule,
            alias_of: &dyn Fn(u32) -> u32,
            inline_case: &std::collections::HashSet<u32>,
            memo: &mut HashMap<u32, (usize, usize)>,
            depth: usize,
        ) -> (usize, usize) {
            if depth > 32 {
                return (usize::MAX, usize::MAX);
            }
            if let Some(&v) = memo.get(&c) {
                return v;
            }
            let f = &ir.functions[c as usize];
            let mut cost = format!("{:?}", f.body).len();
            let mut maxd = 0usize;
            let mut direct: Vec<u32> = Vec::new();
            let mut callcase: Vec<u32> = Vec::new();
            collect_refs(&f.body, &mut direct, &mut callcase);
            for &r in direct.iter().chain(callcase.iter()) {
                let rc = alias_of(r);
                if inline_case.contains(&rc) {
                    let (cc, dd) = measure(rc, ir, alias_of, inline_case, memo, depth + 1);
                    cost = cost.saturating_add(cc);
                    maxd = maxd.max(dd);
                    if cost > 1200 {
                        break;
                    }
                }
            }
            let v = (cost, maxd + 1);
            memo.insert(c, v);
            v
        }
        let mut memo: HashMap<u32, (usize, usize)> = HashMap::new();
        let keep: Vec<u32> = inline_case
            .iter()
            .copied()
            .filter(|&c| {
                let (cost, depth) = measure(c, ir, &alias_of, &inline_case, &mut memo, 0);
                cost <= 1200 && depth <= 3 && target_sites.get(&c).copied().unwrap_or(0) <= 2
            })
            .collect();
        inline_case = keep.into_iter().collect();
    }
    // Reachability from the entry over every reference kind.
    let entry_c = alias_of(ir.entry);
    let mut reachable: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut stack: Vec<u32> = vec![entry_c];
    reachable.insert(entry_c);
    while let Some(c) = stack.pop() {
        if let Some(refs) = all_refs.get(&c) {
            for &r in refs {
                if reachable.insert(r) {
                    stack.push(r);
                }
            }
        }
    }

    // Emit canonical funcs that are reachable and not inlined.
    // Entry is always emitted; helpers are appended after user funcs.
    let mut wasm_of: HashMap<u32, u32> = HashMap::new();
    let mut func_of_wasm: Vec<u32> = Vec::new();
    for &cid in &canonical {
        if curry_stage.contains_key(&cid) {
            continue;
        }
        if cid != entry_c && inline_case.contains(&cid) {
            continue;
        }
        if cid != entry_c && !reachable.contains(&cid) {
            continue;
        }
        let idx = func_of_wasm.len() as u32;
        wasm_of.insert(cid, idx);
        func_of_wasm.push(cid);
    }
    let n_user = func_of_wasm.len() as u32;

    // Loop type indices: 2,3,... in order of first arity seen.
    let mut loop_ty: HashMap<usize, u32> = HashMap::new();
    let mut next_ty = 2u32;
    for &cid in &func_of_wasm {
        if let FuncKind::Loop(arity) = ir.functions[cid as usize].kind {
            if !loop_ty.contains_key(&arity) {
                loop_ty.insert(arity, next_ty);
                next_ty += 1;
            }
        }
    }
    let _ = n_user;
    Plan {
        wasm_of,
        func_of_wasm,
        inline_case,
        loop_ty,
        alias,
        curry_stage,
    }
}

// Helper function slots (indices fixed after user funcs).
#[derive(Clone, Copy)]
struct Helpers {
    alloc: u32,
    trap: u32,
    apply_slow: u32,
    force_slow: u32,
    builtin_slow: u32,
    case_coerce: u32,
    make_builtin: u32,
    bi_from_i64: u32,
    cmp_int: u32,
    bs_cmp: u32,
    mem_cmp: u32,
    to_mag: u32,
    from_mag: u32,
    mag_cmp: u32,
    mag_add: u32,
    mag_sub: u32,
    mag_mul: u32,
    mag_divmod: u32,
    arity_of: u32,
    int_to_i64: u32,
    data_eq: u32,
    cbor_head: u32,
    ser_data: u32,
    add_int: u32,
    sub_int: u32,
    mul_int: u32,
    div_int: u32,
    mod_int: u32,
    quot_int: u32,
    rem_int: u32,
    eq_int: u32,
    lt_int: u32,
    le_int: u32,
    case_fallback: u32,
    case_curry: u32,
}

/// Type indices beyond the per-arity loop types.
struct TyIdx {
    trap: u32,          // (i32) -> i64
    builtin_slow: u32,  // (i64 x7) -> i64
    mem_cmp: u32,       // (i64,i64,i64) -> i64
    to_mag: u32,        // (i64,i64) -> (i64,i64)
    from_mag: u32,      // (i64,i64,i64) -> i64
    mag_cmp: u32,       // (i64,i64,i64,i64) -> i64
    mag_arith: u32,     // (i64,i64,i64,i64,i64) -> i64
    mag_divmod: u32,    // (i64,i64,i64,i64,i64,i64) -> (i64,i64)
    fb_info: u32,       // () -> (i32,i32)
    i32_ret: u32,       // (i32) -> i32  (tick/key)
    init_ty: u32,       // (i32,i32) -> i32
    unit_i64: u32,      // () -> i64     (run_entry / arena_watermark is i32...)
}

const MAX_MAG_LIMBS: usize = 64; // 2048-bit bigint cap in generated helpers

// ---------------------------------------------------------------------
// Per-function emitter.
// ---------------------------------------------------------------------

struct FC<'a> {
    f: FB,
    ir: &'a IrModule,
    plan: &'a Plan,
    alias: &'a [u32],
    helpers: Helpers,
    const_vals: &'a [i64],
    /// current frame: IR LocalId -> wasm local
    locals: Vec<u32>,
    /// current frame: Env index -> wasm local
    env_locals: Vec<u32>,
    /// wasm local holding current frame env ptr (param 0 normally)
    env_ptr_local: u32,
    next_local: u32,
    temps: Vec<u32>,
    temp_sp: usize,
    alloc_t0: u32,
    open: u32,
    loop_open: Option<u32>,
    loop_params: Vec<u32>,
    cur_func: u32,
    guest_mem: u64,
}

type EResult<T> = Result<T, WasmBackendError>;

impl<'a> FC<'a> {
    fn wasm_of(&self, func_id: u32) -> u32 {
        let canon = self.alias[func_id as usize];
        self.plan.wasm_of[&canon]
    }
    fn is_inlined(&self, func_id: u32) -> bool {
        let canon = self.alias[func_id as usize];
        self.plan.inline_case.contains(&canon)
    }
    fn is_curry_stage(&self, func_id: u32) -> bool {
        let canon = self.alias[func_id as usize];
        self.plan.curry_stage.contains_key(&canon)
    }
    /// Materialize a shared-curry closure object for `target`
    /// (canonical id) into `dest` (ptr, untagged). `captures` are
    /// the stage env words: target env (`c` words) followed by
    /// already-applied arguments.
    fn emit_make_curry_obj(
        &mut self,
        target: u32,
        arity: usize,
        c: usize,
        captures: &[VarRef],
        dest: u32,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let t_idx = self.plan.wasm_of[&target];
        let n = captures.len().checked_sub(c).ok_or_else(|| {
            WasmBackendError("curry stage captures shorter than target env".into())
        })?;
        let total = 4 + captures.len();
        self.emit_alloc_const(16 + total as u64 * 8, dest, bump_g, bump_end_g);
        self.store64_const(dest, 0, self.helpers.case_curry as i64);
        self.store64_const(dest, 8, total as i64);
        self.store64_const(dest, 16, t_idx as i64);
        self.store64_const(dest, 24, arity as i64);
        self.store64_const(dest, 32, n as i64);
        self.store64_const(dest, 40, c as i64);
        let tv = self.temp()?;
        for (i, cap) in captures.iter().enumerate() {
            self.emit_var(*cap);
            self.f.local_set(tv);
            self.store64(dest, 48 + i as i64 * 8, tv);
        }
        self.temp_release(1);
        Ok(())
    }
    fn temp(&mut self) -> EResult<u32> {
        if self.temp_sp >= self.temps.len() {
            return err("wasm backend: temp pool exhausted");
        }
        let t = self.temps[self.temp_sp];
        self.temp_sp += 1;
        Ok(t)
    }
    fn temp_release(&mut self, n: usize) {
        self.temp_sp -= n;
    }
    fn fresh_local(&mut self) -> u32 {
        let l = self.next_local;
        self.next_local += 1;
        l
    }
    fn enter(&mut self) {
        self.open += 1;
    }
    fn leave(&mut self) {
        self.open -= 1;
    }
    /// Emit `(call $trap (i32.const CODE))` — diverges (unreachable inside).
    fn trap_call(&mut self, code: i32) {
        // leaves the trap's i64 result on the stack (diverges at runtime);
        // void-typed branches must drop it explicitly.
        self.f.i32_const(code);
        self.f.call(self.helpers.trap);
    }
    fn trap_branch(&mut self, code: i32, tail: bool) {
        self.trap_call(code);
        if tail {
            self.f.drop();
        }
    }
    /// Emit inline bump alloc of `bytes` (const), storing ptr into `dest`.
    /// Falls back to the `alloc` helper on overflow (which traps).
    fn emit_alloc_const(&mut self, bytes: u64, dest: u32, _bump_g: u32, _bump_end_g: u32) {
        // Inline bump fast path; shared `alloc` helper on overflow
        // (it recomputes from BUMP_G, which we leave unchanged then).
        let n = align8(bytes as usize) as i64;
        let scratch = self.alloc_t0;
        self.f.global_get(BUMP_G);
        self.f.i64_const(n);
        self.f.i64_add();
        self.f.local_set(scratch);
        self.f.local_get(scratch);
        self.f.global_get(BUMP_END_G);
        self.f.i64_le_u();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.global_get(BUMP_G);
        self.f.local_set(dest);
        self.f.local_get(scratch);
        self.f.global_set(BUMP_G);
        self.f.else_();
        self.f.i64_const(n);
        let a = self.helpers.alloc;
        self.f.call(a);
        self.f.local_set(dest);
        self.f.end();
        self.leave();
    }
    fn load64_at(&mut self, base_local: u32, off: i64) {
        self.f.local_get(base_local);
        self.f.i64_const(off);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
    }
    /// store `val_local` at `[base_local + off]`
    fn store64(&mut self, base_local: u32, off: i64, val_local: u32) {
        self.f.local_get(base_local);
        self.f.i64_const(off);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.local_get(val_local);
        self.f.i64_store(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
    }
    fn store64_const(&mut self, base_local: u32, off: i64, v: i64) {
        self.f.local_get(base_local);
        self.f.i64_const(off);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_const(v);
        self.f.i64_store(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
    }
    fn emit_var(&mut self, v: VarRef) {
        match v {
            VarRef::Local(id) => {
                let l = self.locals[id as usize];
                self.f.local_get(l);
            }
            VarRef::Env(i) => {
                // Load capture i from the current frame's env array
                // (no entry prologue copy; env_ptr_local tracks it).
                self.f.local_get(self.env_ptr_local);
                self.f.i64_const(i as i64 * 8);
                self.f.i64_add();
                self.f.i32_wrap_i64();
                self.f.i64_load(memarg(3));
            }
        }
    }
    /// Generic apply of values in locals `fl`,`al`; leaves result.
    fn emit_apply_vals(&mut self, fl: u32, al: u32) {
        self.f.block(BlockType::Result(ValType::I64));
        self.enter();
        // if (f & 7) == 3
        self.f.local_get(fl);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(3);
        self.f.i64_eq();
        self.f.if_(BlockType::Result(ValType::I64));
        self.enter();
        // env = f - 3 + 16 ; idx = load64(f-3)
        self.f.local_get(fl);
        self.f.i64_const(13);
        self.f.i64_add();
        // arg
        self.f.local_get(al);
        // idx: load64 at f-3
        self.f.local_get(fl);
        self.f.i64_const(-3);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i32_wrap_i64();
        self.f.call_indirect(TY_CLOSURE, 0);
        self.f.else_();
        self.f.local_get(fl);
        self.f.local_get(al);
        self.f.call(self.helpers.apply_slow);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
    }
    /// Generic force of value in local `dl`; leaves result.
    fn emit_force_val(&mut self, dl: u32) {
        self.f.block(BlockType::Result(ValType::I64));
        self.enter();
        self.f.local_get(dl);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(5);
        self.f.i64_eq();
        self.f.if_(BlockType::Result(ValType::I64));
        self.enter();
        self.f.local_get(dl);
        self.f.i64_const(13);
        self.f.i64_add();
        self.f.local_get(dl);
        self.f.i64_const(-5);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i32_wrap_i64();
        self.f.call_indirect(TY_DELAY, 0);
        self.f.else_();
        self.f.local_get(dl);
        self.f.call(self.helpers.force_slow);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
    }
    /// Generic tail apply: closure -> return_call_indirect, else apply_slow+return.
    fn emit_apply_vals_tail(&mut self, fl: u32, al: u32) {
        self.f.local_get(fl);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(3);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(fl);
        self.f.i64_const(13);
        self.f.i64_add();
        self.f.local_get(al);
        self.f.local_get(fl);
        self.f.i64_const(-3);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i32_wrap_i64();
        self.f.return_call_indirect(0, TY_CLOSURE);
        self.f.else_();
        self.f.local_get(fl);
        self.f.local_get(al);
        self.f.call(self.helpers.apply_slow);
        self.f.return_();
        self.f.end();
        self.leave();
        self.f.i64_const(0);
        self.f.return_();
    }
    fn emit_force_val_tail(&mut self, dl: u32) {
        self.f.local_get(dl);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(5);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(dl);
        self.f.i64_const(13);
        self.f.i64_add();
        self.f.local_get(dl);
        self.f.i64_const(-5);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i32_wrap_i64();
        self.f.return_call_indirect(0, TY_DELAY);
        self.f.else_();
        self.f.local_get(dl);
        self.f.call(self.helpers.force_slow);
        self.f.return_();
        self.f.end();
        self.leave();
        self.f.i64_const(0);
        self.f.return_();
    }
    /// Allocate a closure/delay object for `func_id` with `captures`
    /// evaluated in the current frame; ptr stored into `dest` temp.
    /// Leaves nothing on the stack.
    fn emit_make_obj(
        &mut self,
        func_id: u32,
        captures: &[VarRef],
        header_words_tag: i64,
        dest: u32,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let canon = self.alias[func_id as usize];
        if let Some(&(target, arity, c)) = self.plan.curry_stage.get(&canon) {
            return self.emit_make_curry_obj(target, arity, c, captures, dest, bump_g, bump_end_g);
        }
        let widx = self
            .plan
            .wasm_of
            .get(&canon)
            .copied()
            .ok_or_else(|| WasmBackendError(format!("func {func_id} not emitted")))?;
        let bytes = 16 + captures.len() as u64 * 8;
        self.emit_alloc_const(bytes, dest, bump_g, bump_end_g);
        self.store64_const(dest, 0, widx as i64);
        self.store64_const(dest, 8, captures.len() as i64);
        let _ = header_words_tag;
        let tv = self.temp()?;
        for (i, c) in captures.iter().enumerate() {
            self.emit_var(*c);
            self.f.local_set(tv);
            self.store64(dest, 16 + i as i64 * 8, tv);
        }
        self.temp_release(1);
        Ok(())
    }
    fn emit_constr(
        &mut self,
        tag: u64,
        fields: &[IrExpr],
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let bytes = 24 + fields.len() as u64 * 8;
        let dest = self.temp()?;
        self.emit_alloc_const(bytes, dest, bump_g, bump_end_g);
        self.store64_const(dest, 0, HEAP_CONSTR as i64);
        self.store64_const(dest, 8, tag as i64);
        self.store64_const(dest, 16, fields.len() as i64);
        let tv = self.temp()?;
        for (i, fld) in fields.iter().enumerate() {
            self.emit_expr(fld, false)?;
            self.f.local_set(tv);
            self.store64(dest, 24 + i as i64 * 8, tv);
        }
        self.temp_release(1);
        self.f.local_get(dest);
        self.f.i64_const(7);
        self.f.i64_or();
        self.temp_release(1);
        Ok(())
    }
    /// leaves i32 cond ((a|b)&1)==0 on stack
    fn cond_both_fix(&mut self, a: u32, b: u32) {
        self.f.local_get(a);
        self.f.local_get(b);
        self.f.i64_or();
        self.f.i64_const(1);
        self.f.i64_and();
        self.f.i64_const(0);
        self.f.i64_eq();
    }
    fn cond_fix(&mut self, a: u32) {
        self.f.local_get(a);
        self.f.i64_const(1);
        self.f.i64_and();
        self.f.i64_const(0);
        self.f.i64_eq();
    }
    /// push raw decoded value of temp `v` (v >>s 1)
    fn raw(&mut self, v: u32) {
        self.f.local_get(v);
        self.f.i64_const(1);
        self.f.i64_shr_s();
    }
    fn emit_slow_call(&mut self, id: i64, args: &[u32]) {
        self.f.i64_const(id);
        for i in 0..6 {
            if i < args.len() {
                let l = args[i];
                self.f.local_get(l);
            } else {
                self.f.i64_const(0);
            }
        }
        self.f.call(self.helpers.builtin_slow);
    }
    /// `(block (result i64) (if (result i64) COND (then FAST) (else SLOW)))`
    /// COND is emitted by the closure first (leaves i32), then FAST as a
    /// closure (leaves i64). Temps in `args` hold builtin arguments.
    fn emit_fast_slow<F: FnOnce(&mut Self), G: FnOnce(&mut Self)>(
        &mut self,
        id: i64,
        args: &[u32],
        cond: F,
        fast: G,
    ) {
        self.f.block(BlockType::Result(ValType::I64));
        self.enter();
        cond(self);
        self.f.if_(BlockType::Result(ValType::I64));
        self.enter();
        fast(self);
        self.f.else_();
        self.emit_slow_call(id, args);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
    }

    fn emit_saturated(
        &mut self,
        builtin: Builtin,
        arg_exprs: &[IrExpr],
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let _ = (bump_g, bump_end_g);
        let id = builtin.builtin_id() as i64;
        let n = arg_exprs.len();
        let base_sp = self.temp_sp;
        let mut t: Vec<u32> = Vec::with_capacity(n);
        for _ in 0..n {
            t.push(self.temp()?);
        }
        for (i, a) in arg_exprs.iter().enumerate() {
            self.emit_expr(a, false)?;
            let l = t[i];
            self.f.local_set(l);
        }
        let a0 = t.first().copied().unwrap_or(0);
        let a1 = t.get(1).copied().unwrap_or(0);
        let a2 = t.get(2).copied().unwrap_or(0);
        let guest = self.guest_mem as i64;
        match builtin {
            Builtin::AddInteger | Builtin::SubtractInteger => {
                let h = if builtin == Builtin::AddInteger {
                    self.helpers.add_int
                } else {
                    self.helpers.sub_int
                };
                let is_add = builtin == Builtin::AddInteger;
                let r = self.temp()?;
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_both_fix(a0, a1);
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                // encoded-space add/sub: (a<<1)±(b<<1) == (a±b)<<1
                self.f.local_get(a0);
                self.f.local_get(a1);
                if is_add {
                    self.f.i64_add();
                } else {
                    self.f.i64_sub();
                }
                self.f.local_set(r);
                // overflow? add: ((a^r)&(b^r))<0 ; sub: ((a^b)&(a^r))<0 (encoded space)
                if is_add {
                    self.f.local_get(a0);
                    self.f.local_get(r);
                    self.f.i64_xor();
                    self.f.local_get(a1);
                    self.f.local_get(r);
                    self.f.i64_xor();
                } else {
                    self.f.local_get(a0);
                    self.f.local_get(a1);
                    self.f.i64_xor();
                    self.f.local_get(a0);
                    self.f.local_get(r);
                    self.f.i64_xor();
                }
                self.f.i64_and();
                self.f.i64_const(0);
                self.f.i64_lt_s();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.else_();
                self.f.local_get(r);
                self.f.end();
                self.leave();
                self.f.else_();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.temp_release(1);
            }
            Builtin::MultiplyInteger => {
                let h = self.helpers.mul_int;
                let p = self.temp()?;
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_both_fix(a0, a1);
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                // araw == 0 ?
                self.raw(a0);
                self.f.i64_const(0);
                self.f.i64_eq();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.i64_const(0);
                self.f.else_();
                // araw == -1 && b_enc != i64::MIN ?
                self.raw(a0);
                self.f.i64_const(-1);
                self.f.i64_eq();
                self.f.local_get(a1);
                self.f.i64_const(i64::MIN);
                self.f.i64_ne();
                self.f.i32_and();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.i64_const(0);
                self.f.local_get(a1);
                self.f.i64_sub();
                self.f.else_();
                // p = araw * b_enc ; fits iff p / araw == b_enc
                self.raw(a0);
                self.f.local_get(a1);
                self.f.i64_mul();
                self.f.local_set(p);
                self.f.local_get(p);
                self.raw(a0);
                self.f.i64_div_s();
                self.f.local_get(a1);
                self.f.i64_eq();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.local_get(p);
                self.f.else_();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.f.else_();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.temp_release(1);
            }
            Builtin::EqualsInteger | Builtin::LessThanInteger | Builtin::LessThanEqualsInteger => {
                let h = match builtin {
                    Builtin::EqualsInteger => self.helpers.eq_int,
                    Builtin::LessThanInteger => self.helpers.lt_int,
                    _ => self.helpers.le_int,
                };
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_both_fix(a0, a1);
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.i64_const(VAL_TRUE as i64);
                self.f.i64_const(VAL_FALSE as i64);
                self.f.local_get(a0);
                self.f.local_get(a1);
                match builtin {
                    Builtin::EqualsInteger => self.f.i64_eq(),
                    Builtin::LessThanInteger => self.f.i64_lt_s(),
                    _ => self.f.i64_le_s(),
                };
                self.f.select();
                self.f.else_();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
            }
            Builtin::QuotientInteger
            | Builtin::RemainderInteger
            | Builtin::DivideInteger
            | Builtin::ModInteger => {
                let h = match builtin {
                    Builtin::DivideInteger => self.helpers.div_int,
                    Builtin::ModInteger => self.helpers.mod_int,
                    Builtin::QuotientInteger => self.helpers.quot_int,
                    _ => self.helpers.rem_int,
                };
                let tq = self.temp()?;
                let tr = self.temp()?;
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_both_fix(a0, a1);
                // braw != 0
                self.raw(a1);
                self.f.i64_const(0);
                self.f.i64_ne();
                self.f.i32_and();
                if matches!(builtin, Builtin::DivideInteger | Builtin::QuotientInteger) {
                    // !(araw==MIN_FIXNUM && braw==-1)
                    self.raw(a0);
                    self.f.i64_const(MIN_FIXNUM);
                    self.f.i64_eq();
                    self.raw(a1);
                    self.f.i64_const(-1);
                    self.f.i64_eq();
                    self.f.i32_and();
                    self.f.i32_eqz();
                    self.f.i32_and();
                }
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                // tr = araw rem_s braw ; tq = araw div_s braw
                self.raw(a0);
                self.raw(a1);
                self.f.i64_rem_s();
                self.f.local_set(tr);
                self.raw(a0);
                self.raw(a1);
                self.f.i64_div_s();
                self.f.local_set(tq);
                match builtin {
                    Builtin::QuotientInteger => {
                        self.f.local_get(tq);
                    }
                    Builtin::RemainderInteger => {
                        self.f.local_get(tr);
                    }
                    Builtin::DivideInteger | Builtin::ModInteger => {
                        // adjust when r!=0 && signs differ (cond last for select)
                        if builtin == Builtin::DivideInteger {
                            self.f.local_get(tq);
                            self.f.i64_const(1);
                            self.f.i64_sub();
                            self.f.local_get(tq);
                        } else {
                            self.f.local_get(tr);
                            self.raw(a1);
                            self.f.i64_add();
                            self.f.local_get(tr);
                        }
                        self.f.local_get(tr);
                        self.f.i64_const(0);
                        self.f.i64_ne();
                        self.raw(a0);
                        self.f.i64_const(0);
                        self.f.i64_lt_s();
                        self.raw(a1);
                        self.f.i64_const(0);
                        self.f.i64_lt_s();
                        self.f.i32_xor();
                        self.f.i32_and();
                        self.f.select();
                    }
                    _ => unreachable!(),
                }
                self.f.i64_const(1);
                self.f.i64_shl();
                self.f.else_();
                self.f.local_get(a0);
                self.f.local_get(a1);
                self.f.call(h);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.temp_release(2);
            }
            Builtin::I32Add
            | Builtin::I32Sub
            | Builtin::I32Mul
            | Builtin::I32And
            | Builtin::I32Or
            | Builtin::I32Xor
            | Builtin::I32Shl
            | Builtin::I32ShrU
            | Builtin::I32Sar => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| s.cond_both_fix(a0, a1), |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    match builtin {
                        Builtin::I32Add => s.f.i32_add(),
                        Builtin::I32Sub => s.f.i32_sub(),
                        Builtin::I32Mul => s.f.i32_mul(),
                        Builtin::I32And => s.f.i32_and(),
                        Builtin::I32Or => s.f.i32_or(),
                        Builtin::I32Xor => s.f.i32_xor(),
                        Builtin::I32Shl => s.f.i32_shl(),
                        Builtin::I32ShrU => s.f.i32_shr_u(),
                        _ => s.f.i32_shr_s(),
                    };
                    s.f.i64_extend_i32_s();
                    s.f.i64_const(1);
                    s.f.i64_shl();
                });
            }
            Builtin::I32DivS | Builtin::I32DivU | Builtin::I32RemS | Builtin::I32RemU => {
                let args: Vec<u32> = t.clone();
                let signed = matches!(builtin, Builtin::I32DivS | Builtin::I32RemS);
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_both_fix(a0, a1);
                    // y32 != 0
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    s.f.i32_const(0);
                    s.f.i32_ne();
                    s.f.i32_and();
                    if signed {
                        // !(x==MIN && y==-1)
                        s.raw(a0);
                        s.f.i32_wrap_i64();
                        s.f.i32_const(i32::MIN);
                        s.f.i32_eq();
                        s.raw(a1);
                        s.f.i32_wrap_i64();
                        s.f.i32_const(-1);
                        s.f.i32_eq();
                        s.f.i32_and();
                        s.f.i32_eqz();
                        s.f.i32_and();
                    }
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    match builtin {
                        Builtin::I32DivS => s.f.i32_div_s(),
                        Builtin::I32DivU => s.f.i32_div_u(),
                        Builtin::I32RemS => s.f.i32_rem_s(),
                        _ => s.f.i32_rem_u(),
                    };
                    s.f.i64_extend_i32_s();
                    s.f.i64_const(1);
                    s.f.i64_shl();
                });
            }
            Builtin::FixedMul16 => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| s.cond_both_fix(a0, a1), |s| {
                    s.raw(a0);
                    s.raw(a1);
                    s.f.i64_mul();
                    s.f.i64_const(16);
                    s.f.i64_shr_s();
                    s.f.i32_wrap_i64();
                    s.f.i64_extend_i32_s();
                    s.f.i64_const(1);
                    s.f.i64_shl();
                });
            }
            Builtin::F32Add
            | Builtin::F32Sub
            | Builtin::F32Mul
            | Builtin::F32Div
            | Builtin::F32Lt => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_both_fix(a0, a1);
                    for v in [a0, a1] {
                        s.raw(v);
                        s.f.i64_const(0);
                        s.f.i64_ge_s();
                        s.raw(v);
                        s.f.i64_const(4294967296);
                        s.f.i64_lt_s();
                        s.f.i32_and();
                        s.f.i32_and();
                    }
                }, |s| {
                    if builtin == Builtin::F32Lt {
                        s.f.i64_const(VAL_TRUE as i64);
                        s.f.i64_const(VAL_FALSE as i64);
                    }
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.f.f32_reinterpret_i32();
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    s.f.f32_reinterpret_i32();
                    match builtin {
                        Builtin::F32Add => s.f.f32_add(),
                        Builtin::F32Sub => s.f.f32_sub(),
                        Builtin::F32Mul => s.f.f32_mul(),
                        Builtin::F32Div => s.f.f32_div(),
                        _ => s.f.f32_lt(),
                    };
                    if builtin == Builtin::F32Lt {
                        s.f.select();
                    } else {
                        s.f.i32_reinterpret_f32();
                        s.f.i64_extend_i32_u();
                        s.f.i64_const(1);
                        s.f.i64_shl();
                    }
                });
            }
            Builtin::F64Add | Builtin::F64Sub | Builtin::F64Mul | Builtin::F64Div | Builtin::F64Lt => {
                let args: Vec<u32> = t.clone();
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_both_fix(a0, a1);
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                if builtin == Builtin::F64Lt {
                    self.f.i64_const(VAL_TRUE as i64);
                    self.f.i64_const(VAL_FALSE as i64);
                    self.raw(a0);
                    self.f.f64_reinterpret_i64();
                    self.raw(a1);
                    self.f.f64_reinterpret_i64();
                    self.f.f64_lt();
                    self.f.select();
                } else {
                    // bits in scratch; fits?
                    let bits = self.temp()?;
                    self.raw(a0);
                    self.f.f64_reinterpret_i64();
                    self.raw(a1);
                    self.f.f64_reinterpret_i64();
                    match builtin {
                        Builtin::F64Add => self.f.f64_add(),
                        Builtin::F64Sub => self.f.f64_sub(),
                        Builtin::F64Mul => self.f.f64_mul(),
                        _ => self.f.f64_div(),
                    };
                    self.f.i64_reinterpret_f64();
                    self.f.local_set(bits);
                    self.f.local_get(bits);
                    self.f.i64_const(1);
                    self.f.i64_shl();
                    self.f.i64_const(1);
                    self.f.i64_shr_s();
                    self.f.local_get(bits);
                    self.f.i64_eq();
                    self.f.if_(BlockType::Result(ValType::I64));
                    self.enter();
                    self.f.local_get(bits);
                    self.f.i64_const(1);
                    self.f.i64_shl();
                    self.f.else_();
                    self.emit_slow_call(id, &args);
                    self.f.end();
                    self.leave();
                    self.temp_release(1);
                }
                self.f.else_();
                self.emit_slow_call(id, &args);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
            }
            Builtin::MemLoadI8
            | Builtin::MemLoadU8
            | Builtin::MemLoadI16
            | Builtin::MemLoadU16
            | Builtin::MemLoadI32
            | Builtin::MemLoadU32 => {
                let args: Vec<u32> = t.clone();
                let width: i64 = match builtin {
                    Builtin::MemLoadI8 | Builtin::MemLoadU8 => 1,
                    Builtin::MemLoadI16 | Builtin::MemLoadU16 => 2,
                    _ => 4,
                };
                let memarg = wasm_encoder::MemArg {
                    offset: 0,
                    align: match width {
                        1 => 0,
                        2 => 1,
                        _ => 2,
                    },
                    memory_index: 0,
                };
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_fix(a0);
                    s.raw(a0);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.raw(a0);
                    s.f.i64_const(guest - width);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    match builtin {
                        Builtin::MemLoadI8 => {
                            s.f.i32_load8_s(memarg);
                            s.f.i64_extend_i32_s();
                        }
                        Builtin::MemLoadU8 => {
                            s.f.i32_load8_u(memarg);
                            s.f.i64_extend_i32_u();
                        }
                        Builtin::MemLoadI16 => {
                            s.f.i32_load16_s(memarg);
                            s.f.i64_extend_i32_s();
                        }
                        Builtin::MemLoadU16 => {
                            s.f.i32_load16_u(memarg);
                            s.f.i64_extend_i32_u();
                        }
                        Builtin::MemLoadI32 => {
                            s.f.i32_load(memarg);
                            s.f.i64_extend_i32_s();
                        }
                        _ => {
                            s.f.i32_load(memarg);
                            s.f.i64_extend_i32_u();
                        }
                    }
                    s.f.i64_const(1);
                    s.f.i64_shl();
                });
            }
            Builtin::MemLoadI64 => {
                let args: Vec<u32> = t.clone();
                self.f.block(BlockType::Result(ValType::I64));
                self.enter();
                self.cond_fix(a0);
                self.raw(a0);
                self.f.i64_const(0);
                self.f.i64_ge_s();
                self.raw(a0);
                self.f.i64_const(guest - 8);
                self.f.i64_le_s();
                self.f.i32_and();
                self.f.i32_and();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                let v = self.temp()?;
                self.raw(a0);
                self.f.i32_wrap_i64();
                self.f.i64_load(wasm_encoder::MemArg {
                    offset: 0,
                    align: 3,
                    memory_index: 0,
                });
                self.f.local_set(v);
                self.f.local_get(v);
                self.f.i64_const(1);
                self.f.i64_shl();
                self.f.i64_const(1);
                self.f.i64_shr_s();
                self.f.local_get(v);
                self.f.i64_eq();
                self.f.if_(BlockType::Result(ValType::I64));
                self.enter();
                self.f.local_get(v);
                self.f.i64_const(1);
                self.f.i64_shl();
                self.f.else_();
                self.emit_slow_call(id, &args);
                self.f.end();
                self.leave();
                self.temp_release(1);
                self.f.else_();
                self.emit_slow_call(id, &args);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
            }
            Builtin::MemStore8 | Builtin::MemStore16 | Builtin::MemStore32 | Builtin::MemStore64 => {
                let args: Vec<u32> = t.clone();
                let width: i64 = match builtin {
                    Builtin::MemStore8 => 1,
                    Builtin::MemStore16 => 2,
                    Builtin::MemStore32 => 4,
                    _ => 8,
                };
                let memarg = wasm_encoder::MemArg {
                    offset: 0,
                    align: match width {
                        1 => 0,
                        2 => 1,
                        4 => 2,
                        _ => 3,
                    },
                    memory_index: 0,
                };
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_both_fix(a0, a1);
                    s.raw(a0);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.raw(a0);
                    s.f.i64_const(guest - width);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.raw(a1);
                    match builtin {
                        Builtin::MemStore8 => {
                            s.f.i32_wrap_i64();
                            s.f.i32_store8(memarg);
                        }
                        Builtin::MemStore16 => {
                            s.f.i32_wrap_i64();
                            s.f.i32_store16(memarg);
                        }
                        Builtin::MemStore32 => {
                            s.f.i32_wrap_i64();
                            s.f.i32_store(memarg);
                        }
                        _ => {
                            s.f.i64_store(memarg);
                        }
                    }
                    s.f.i64_const(VAL_UNIT as i64);
                });
            }
            Builtin::MemCopy | Builtin::MemMove => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_fix(a0);
                    s.cond_fix(a1);
                    s.f.i32_and();
                    s.cond_fix(a2);
                    s.f.i32_and();
                    for v in [a0, a1, a2] {
                        s.raw(v);
                        s.f.i64_const(0);
                        s.f.i64_ge_s();
                        s.raw(v);
                        s.f.i64_const(guest);
                        s.f.i64_le_s();
                        s.f.i32_and();
                        s.f.i32_and();
                    }
                    s.raw(a0);
                    s.raw(a2);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.raw(a1);
                    s.raw(a2);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    s.raw(a2);
                    s.f.i32_wrap_i64();
                    s.f.memory_copy(0, 0);
                    s.f.i64_const(VAL_UNIT as i64);
                });
            }
            Builtin::MemSet => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_fix(a0);
                    s.cond_fix(a1);
                    s.f.i32_and();
                    s.cond_fix(a2);
                    s.f.i32_and();
                    s.raw(a0);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.raw(a0);
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.raw(a2);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.raw(a2);
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.f.i32_and();
                    s.f.i32_and();
                    s.f.i32_and();
                    s.raw(a0);
                    s.raw(a2);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.raw(a1);
                    s.f.i32_wrap_i64();
                    s.raw(a2);
                    s.f.i32_wrap_i64();
                    s.f.memory_fill(0);
                    s.f.i64_const(VAL_UNIT as i64);
                });
            }
            Builtin::MemCmp => {
                let args: Vec<u32> = t.clone();
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_fix(a0);
                    s.cond_fix(a1);
                    s.f.i32_and();
                    s.cond_fix(a2);
                    s.f.i32_and();
                    for v in [a0, a1, a2] {
                        s.raw(v);
                        s.f.i64_const(0);
                        s.f.i64_ge_s();
                        s.raw(v);
                        s.f.i64_const(guest);
                        s.f.i64_le_s();
                        s.f.i32_and();
                        s.f.i32_and();
                    }
                    s.raw(a0);
                    s.raw(a2);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.raw(a1);
                    s.raw(a2);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.raw(a1);
                    s.raw(a2);
                    s.f.call(s.helpers.mem_cmp);
                });
            }
            Builtin::MemInit => {
                let args: Vec<u32> = t.clone();
                // len in scratch for cond + fast path
                let len_t = self.temp()?;
                self.f.local_get(a1);
                self.f.i64_const(-7);
                self.f.i64_add();
                self.f.i32_wrap_i64();
                self.f.i64_load(wasm_encoder::MemArg {
                    offset: 8,
                    align: 3,
                    memory_index: 0,
                });
                self.f.local_set(len_t);
                self.emit_fast_slow(id, &args, |s| {
                    s.cond_fix(a0);
                    // heap bs header check
                    s.f.local_get(a1);
                    s.f.i64_const(7);
                    s.f.i64_and();
                    s.f.i64_const(7);
                    s.f.i64_eq();
                    s.f.local_get(a1);
                    s.f.i64_const(-7);
                    s.f.i64_add();
                    s.f.i32_wrap_i64();
                    s.f.i64_load(wasm_encoder::MemArg {
                        offset: 0,
                        align: 3,
                        memory_index: 0,
                    });
                    s.f.i64_const(HEAP_BYTESTRING as i64);
                    s.f.i64_eq();
                    s.f.i32_and();
                    s.f.i32_and();
                    s.raw(a0);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.raw(a0);
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                    s.f.i32_and();
                    s.f.local_get(len_t);
                    s.f.i64_const(0);
                    s.f.i64_ge_s();
                    s.f.i32_and();
                    s.raw(a0);
                    s.f.local_get(len_t);
                    s.f.i64_add();
                    s.f.i64_const(guest);
                    s.f.i64_le_s();
                    s.f.i32_and();
                }, |s| {
                    s.raw(a0);
                    s.f.i32_wrap_i64();
                    s.f.local_get(a1);
                    s.f.i64_const(9);
                    s.f.i64_add();
                    s.f.i32_wrap_i64();
                    s.f.local_get(len_t);
                    s.f.i32_wrap_i64();
                    s.f.memory_copy(0, 0);
                    s.f.i64_const(VAL_UNIT as i64);
                });
                self.temp_release(1);
            }
            _ => {
                self.emit_slow_call(id, &t);
            }
        }
        self.temp_sp = base_sp;
        Ok(())
    }

    /// Emit expr. tail=false: leaves one i64. tail=true: emits
    /// return/diverge only (leaves nothing).
    fn emit_expr(&mut self, e: &IrExpr, tail: bool) -> EResult<()> {
        let bump_g = BUMP_G;
        let bump_end_g = BUMP_END_G;
        match e {
            IrExpr::Var(v) => {
                self.emit_var(*v);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Fixnum(n) => {
                self.f.i64_const(n.wrapping_shl(1));
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Bool(b) => {
                self.f.i64_const(if *b { VAL_TRUE as i64 } else { VAL_FALSE as i64 });
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Unit => {
                self.f.i64_const(VAL_UNIT as i64);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Const(id) => {
                self.f.i64_const(self.const_vals[*id as usize]);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Error => {
                self.trap_call(E_ERROR);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::UnboundVar(_) => {
                self.trap_call(E_UNBOUND);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::BuiltinVal(b) => {
                self.f.i64_const(b.builtin_id() as i64);
                self.f.call(self.helpers.make_builtin);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::MakeClosure { func_id, captures } => {
                let dest = self.temp()?;
                self.emit_make_obj(*func_id, captures, TAG_CLOSURE as i64, dest, bump_g, bump_end_g)?;
                self.f.local_get(dest);
                self.f.i64_const(TAG_CLOSURE as i64);
                self.f.i64_or();
                self.temp_release(1);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::MakeDelay { func_id, captures } => {
                let dest = self.temp()?;
                self.emit_make_obj(*func_id, captures, TAG_DELAY as i64, dest, bump_g, bump_end_g)?;
                self.f.local_get(dest);
                self.f.i64_const(TAG_DELAY as i64);
                self.f.i64_or();
                self.temp_release(1);
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Let { local, rhs, body, .. } => {
                self.emit_expr(rhs, false)?;
                let l = self.locals[*local as usize];
                self.f.local_set(l);
                self.emit_expr(body, tail)?;
            }
            IrExpr::AddSteps { inner, .. } => self.emit_expr(inner, tail)?,
            IrExpr::Apply { func, arg } => {
                if tail {
                    self.emit_apply_tail(func, arg, bump_g, bump_end_g)?;
                } else {
                    self.emit_apply_value(func, arg, bump_g, bump_end_g)?;
                }
            }
            IrExpr::Force { expr } => {
                if let IrExpr::MakeDelay { func_id, captures } = &**expr {
                    // known delay: build obj, direct call
                    let dest = self.temp()?;
                    self.emit_make_obj(*func_id, captures, TAG_DELAY as i64, dest, bump_g, bump_end_g)?;
                    let widx = self.wasm_of(*func_id);
                    self.f.local_get(dest);
                    self.f.i64_const(16);
                    self.f.i64_add();
                    if tail {
                        self.f.return_call(widx);
                    } else {
                        self.f.call(widx);
                    }
                    self.temp_release(1);
                } else {
                    self.emit_expr(expr, false)?;
                    let d = self.temp()?;
                    self.f.local_set(d);
                    if tail {
                        self.emit_force_val_tail(d);
                    } else {
                        self.emit_force_val(d);
                    }
                    self.temp_release(1);
                }
            }
            IrExpr::SaturatedBuiltin { builtin, args, .. } => {
                self.emit_saturated(*builtin, args, bump_g, bump_end_g)?;
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::IfThenElse {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.emit_expr(cond, false)?;
                let c = self.temp()?;
                self.f.local_set(c);
                let bt = if tail {
                    BlockType::Empty
                } else {
                    BlockType::Result(ValType::I64)
                };
                self.f.local_get(c);
                self.f.i64_const(VAL_TRUE as i64);
                self.f.i64_eq();
                self.f.if_(bt);
                self.enter();
                self.emit_expr(then_branch, tail)?;
                self.f.else_();
                // cond==FALSE ? (else-branch of the TRUE test)
                self.f.local_get(c);
                self.f.i64_const(VAL_FALSE as i64);
                self.f.i64_eq();
                self.f.if_(bt);
                self.enter();
                self.emit_expr(else_branch, tail)?;
                self.f.else_();
                self.trap_branch(E_TYPE, tail);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.temp_release(1);
                if tail {
                    self.f.i64_const(0);
                    self.f.return_();
                }
            }
            IrExpr::ChooseList {
                list,
                nil_branch,
                cons_branch,
                ..
            } => {
                self.emit_expr(list, false)?;
                let l = self.temp()?;
                self.f.local_set(l);
                let bt = if tail {
                    BlockType::Empty
                } else {
                    BlockType::Result(ValType::I64)
                };
                self.f.block(bt);
                self.enter();
                // is heap list?
                self.f.local_get(l);
                self.f.i64_const(7);
                self.f.i64_and();
                self.f.i64_const(TAG_HEAP as i64);
                self.f.i64_eq();
                self.f.if_(bt);
                self.enter();
                self.f.local_get(l);
                self.f.i64_const(-7);
                self.f.i64_add();
                self.f.i32_wrap_i64();
                self.f.i64_load(wasm_encoder::MemArg {
                    offset: 0,
                    align: 3,
                    memory_index: 0,
                });
                self.f.i64_const(HEAP_LIST as i64);
                self.f.i64_eq();
                self.f.if_(bt);
                self.enter();
                // head == 0 ?
                self.f.local_get(l);
                self.f.i64_const(-7 + 16);
                self.f.i64_add();
                self.f.i32_wrap_i64();
                self.f.i64_load(wasm_encoder::MemArg {
                    offset: 0,
                    align: 3,
                    memory_index: 0,
                });
                self.f.i64_const(0);
                self.f.i64_eq();
                self.f.if_(bt);
                self.enter();
                self.emit_expr(nil_branch, tail)?;
                self.f.else_();
                self.emit_expr(cons_branch, tail)?;
                self.f.end();
                self.leave();
                self.f.else_();
                self.trap_branch(E_TYPE, tail);
                self.f.end();
                self.leave();
                self.f.else_();
                self.trap_branch(E_TYPE, tail);
                self.f.end();
                self.leave();
                self.f.end();
                self.leave();
                self.temp_release(1);
                if tail {
                    self.f.i64_const(0);
                    self.f.return_();
                }
            }
            IrExpr::Constr { tag, fields } => {
                self.emit_constr(*tag, fields, bump_g, bump_end_g)?;
                if tail {
                    self.f.return_();
                }
            }
            IrExpr::Case { scrutinee, branches } => {
                self.emit_case(scrutinee, branches, tail, bump_g, bump_end_g)?;
            }
            IrExpr::InlineCase { scrutinee, branches } => {
                self.emit_inline_case(scrutinee, branches, tail, bump_g, bump_end_g)?;
            }
            IrExpr::CallCaseTarget {
                func_id,
                env_captures,
                arg_vars,
            } => {
                self.emit_call_case_target(*func_id, env_captures, arg_vars, tail, bump_g, bump_end_g)?;
            }
            IrExpr::LoopContinue { args, .. } => {
                let params = self.loop_params.clone();
                let base_sp = self.temp_sp;
                let mut ts: Vec<u32> = Vec::with_capacity(args.len());
                for _ in 0..args.len() {
                    ts.push(self.temp()?);
                }
                for (i, a) in args.iter().enumerate() {
                    self.emit_expr(a, false)?;
                    let l = ts[i];
                    self.f.local_set(l);
                }
                for (i, p) in params.iter().enumerate() {
                    self.f.local_get(ts[i]);
                    self.f.local_set(*p);
                }
                self.temp_sp = base_sp;
                let depth = self.open - self.loop_open.expect("LoopContinue outside loop");
                self.f.br(depth);
            }
            IrExpr::CallLoop {
                func_id,
                env_captures,
                self_call,
                args,
                ..
            } => {
                self.emit_call_loop(*func_id, env_captures, *self_call, args, tail, bump_g, bump_end_g)?;
            }
        }
        Ok(())
    }

    fn emit_apply_value(
        &mut self,
        func: &IrExpr,
        arg: &IrExpr,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        if let IrExpr::MakeClosure { func_id, captures } = func {
            if !self.is_curry_stage(*func_id) {
                let dest = self.temp()?;
                self.emit_make_obj(*func_id, captures, TAG_CLOSURE as i64, dest, bump_g, bump_end_g)?;
                let widx = self.wasm_of(*func_id);
                self.f.local_get(dest);
                self.f.i64_const(16);
                self.f.i64_add();
                self.emit_expr(arg, false)?;
                self.f.call(widx);
                self.temp_release(1);
                return Ok(());
            }
        }
        self.emit_expr(func, false)?;
        let fl = self.temp()?;
        self.f.local_set(fl);
        self.emit_expr(arg, false)?;
        let al = self.temp()?;
        self.f.local_set(al);
        self.emit_apply_vals(fl, al);
        self.temp_release(2);
        Ok(())
    }

    fn emit_apply_tail(
        &mut self,
        func: &IrExpr,
        arg: &IrExpr,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        if let IrExpr::MakeClosure { func_id, captures } = func {
            if !self.is_curry_stage(*func_id) {
                let dest = self.temp()?;
                self.emit_make_obj(*func_id, captures, TAG_CLOSURE as i64, dest, bump_g, bump_end_g)?;
                let widx = self.wasm_of(*func_id);
                self.f.local_get(dest);
                self.f.i64_const(16);
                self.f.i64_add();
                self.emit_expr(arg, false)?;
                self.f.return_call(widx);
                self.temp_release(1);
                return Ok(());
            }
        }
        self.emit_expr(func, false)?;
        let fl = self.temp()?;
        self.f.local_set(fl);
        self.emit_expr(arg, false)?;
        let al = self.temp()?;
        self.f.local_set(al);
        self.emit_apply_vals_tail(fl, al);
        self.temp_release(2);
        Ok(())
    }

    fn emit_call_loop(
        &mut self,
        func_id: u32,
        env_captures: &[VarRef],
        self_call: bool,
        args: &[IrExpr],
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let base_sp = self.temp_sp;
        // env array (or self env)
        let env_local = if self_call && self.alias[func_id as usize] == self.cur_func {
            self.env_ptr_local
        } else {
            let e = self.temp()?;
            self.emit_env_array(env_captures, e, bump_g, bump_end_g)?;
            e
        };
        let mut ts: Vec<u32> = Vec::with_capacity(args.len());
        for _ in 0..args.len() {
            ts.push(self.temp()?);
        }
        for (i, a) in args.iter().enumerate() {
            self.emit_expr(a, false)?;
            let l = ts[i];
            self.f.local_set(l);
        }
        let widx = self.wasm_of(func_id);
        self.f.local_get(env_local);
        for t in &ts {
            self.f.local_get(*t);
        }
        if tail {
            self.f.return_call(widx);
        } else {
            self.f.call(widx);
        }
        self.temp_sp = base_sp;
        Ok(())
    }

    /// Allocate env array from captures; store ptr in `dest` (a temp).
    fn emit_env_array(
        &mut self,
        captures: &[VarRef],
        dest: u32,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        if captures.is_empty() {
            self.f.i64_const(0);
            self.f.local_set(dest);
            return Ok(());
        }
        self.emit_alloc_const(captures.len() as u64 * 8, dest, bump_g, bump_end_g);
        let tv = self.temp()?;
        for (i, c) in captures.iter().enumerate() {
            self.emit_var(*c);
            self.f.local_set(tv);
            self.store64(dest, i as i64 * 8, tv);
        }
        self.temp_release(1);
        Ok(())
    }

    fn emit_call_case_target(
        &mut self,
        func_id: u32,
        env_captures: &[VarRef],
        arg_vars: &[VarRef],
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let base_sp = self.temp_sp;
        let fields_t = self.temp()?;
        if arg_vars.is_empty() {
            self.f.i64_const(0);
            self.f.local_set(fields_t);
        } else {
            self.emit_alloc_const(arg_vars.len() as u64 * 8, fields_t, bump_g, bump_end_g);
            let tv = self.temp()?;
            for (i, v) in arg_vars.iter().enumerate() {
                self.emit_var(*v);
                self.f.local_set(tv);
                self.store64(fields_t, i as i64 * 8, tv);
            }
            self.temp_release(1);
        }
        if self.is_inlined(func_id) {
            self.emit_inline_target(func_id, env_captures, fields_t, 0, tail, bump_g, bump_end_g)?;
            self.temp_sp = base_sp;
            return Ok(());
        }
        let env_t = self.temp()?;
        self.emit_env_array(env_captures, env_t, bump_g, bump_end_g)?;
        let widx = self.wasm_of(func_id);
        self.f.local_get(env_t);
        self.f.local_get(fields_t);
        if tail {
            self.f.return_call(widx);
        } else {
            self.f.call(widx);
        }
        self.temp_sp = base_sp;
        Ok(())
    }

    /// Case fallback for excess fields (flen > arity): apply the
    /// branch body (inlined target frame, non-tail) to the first
    /// `arity` fields, then apply remaining fields one by one.
    /// flen < arity traps E_TYPE (partial application of a case
    /// branch is not materialized; the guest never under-applies).
    /// Caller is in the `flen != arity` else-branch of the direct
    /// test, inside a block of the caller's `tail` shape.
    fn emit_case_direct_fallback(
        &mut self,
        direct: &crate::ir::DirectCaseTarget,
        o: u32,
        flen_t: u32,
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let bt = if tail {
            BlockType::Empty
        } else {
            BlockType::Result(ValType::I64)
        };
        self.f.local_get(flen_t);
        self.f.i64_const(direct.arity as i64);
        self.f.i64_gt_s();
        self.f.if_(bt);
        self.enter();
        // env array in caller frame first
        let env_t = self.temp()?;
        self.emit_env_array(&direct.captures, env_t, bump_g, bump_end_g)?;
        let canon = self.alias[direct.func_id as usize];
        let tf = &self.ir.functions[canon as usize];
        let saved_locals = std::mem::replace(&mut self.locals, Vec::new());
        let saved_env = std::mem::replace(&mut self.env_locals, Vec::new());
        let saved_next = self.next_local;
        let saved_env_ptr = self.env_ptr_local;
        let mut new_locals: Vec<u32> = Vec::with_capacity(tf.num_locals as usize);
        for _ in 0..tf.num_locals {
            new_locals.push(self.fresh_local());
        }
        let mut new_env: Vec<u32> = Vec::with_capacity(tf.env_len as usize);
        for _ in 0..tf.env_len {
            new_env.push(self.fresh_local());
        }
        self.locals = new_locals;
        self.env_locals = new_env;
        self.env_ptr_local = env_t;
        for j in 0..direct.arity {
            let l = self.locals[j];
            self.load64_at(o, 24 + j as i64 * 8);
            self.f.local_set(l);
        }
        let r = self.temp()?;
        let body = &tf.body;
        self.emit_expr(body, false)?;
        self.f.local_set(r);
        self.locals = saved_locals;
        self.env_locals = saved_env;
        self.next_local = saved_next;
        self.env_ptr_local = saved_env_ptr;
        self.temp_release(1); // env_t
        // apply remaining fields j=arity..flen
        let j_t = self.temp()?;
        let ft = self.temp()?;
        self.f.i64_const(direct.arity as i64);
        self.f.local_set(j_t);
        self.f.block(BlockType::Empty);
        self.enter();
        self.f.loop_(BlockType::Empty);
        self.enter();
        self.f.local_get(j_t);
        self.f.local_get(flen_t);
        self.f.i64_ge_s();
        self.f.br_if(1);
        self.f.local_get(o);
        self.f.i64_const(24);
        self.f.i64_add();
        self.f.local_get(j_t);
        self.f.i64_const(8);
        self.f.i64_mul();
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg { offset: 0, align: 3, memory_index: 0 });
        self.f.local_set(ft);
        self.emit_apply_vals(r, ft);
        self.f.local_set(r);
        self.f.local_get(j_t);
        self.f.i64_const(1);
        self.f.i64_add();
        self.f.local_set(j_t);
        self.f.br(0);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
        self.temp_release(2); // j_t, ft (r released below)
        self.f.local_get(r);
        self.temp_release(1); // r
        if tail {
            self.f.return_();
        }
        self.f.else_();
        self.trap_branch(E_TYPE, tail);
        self.f.end();
        self.leave();
        Ok(())
    }

    /// Excess-fields case fallback for a non-inlined target:
    /// call the target on the first `arity` fields (fields ptr
    /// `o+24` already starts with them), then apply the remaining
    /// fields one by one. Caller is in the `flen > arity` branch.
    fn emit_case_excess(
        &mut self,
        direct: &crate::ir::DirectCaseTarget,
        o: u32,
        flen_t: u32,
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let env_t = self.temp()?;
        self.emit_env_array(&direct.captures, env_t, bump_g, bump_end_g)?;
        let widx = self.wasm_of(direct.func_id);
        self.f.local_get(env_t);
        self.f.local_get(o);
        self.f.i64_const(24);
        self.f.i64_add();
        self.f.call(widx);
        self.temp_release(1); // env_t
        let r = self.temp()?;
        self.f.local_set(r);
        let j_t = self.temp()?;
        let ft = self.temp()?;
        self.f.i64_const(direct.arity as i64);
        self.f.local_set(j_t);
        self.f.block(BlockType::Empty);
        self.enter();
        self.f.loop_(BlockType::Empty);
        self.enter();
        self.f.local_get(j_t);
        self.f.local_get(flen_t);
        self.f.i64_ge_s();
        self.f.br_if(1);
        self.f.local_get(o);
        self.f.i64_const(24);
        self.f.i64_add();
        self.f.local_get(j_t);
        self.f.i64_const(8);
        self.f.i64_mul();
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg { offset: 0, align: 3, memory_index: 0 });
        self.f.local_set(ft);
        self.emit_apply_vals(r, ft);
        self.f.local_set(r);
        self.f.local_get(j_t);
        self.f.i64_const(1);
        self.f.i64_add();
        self.f.local_set(j_t);
        self.f.br(0);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
        self.temp_release(2); // j_t, ft
        self.f.local_get(r);
        self.temp_release(1); // r
        if tail {
            self.f.return_();
        }
        Ok(())
    }

    /// Partial-fields case fallback for a non-inlined target
    /// (`flen < arity`): materialize the shared curry closure for
    /// the target and apply all fields (result stays a closure).
    fn emit_case_partial(
        &mut self,
        direct: &crate::ir::DirectCaseTarget,
        o: u32,
        flen_t: u32,
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let cur = self.temp()?;
        let canon = self.alias[direct.func_id as usize];
        self.emit_make_curry_obj(
            canon,
            direct.arity,
            direct.captures.len(),
            &direct.captures,
            cur,
            bump_g,
            bump_end_g,
        )?;
        self.f.local_get(cur);
        self.f.i64_const(TAG_CLOSURE as i64);
        self.f.i64_or();
        self.f.local_set(cur);
        self.f.local_get(cur);
        self.f.local_get(o);
        self.f.local_get(flen_t);
        self.f.call(self.helpers.case_fallback);
        self.temp_release(1);
        if tail {
            self.f.return_();
        }
        Ok(())
    }

    /// Generic case fallback: apply `fallback` value to each field.
    /// `o` = constr obj ptr temp, `flen_t` = temp. Value mode leaves
    /// result; tail mode returns via the loop exit.
    fn emit_case_fallback(
        &mut self,
        fallback: &IrExpr,
        o: u32,
        flen_t: u32,
        tail: bool,
    ) -> EResult<()> {
        self.emit_expr(fallback, false)?;
        let cur = self.temp()?;
        self.f.local_set(cur);
        self.f.local_get(cur);
        self.f.local_get(o);
        self.f.local_get(flen_t);
        let cf = self.helpers.case_fallback;
        self.f.call(cf);
        self.temp_release(1);
        if tail {
            self.f.return_();
        }
        Ok(())
    }

    fn emit_case(
        &mut self,
        scrutinee: &IrExpr,
        branches: &[crate::ir::IrCaseBranch],
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let base_sp = self.temp_sp;
        self.emit_expr(scrutinee, false)?;
        let s = self.temp()?;
        self.f.local_set(s);
        let o = self.temp()?;
        let bt = if tail {
            BlockType::Empty
        } else {
            BlockType::Result(ValType::I64)
        };
        self.f.block(bt);
        self.enter();
        // Resolve the constr object pointer `o` once, then dispatch
        // exactly once. (Previously the dispatch was emitted in all
        // three paths, triplicating every branch body.)
        // heap constr fast path?
        self.f.local_get(s);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(TAG_HEAP as i64);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(s);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i64_const(HEAP_CONSTR as i64);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(s);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.else_();
        // coerce
        self.f.local_get(s);
        self.f.i64_const(branches.len() as i64);
        self.f.call(self.helpers.case_coerce);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.end();
        self.leave();
        self.f.else_();
        self.f.local_get(s);
        self.f.i64_const(branches.len() as i64);
        self.f.call(self.helpers.case_coerce);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.end();
        self.leave();
        self.emit_case_dispatch(o, branches, tail, bump_g, bump_end_g)?;
        self.f.end();
        self.leave();
        self.temp_sp = base_sp;
        if tail {
            self.f.i64_const(0);
            self.f.return_();
        }
        Ok(())
    }

    fn emit_case_dispatch(
        &mut self,
        o: u32,
        branches: &[crate::ir::IrCaseBranch],
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        if branches.is_empty() {
            self.trap_branch(E_TYPE, tail);
            return Ok(());
        }
        let tag_t = self.temp()?;
        let flen_t = self.temp()?;
        self.load64_at(o, 8);
        self.f.local_set(tag_t);
        self.load64_at(o, 16);
        self.f.local_set(flen_t);
        // nested if chain on tag
        self.emit_case_branches(o, tag_t, flen_t, branches, 0, tail, bump_g, bump_end_g)?;
        self.temp_release(2);
        Ok(())
    }

    fn emit_case_branches(
        &mut self,
        o: u32,
        tag_t: u32,
        flen_t: u32,
        branches: &[crate::ir::IrCaseBranch],
        i: usize,
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let bt = if tail {
            BlockType::Empty
        } else {
            BlockType::Result(ValType::I64)
        };
        self.f.local_get(tag_t);
        self.f.i64_const(i as i64);
        self.f.i64_eq();
        self.f.if_(bt);
        self.enter();
        let branch = &branches[i];
        if let Some(direct) = &branch.direct {
            // if flen == arity -> direct else fallback
            self.f.local_get(flen_t);
            self.f.i64_const(direct.arity as i64);
            self.f.i64_eq();
            self.f.if_(bt);
            self.enter();
            if self.is_inlined(direct.func_id) {
                self.emit_inline_target(direct.func_id, &direct.captures, o, 24, tail, bump_g, bump_end_g)?;
            } else {
                // direct call with fields ptr o+24
                let env_t = self.temp()?;
                self.emit_env_array(&direct.captures, env_t, bump_g, bump_end_g)?;
                let widx = self.wasm_of(direct.func_id);
                self.f.local_get(env_t);
                self.f.local_get(o);
                self.f.i64_const(24);
                self.f.i64_add();
                if tail {
                    self.f.return_call(widx);
                } else {
                    self.f.call(widx);
                }
                self.temp_release(1);
            }
            self.f.else_();
            if self.is_inlined(direct.func_id) {
                self.emit_case_direct_fallback(direct, o, flen_t, tail, bump_g, bump_end_g)?;
            } else {
                // flen > arity: call target + apply rest.
                // flen < arity: shared curry closure + apply fields.
                self.f.local_get(flen_t);
                self.f.i64_const(direct.arity as i64);
                self.f.i64_gt_s();
                self.f.if_(bt);
                self.enter();
                self.emit_case_excess(direct, o, flen_t, tail, bump_g, bump_end_g)?;
                self.f.else_();
                self.emit_case_partial(direct, o, flen_t, tail, bump_g, bump_end_g)?;
                self.f.end();
                self.leave();
            }
            self.f.end();
            self.leave();
        } else {
            self.emit_case_fallback(&branch.fallback, o, flen_t, tail)?;
        }
        self.f.else_();
        if i + 1 < branches.len() {
            self.emit_case_branches(o, tag_t, flen_t, branches, i + 1, tail, bump_g, bump_end_g)?;
        } else {
            self.trap_branch(E_TYPE, tail);
        }
        self.f.end();
        self.leave();
        Ok(())
    }

    /// Inline a CaseTarget body: fields from constr at `o`.
    fn emit_inline_target(
        &mut self,
        func_id: u32,
        captures: &[VarRef],
        o: u32,
        base_off: i64,
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let canon = self.alias[func_id as usize];
        let tf = &self.ir.functions[canon as usize];
        // env array in caller frame first
        let env_t = self.temp()?;
        self.emit_env_array(captures, env_t, bump_g, bump_end_g)?;
        // save frame
        let saved_locals = std::mem::replace(&mut self.locals, Vec::new());
        let saved_env = std::mem::replace(&mut self.env_locals, Vec::new());
        let saved_next = self.next_local;
        let saved_env_ptr = self.env_ptr_local;
        // allocate target frame locals
        let arity = match tf.kind {
            FuncKind::CaseTarget(a) => a,
            _ => 0,
        };
        let mut new_locals: Vec<u32> = Vec::with_capacity(tf.num_locals as usize);
        for _ in 0..tf.num_locals {
            new_locals.push(self.fresh_local());
        }
        let mut new_env: Vec<u32> = Vec::with_capacity(tf.env_len as usize);
        for _ in 0..tf.env_len {
            new_env.push(self.fresh_local());
        }
        self.locals = new_locals;
        self.env_locals = new_env;
        self.env_ptr_local = env_t;
        // load fields into locals 0..arity
        for j in 0..arity {
            let l = self.locals[j];
            self.load64_at(o, base_off + j as i64 * 8);
            self.f.local_set(l);
        }
        let body = &tf.body;
        self.emit_expr(body, tail)?;
        self.locals = saved_locals;
        self.env_locals = saved_env;
        self.next_local = saved_next;
        self.env_ptr_local = saved_env_ptr;
        self.temp_release(1);
        Ok(())
    }

    fn emit_inline_case(
        &mut self,
        scrutinee: &IrExpr,
        branches: &[crate::ir::InlineCaseBranch],
        tail: bool,
        bump_g: u32,
        bump_end_g: u32,
    ) -> EResult<()> {
        let base_sp = self.temp_sp;
        self.emit_expr(scrutinee, false)?;
        let s = self.temp()?;
        self.f.local_set(s);
        let o = self.temp()?;
        let bt = if tail {
            BlockType::Empty
        } else {
            BlockType::Result(ValType::I64)
        };
        self.f.block(bt);
        self.enter();
        // Resolve `o` once, dispatch once (see emit_case).
        self.f.local_get(s);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(TAG_HEAP as i64);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(s);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg {
            offset: 0,
            align: 3,
            memory_index: 0,
        });
        self.f.i64_const(HEAP_CONSTR as i64);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.enter();
        self.f.local_get(s);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.else_();
        self.f.local_get(s);
        self.f.i64_const(branches.len() as i64);
        self.f.call(self.helpers.case_coerce);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.end();
        self.leave();
        self.f.else_();
        self.f.local_get(s);
        self.f.i64_const(branches.len() as i64);
        self.f.call(self.helpers.case_coerce);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        self.f.end();
        self.leave();
        self.emit_inline_dispatch(o, branches, tail)?;
        self.f.end();
        self.leave();
        self.temp_sp = base_sp;
        let _ = bump_g;
        let _ = bump_end_g;
        if tail {
            self.f.i64_const(0);
            self.f.return_();
        }
        Ok(())
    }

    fn emit_inline_dispatch(
        &mut self,
        o: u32,
        branches: &[crate::ir::InlineCaseBranch],
        tail: bool,
    ) -> EResult<()> {
        if branches.is_empty() {
            self.trap_branch(E_TYPE, tail);
            return Ok(());
        }
        let tag_t = self.temp()?;
        let flen_t = self.temp()?;
        self.load64_at(o, 8);
        self.f.local_set(tag_t);
        self.load64_at(o, 16);
        self.f.local_set(flen_t);
        self.emit_inline_branches(o, tag_t, flen_t, branches, 0, tail)?;
        self.temp_release(2);
        Ok(())
    }

    fn emit_inline_branches(
        &mut self,
        o: u32,
        tag_t: u32,
        flen_t: u32,
        branches: &[crate::ir::InlineCaseBranch],
        i: usize,
        tail: bool,
    ) -> EResult<()> {
        let bt = if tail {
            BlockType::Empty
        } else {
            BlockType::Result(ValType::I64)
        };
        self.f.local_get(tag_t);
        self.f.i64_const(i as i64);
        self.f.i64_eq();
        self.f.if_(bt);
        self.enter();
        let branch = &branches[i];
        self.f.local_get(flen_t);
        self.f.i64_const(branch.field_locals.len() as i64);
        self.f.i64_eq();
        self.f.if_(bt);
        self.enter();
        for (j, loc) in branch.field_locals.iter().enumerate() {
            let l = self.locals[*loc as usize];
            self.load64_at(o, 24 + j as i64 * 8);
            self.f.local_set(l);
        }
        self.emit_expr(&branch.body, tail)?;
        self.f.else_();
        // flen != arity: excess fields continue application of the
        // branch body result; missing fields trap E_TYPE.
        self.f.local_get(flen_t);
        self.f.i64_const(branch.field_locals.len() as i64);
        self.f.i64_gt_s();
        self.f.if_(bt);
        self.enter();
        for (j, loc) in branch.field_locals.iter().enumerate() {
            let l = self.locals[*loc as usize];
            self.load64_at(o, 24 + j as i64 * 8);
            self.f.local_set(l);
        }
        let r = self.temp()?;
        self.emit_expr(&branch.body, false)?;
        self.f.local_set(r);
        let j_t = self.temp()?;
        let ft = self.temp()?;
        self.f.i64_const(branch.field_locals.len() as i64);
        self.f.local_set(j_t);
        self.f.block(BlockType::Empty);
        self.enter();
        self.f.loop_(BlockType::Empty);
        self.enter();
        self.f.local_get(j_t);
        self.f.local_get(flen_t);
        self.f.i64_ge_s();
        self.f.br_if(1);
        self.f.local_get(o);
        self.f.i64_const(24);
        self.f.i64_add();
        self.f.local_get(j_t);
        self.f.i64_const(8);
        self.f.i64_mul();
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_load(wasm_encoder::MemArg { offset: 0, align: 3, memory_index: 0 });
        self.f.local_set(ft);
        self.emit_apply_vals(r, ft);
        self.f.local_set(r);
        self.f.local_get(j_t);
        self.f.i64_const(1);
        self.f.i64_add();
        self.f.local_set(j_t);
        self.f.br(0);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
        self.temp_release(2);
        self.f.local_get(r);
        self.temp_release(1);
        if tail {
            self.f.return_();
        }
        self.f.else_();
        self.trap_branch(E_TYPE, tail);
        self.f.end();
        self.leave();
        self.f.end();
        self.leave();
        self.f.else_();
        if i + 1 < branches.len() {
            self.emit_inline_branches(o, tag_t, flen_t, branches, i + 1, tail)?;
        } else {
            self.trap_branch(E_TYPE, tail);
        }
        self.f.end();
        self.leave();
        Ok(())
    }
}

const TAG_CLOSURE: u64 = 3;
const TAG_DELAY: u64 = 5;
const TAG_HEAP: u64 = 7;
// Global indices (fixed order in the module).
const BUMP_G: u32 = 0;
const BUMP_END_G: u32 = 1;
const WATERMARK_G: u32 = 2;
const ERR_G: u32 = 3;
const ROOT_G: u32 = 4;
const INIT_G: u32 = 5;
const TICK_G: u32 = 6;
const FB_G: u32 = 7;
const KEYDOWN_G: u32 = 8;
const KEYUP_G: u32 = 9;
const KEYMASK_G: u32 = 10;

fn memarg(align: u32) -> wasm_encoder::MemArg {
    wasm_encoder::MemArg {
        offset: 0,
        align,
        memory_index: 0,
    }
}
fn h_load64(f: &mut FB, base: u32, off: i64) {
    f.local_get(base);
    f.i64_const(off);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
}
fn h_store64(f: &mut FB, base: u32, off: i64, val: u32) {
    f.local_get(base);
    f.i64_const(off);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(val);
    f.i64_store(memarg(3));
}
fn h_trap(f: &mut FB, trap_idx: u32, code: i32) {
    f.i32_const(code);
    f.call(trap_idx);
}
/// load u32 limb at ptr+i*4 (i in local)
fn h_load_limb(f: &mut FB, ptr: u32, i: u32) {
    f.local_get(ptr);
    f.local_get(i);
    f.i64_const(4);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
}
/// load u32 limb at ptr+idx*4 (constant idx)
fn h_load_limb_at(f: &mut FB, ptr: u32, idx: i64) {
    f.local_get(ptr);
    f.i64_const(idx * 4);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
}
/// store u32 limb (v in local) at ptr+idx*4 (constant idx)
fn h_store_limb_at(f: &mut FB, ptr: u32, idx: i64, v: u32) {
    f.local_get(ptr);
    f.i64_const(idx * 4);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(v);
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
}
fn h_store_limb0(f: &mut FB, ptr: u32, i: u32) {
    f.local_get(ptr);
    f.local_get(i);
    f.i64_const(4);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0);
    f.i32_store(memarg(2));
}
fn h_store_limb(f: &mut FB, ptr: u32, i: u32, v: u32) {
    // v is an i64 local holding a u32 limb value; wrap on store.
    f.local_get(ptr);
    f.local_get(i);
    f.i64_const(4);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(v);
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
}

fn helper_alloc(trap_idx: u32) -> FB {
    // (bytes i64) -> i64 ; locals: 0=bytes,1=aligned,2=ptr,3=next,4=delta_pages
    // Grows linear memory (16 MiB chunks) when the bump arena is
    // exhausted; traps E_OVERFLOW only past MAX_MEMORY_PAGES.
    let mut f = FB::new(vec![(4, ValType::I64)]);
    f.local_get(0);
    f.i64_const(7);
    f.i64_add();
    f.i64_const(-8);
    f.i64_and();
    f.local_set(1);
    f.global_get(BUMP_G);
    f.local_set(2);
    f.local_get(2);
    f.local_get(1);
    f.i64_add();
    f.local_set(3);
    f.local_get(3);
    f.global_get(BUMP_END_G);
    f.i64_le_u();
    f.if_(BlockType::Empty);
    f.local_get(3);
    f.global_set(BUMP_G);
    f.else_();
    // delta = ceil((next - bump_end) / PAGE), minimum 256 pages (16 MiB)
    f.local_get(3);
    f.global_get(BUMP_END_G);
    f.i64_sub();
    f.i64_const(PAGE as i64 - 1);
    f.i64_add();
    f.i64_const(PAGE as i64);
    f.i64_div_u();
    f.local_set(4);
    f.local_get(4);
    f.i64_const(256);
    f.i64_lt_u();
    f.if_(BlockType::Empty);
    f.i64_const(256);
    f.local_set(4);
    f.end();
    f.local_get(4);
    f.i32_wrap_i64();
    f.memory_grow(0);
    f.i32_const(-1);
    f.i32_eq();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_OVERFLOW);
    f.drop();
    f.end();
    // bump_end += delta * PAGE
    f.global_get(BUMP_END_G);
    f.local_get(4);
    f.i64_const(PAGE as i64);
    f.i64_mul();
    f.i64_add();
    f.global_set(BUMP_END_G);
    f.local_get(3);
    f.global_set(BUMP_G);
    f.end();
    f.local_get(2);
    f
}

fn helper_trap() -> FB {
    let mut f = FB::new([]);
    f.local_get(0);
    f.i64_extend_i32_u();
    f.global_set(ERR_G);
    f.unreachable();
    f
}

fn helper_arity_of() -> FB {
    // (id i64) -> i64 via generated if-chain over arity groups.
    let mut f = FB::new([]);
    // collect ids by arity
    let mut by_arity: Vec<(i64, Vec<i64>)> = vec![(1, vec![]), (2, vec![]), (3, vec![]), (4, vec![]), (6, vec![])];
    for id in 0..=157u32 {
        let b = Builtin::from_builtin_id(id).unwrap();
        let a = b.arity() as i64;
        by_arity.iter_mut().find(|(x, _)| *x == a).unwrap().1.push(id as i64);
    }
    // nested: if (id in group1) 1 else if group2 ...
    let mut open = 0usize;
    for (arity, ids) in &by_arity {
        // cond: (id==a)||(id==b)||...
        for (k, id) in ids.iter().enumerate() {
            f.local_get(0);
            f.i64_const(*id);
            f.i64_eq();
            if k > 0 {
                f.i32_or();
            }
        }
        f.if_(BlockType::Result(ValType::I64));
        open += 1;
        f.i64_const(*arity);
        f.else_();
    }
    f.i64_const(0);
    for _ in 0..open {
        f.end();
    }
    f
}

fn helper_make_builtin(alloc_idx: u32) -> FB {
    // (id) -> Val ; locals 1=forces,2=obj,3=idcopy
    // Layout: [8][id][forces][nargs][args...]  (80 bytes capacity)
    let mut f = FB::new(vec![(3, ValType::I64)]);
    f.local_get(0);
    f.local_set(3);
    f.i64_const(0);
    f.local_set(1);
    for id in 0..=157u32 {
        let b = Builtin::from_builtin_id(id).unwrap();
        let fc = b.force_count() as i64;
        if fc > 0 {
            f.local_get(3);
            f.i64_const(id as i64);
            f.i64_eq();
            f.if_(BlockType::Empty);
            f.i64_const(fc);
            f.local_set(1);
            f.end();
        }
    }
    f.i64_const(80);
    f.call(alloc_idx);
    f.local_set(2);
    // [obj+0]=8, [obj+8]=id, [obj+16]=forces, [obj+24]=0
    f.local_get(2);
    f.i32_wrap_i64();
    f.i64_const(HEAP_PARTIAL_BUILTIN as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 2, 8, 3);
    h_store64(&mut f, 2, 16, 1);
    f.local_get(2);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(2);
    f.i64_const(7);
    f.i64_or();
    f
}

fn helper_to_mag(trap_idx: u32) -> FB {
    // (val, out) -> (sign, n) ; locals 2=v,3=mag,4=sign,5=n,6=obj
    let mut f = FB::new(vec![(5, ValType::I64)]);
    // if fixnum
    f.local_get(0);
    f.i64_const(1);
    f.i64_and();
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(1);
    f.i64_shr_s();
    f.local_set(2);
    // sign = (v>0) - (v<0)
    f.local_get(2);
    f.i64_const(0);
    f.i64_gt_s();
    f.local_get(2);
    f.i64_const(0);
    f.i64_lt_s();
    f.i32_sub();
    f.i64_extend_i32_s();
    f.local_set(4);
    f.local_get(2);
    f.i64_const(0);
    f.i64_ge_s();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(2);
    f.else_();
    f.local_get(2);
    f.i64_const(-1);
    f.i64_mul();
    f.end();
    f.local_set(3);
    f.i64_const(0);
    f.local_set(5);
    // limb0 if mag!=0
    f.local_get(3);
    f.i64_const(0);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i32_wrap_i64();
    f.local_get(3);
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
    f.i64_const(1);
    f.local_set(5);
    f.end();
    // limb1 if mag>>32 !=0
    f.local_get(3);
    f.i64_const(32);
    f.i64_shr_u();
    f.i64_const(0);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i64_const(4);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(3);
    f.i64_const(32);
    f.i64_shr_u();
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
    f.i64_const(2);
    f.local_set(5);
    f.end();
    f.local_get(4);
    f.local_get(5);
    f.return_();
    f.else_();
    f.end();
    // heap bigint?
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(6);
    h_load64(&mut f, 6, 0);
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 6, 8);
    f.local_set(4);
    h_load64(&mut f, 6, 16);
    f.local_set(5);
    f.local_get(5);
    f.i64_const(MAX_MAG_LIMBS as i64);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_OVERFLOW);
    f.drop();
    f.end();
    // memory.copy(out, obj+24, n*4)
    f.local_get(1);
    f.i32_wrap_i64();
    f.local_get(6);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(5);
    f.i64_const(4);
    f.i64_mul();
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    f.local_get(4);
    f.local_get(5);
    f.return_();
    f.else_();
    h_trap(&mut f, trap_idx, E_NOT_INT);
    f.drop();
    f.end();
    f.else_();
    h_trap(&mut f, trap_idx, E_NOT_INT);
    f.drop();
    f.end();
    f.i64_const(0);
    f.i64_const(0);
    f
}

fn helper_from_mag(alloc_idx: u32, trap_idx: u32) -> FB {
    // (sign, ptr, n) -> Val ; locals 3=n2,4=u,5=obj,6=tmp,7=tmp2
    let mut f = FB::new(vec![(5, ValType::I64)]);
    f.local_get(2);
    f.local_set(3);
    // trim loop
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(3);
    f.i64_const(0);
    f.i64_le_s();
    f.br_if(1);
    f.local_get(3);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(6);
    h_load_limb(&mut f, 1, 6);
    f.i32_eqz();
    f.if_(BlockType::Empty);
    f.local_get(3);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(3);
    f.else_();
    f.br(2);
    f.end();
    f.br(0);
    f.end();
    f.end();
    // n2==0 -> 0
    f.local_get(3);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    // n2==1 -> fixnum sign*limb
    f.local_get(3);
    f.i64_const(1);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.local_set(6);
    h_load_limb(&mut f, 1, 6);
    f.i64_extend_i32_u();
    f.local_set(6);
    f.local_get(0);
    f.local_get(6);
    f.i64_mul();
    f.i64_const(1);
    f.i64_shl();
    f.return_();
    f.end();
    // n2==2 fits?
    f.local_get(3);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.local_set(6);
    h_load_limb(&mut f, 1, 6);
    f.i64_extend_i32_u();
    f.local_set(4);
    f.i64_const(1);
    f.local_set(6);
    h_load_limb(&mut f, 1, 6);
    f.i64_extend_i32_u();
    f.local_set(6);
    f.local_get(4);
    f.local_get(6);
    f.i64_const(32);
    f.i64_shl();
    f.i64_or();
    f.local_set(4);
    // sign>0 && u<=MAX ? (u is an unsigned magnitude: compare unsigned
    // so u >= 2^63 does not wrap negative and pass the signed check)
    f.local_get(0);
    f.i64_const(0);
    f.i64_gt_s();
    f.local_get(4);
    f.i64_const(MAX_FIXNUM);
    f.i64_le_u();
    f.i32_and();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.i64_const(1);
    f.i64_shl();
    f.return_();
    f.end();
    f.local_get(0);
    f.i64_const(0);
    f.i64_lt_s();
    f.local_get(4);
    f.i64_const(1i64 << 62);
    f.i64_le_u();
    f.i32_and();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.i64_const(-1);
    f.i64_mul();
    f.i64_const(1);
    f.i64_shl();
    f.return_();
    f.end();
    f.end();
    // heap alloc: 24 + n2*4
    f.local_get(3);
    f.i64_const(4);
    f.i64_mul();
    f.i64_const(24);
    f.i64_add();
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 5, 8, 0);
    h_store64(&mut f, 5, 16, 3);
    f.local_get(5);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(1);
    f.i32_wrap_i64();
    f.local_get(3);
    f.i64_const(4);
    f.i64_mul();
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    let _ = trap_idx;
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f
}

fn helper_int_to_i64(trap_idx: u32) -> FB {
    // (v) -> i64 ; locals 1=obj,2=sign,3=n,4=u,5=z(const0 holder use direct)
    let mut f = FB::new(vec![(4, ValType::I64)]);
    f.local_get(0);
    f.i64_const(1);
    f.i64_and();
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(1);
    f.i64_shr_s();
    f.return_();
    f.end();
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(1);
    h_load64(&mut f, 1, 0);
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 1, 8);
    f.local_set(2);
    h_load64(&mut f, 1, 16);
    f.local_set(3);
    // n==0
    f.local_get(3);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    // n==1
    f.local_get(3);
    f.i64_const(1);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.local_set(4);
    f.local_get(2);
    f.local_get(4);
    f.i64_mul();
    f.return_();
    f.end();
    // n==2
    f.local_get(3);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.local_set(4);
    f.local_get(1);
    f.i64_const(28);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.i64_const(32);
    f.i64_shl();
    f.local_get(4);
    f.i64_or();
    f.local_set(4);
    f.local_get(2);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.i64_const(i64::MAX);
    f.i64_gt_u();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_NOT_INT);
        f.return_();
    f.end();
    f.local_get(4);
    f.return_();
    f.else_();
    // sign<0: u <= 2^63
    f.local_get(4);
    f.i64_const(-1);
    f.i64_mul();
    f.return_();
    f.end();
    f.end();
    h_trap(&mut f, trap_idx, E_NOT_INT);
        f.return_();
    f.else_();
    h_trap(&mut f, trap_idx, E_NOT_INT);
        f.return_();
    f.end();
    f.else_();
    h_trap(&mut f, trap_idx, E_NOT_INT);
        f.return_();
    f.end();
    f.i64_const(0);
    f
}

fn helper_bi_from_i64(alloc_idx: u32) -> FB {
    // (raw i64) -> Val ; locals 1=sign,2=mag,3=obj
    let mut f = FB::new(vec![(3, ValType::I64)]);
    f.local_get(0);
    f.i64_const(MIN_FIXNUM);
    f.i64_ge_s();
    f.local_get(0);
    f.i64_const(MAX_FIXNUM);
    f.i64_le_s();
    f.i32_and();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(1);
    f.i64_shl();
    f.return_();
    f.end();
    f.local_get(0);
    f.i64_const(0);
    f.i64_gt_s();
    f.local_get(0);
    f.i64_const(0);
    f.i64_lt_s();
    f.i32_sub();
    f.i64_extend_i32_s();
    f.local_set(1);
    f.local_get(0);
    f.i64_const(0);
    f.i64_ge_s();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(0);
    f.else_();
    f.local_get(0);
    f.i64_const(-1);
    f.i64_mul();
    f.end();
    f.local_set(2);
    f.i64_const(32);
    f.call(alloc_idx);
    f.local_set(3);
    f.local_get(3);
    f.i32_wrap_i64();
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 3, 8, 1);
    f.local_get(3);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(2);
    f.i64_store(memarg(3));
    f.local_get(3);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(2);
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
    f.local_get(3);
    f.i64_const(28);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(2);
    f.i64_const(32);
    f.i64_shr_u();
    f.i32_wrap_i64();
    f.i32_store(memarg(2));
    f.local_get(3);
    f.i64_const(7);
    f.i64_or();
    f
}

fn trim_mag(f: &mut FB, ptr: u32, n_local: u32, idx_local: u32) {
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(n_local);
    f.i64_const(0);
    f.i64_le_s();
    f.br_if(1);
    f.local_get(n_local);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(idx_local);
    h_load_limb(f, ptr, idx_local);
    f.i32_eqz();
    f.if_(BlockType::Empty);
    f.local_get(n_local);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(n_local);
    f.else_();
    f.br(2);
    f.end();
    f.br(0);
    f.end();
    f.end();
}

fn helper_mag_cmp() -> FB {
    // (ap,an,bp,bn) -> i64 ; locals 4=an2,5=bn2,6=i,7=la,8=lb,9=idx
    let mut f = FB::new(vec![(6, ValType::I64)]);
    f.local_get(1);
    f.local_set(4);
    f.local_get(3);
    f.local_set(5);
    trim_mag(&mut f, 0, 4, 9);
    trim_mag(&mut f, 2, 5, 9);
    f.local_get(4);
    f.local_get(5);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.local_get(5);
    f.i64_gt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(1);
    f.else_();
    f.i64_const(-1);
    f.end();
    f.return_();
    f.end();
    f.local_get(4);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.i64_const(0);
    f.i64_le_s();
    f.br_if(1);
    f.local_get(6);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(6);
    h_load_limb(&mut f, 0, 6);
    f.i64_extend_i32_u();
    f.local_set(7);
    h_load_limb(&mut f, 2, 6);
    f.i64_extend_i32_u();
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(7);
    f.local_get(8);
    f.i64_gt_u();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(1);
    f.else_();
    f.i64_const(-1);
    f.end();
    f.return_();
    f.end();
    f.br(0);
    f.end();
    f.end();
    f.i64_const(0);
    f
}

fn helper_mag_add() -> FB {
    // (ap,an,bp,bn,out) -> n ; locals 5=maxn,6=carry,7=i,8=a,9=b,10=sum
    let mut f = FB::new(vec![(6, ValType::I64)]);
    f.local_get(1);
    f.local_get(3);
    f.i64_gt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(1);
    f.else_();
    f.local_get(3);
    f.end();
    f.local_set(5);
    f.i64_const(0);
    f.local_set(6);
    f.i64_const(0);
    f.local_set(7);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(7);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    // a = i<an ? limb(ap,i):0
    f.local_get(7);
    f.local_get(1);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    h_load_limb(&mut f, 0, 7);
    f.i64_extend_i32_u();
    f.else_();
    f.i64_const(0);
    f.end();
    f.local_set(8);
    f.local_get(7);
    f.local_get(3);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    h_load_limb(&mut f, 2, 7);
    f.i64_extend_i32_u();
    f.else_();
    f.i64_const(0);
    f.end();
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.i64_add();
    f.local_get(6);
    f.i64_add();
    f.local_set(10);
    h_store_limb(&mut f, 4, 7, 10);
    f.local_get(10);
    f.i64_const(32);
    f.i64_shr_u();
    f.local_set(6);
    f.local_get(7);
    f.i64_const(1);
    f.i64_add();
    f.local_set(7);
    f.br(0);
    f.end();
    f.end();
    f.local_get(6);
    f.i64_const(0);
    f.i64_ne();
    f.if_(BlockType::Result(ValType::I64));
    h_store_limb(&mut f, 4, 5, 6);
    f.local_get(5);
    f.i64_const(1);
    f.i64_add();
    f.else_();
    f.local_get(5);
    f.end();
    f
}

fn helper_mag_sub() -> FB {
    // (ap,an,bp,bn,out) -> n(an) ; locals 5=borrow,6=i,7=a,8=b,9=t
    let mut f = FB::new(vec![(5, ValType::I64)]);
    f.i64_const(0);
    f.local_set(5);
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(1);
    f.i64_ge_s();
    f.br_if(1);
    h_load_limb(&mut f, 0, 6);
    f.i64_extend_i32_u();
    f.local_set(7);
    f.local_get(6);
    f.local_get(3);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    h_load_limb(&mut f, 2, 6);
    f.i64_extend_i32_u();
    f.else_();
    f.i64_const(0);
    f.end();
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_sub();
    f.local_get(5);
    f.i64_sub();
    f.local_set(9);
    f.local_get(9);
    f.i64_const(0);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.local_get(9);
    f.i64_const(4294967296);
    f.i64_add();
    f.local_set(9);
    f.i64_const(1);
    f.local_set(5);
    f.else_();
    f.i64_const(0);
    f.local_set(5);
    f.end();
    h_store_limb(&mut f, 4, 6, 9);
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.local_get(1);
    f
}

fn helper_mag_mul() -> FB {
    // (ap,an,bp,bn,out) -> an+bn
    // locals 5=i,6=j,7=carry,8=cur,9=t,10=idx,11=k,12=total
    let mut f = FB::new(vec![(8, ValType::I64)]);
    f.local_get(1);
    f.local_get(3);
    f.i64_add();
    f.local_set(12);
    // zero out[0..total]
    f.i64_const(0);
    f.local_set(11);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(11);
    f.local_get(12);
    f.i64_ge_s();
    f.br_if(1);
    h_store_limb0(&mut f, 4, 11);
    f.local_get(11);
    f.i64_const(1);
    f.i64_add();
    f.local_set(11);
    f.br(0);
    f.end();
    f.end();
    // i loop
    f.i64_const(0);
    f.local_set(5);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(5);
    f.local_get(1);
    f.i64_ge_s();
    f.br_if(1);
    f.i64_const(0);
    f.local_set(7);
    f.i64_const(0);
    f.local_set(6);
    // j loop (nested block inside outer loop: br_if depths: inner block=2? )
    // Structure: outer block($ob=depth2 from inner) -> loop($ol) -> block($ib) -> loop($il)
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(3);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(5);
    f.local_get(6);
    f.i64_add();
    f.local_set(10);
    h_load_limb(&mut f, 4, 10);
    f.i64_extend_i32_u();
    f.local_set(8);
    h_load_limb(&mut f, 0, 5);
    f.i64_extend_i32_u();
    h_load_limb(&mut f, 2, 6);
    f.i64_extend_i32_u();
    f.i64_mul();
    f.local_get(8);
    f.i64_add();
    f.local_get(7);
    f.i64_add();
    f.local_set(9);
    h_store_limb(&mut f, 4, 10, 9);
    f.local_get(9);
    f.i64_const(32);
    f.i64_shr_u();
    f.local_set(7);
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    // out[i+bn] = carry
    f.local_get(5);
    f.local_get(3);
    f.i64_add();
    f.local_set(10);
    h_store_limb(&mut f, 4, 10, 7);
    f.local_get(5);
    f.i64_const(1);
    f.i64_add();
    f.local_set(5);
    f.br(0);
    f.end();
    f.end();
    f.local_get(12);
    f
}

fn helper_mag_divmod(mag_cmp_idx: u32, mag_sub_idx: u32, trap_idx: u32) -> FB {
    // (ap,an,bp,bn,qout,rout) -> (qn, rn)
    // locals: 6=an2,7=bn2,8=bit,9=k,10=carry,11=abit,12=tmp,13=bl,14=x,15=cmp (all i64)
    let mut f = FB::new(vec![(10, ValType::I64)]);
    f.local_get(1);
    f.local_set(6);
    f.local_get(3);
    f.local_set(7);
    trim_mag(&mut f, 0, 6, 9);
    trim_mag(&mut f, 2, 7, 9);
    // bn==0 trap
    f.local_get(7);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_DIV_ZERO);
    f.drop();
    f.end();
    // zero qout[0..an2], rout[0..bn2+1]
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(6);
    f.i64_ge_s();
    f.br_if(1);
    h_store_limb0(&mut f, 4, 9);
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(7);
    f.i64_const(1);
    f.i64_add();
    f.i64_ge_s();
    f.br_if(1);
    h_store_limb0(&mut f, 5, 9);
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    // if an2 < bn2 || (== && cmp<0): rout = a[0..an2]; return (0, an2)
    // cmp = mag_cmp(ap,an2,bp,bn2) when an2==bn2 else an2-bn2 sign... compute flag in local 15
    f.i64_const(0);
    f.local_set(15);
    f.local_get(6);
    f.local_get(7);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.i64_const(1);
    f.local_set(15);
    f.else_();
    f.local_get(6);
    f.local_get(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(6);
    f.local_get(2);
    f.local_get(7);
    f.call(mag_cmp_idx);
    f.local_set(15);
    f.local_get(15);
    f.i64_const(0);
    f.i64_lt_s();
    f.i64_extend_i32_u();
    f.local_set(15);
    f.end();
    f.end();
    f.local_get(15);
    f.i64_const(0);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(5);
    f.i32_wrap_i64();
    f.local_get(0);
    f.i32_wrap_i64();
    f.local_get(6);
    f.i64_const(4);
    f.i64_mul();
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    f.i64_const(0);
    f.local_get(6);
    f.return_();
    f.end();
    // bits: top limb bitlen
    f.local_get(6);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(9);
    h_load_limb(&mut f, 0, 9);
    f.i64_extend_i32_u();
    f.local_set(12);
    f.i64_const(0);
    f.local_set(13);
    f.local_get(12);
    f.local_set(14);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(14);
    f.i64_const(0);
    f.i64_eq();
    f.br_if(1);
    f.local_get(13);
    f.i64_const(1);
    f.i64_add();
    f.local_set(13);
    f.local_get(14);
    f.i64_const(1);
    f.i64_shr_u();
    f.local_set(14);
    f.br(0);
    f.end();
    f.end();
    // bit = (an2-1)*32 + bl - 1   (all i64; locals 8=bit, 13=bl is i64 here since stored from i32? bl stored i32_add result into i64 local via local_set requires i64... fix: extend)
    f.local_get(6);
    f.i64_const(1);
    f.i64_sub();
    f.i64_const(32);
    f.i64_mul();
    f.local_get(13);
    f.i64_add();
    f.i64_const(1);
    f.i64_sub();
    f.local_set(8);
    // main loop
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(8);
    f.i64_const(0);
    f.i64_lt_s();
    f.br_if(1);
    // r <<= 1 (bn2+1 limbs, low to high so carry propagates upward)
    f.i64_const(0);
    f.local_set(10);
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(7);
    f.i64_gt_s();
    f.br_if(1);
    h_load_limb(&mut f, 5, 9);
    f.i64_extend_i32_u();
    f.local_set(11); // abit temp = limb
    f.local_get(11);
    f.i64_const(1);
    f.i64_shl();
    f.local_get(10);
    f.i64_or();
    f.local_set(12); // top temp
    h_store_limb(&mut f, 5, 9, 12);
    f.local_get(11);
    f.i64_const(31);
    f.i64_shr_u();
    f.local_set(10);
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    // r.limb0 |= abit_of_a(bit)
    f.local_get(8);
    f.i64_const(5);
    f.i64_shr_u();
    f.local_set(9);
    h_load_limb(&mut f, 0, 9);
    f.local_get(8);
    f.i64_const(31);
    f.i64_and();
    f.i32_wrap_i64();
    f.i32_shr_u();
    f.i32_const(1);
    f.i32_and();
    f.i64_extend_i32_u();
    f.local_set(11);
    h_load_limb_at(&mut f, 5, 0);
    f.i64_extend_i32_u();
    f.local_set(12);
    f.local_get(12);
    f.local_get(11);
    f.i64_or();
    f.local_set(12);
    h_store_limb_at(&mut f, 5, 0, 12);
    // if r >= b: r -= b (in place via mag_sub), set q bit
    f.local_get(5);
    f.local_get(7);
    f.i64_const(1);
    f.i64_add();
    f.local_get(2);
    f.local_get(7);
    f.call(mag_cmp_idx);
    f.local_set(15);
    f.local_get(15);
    f.i64_const(0);
    f.i64_ge_s();
    f.if_(BlockType::Empty);
    f.local_get(5);
    f.local_get(7);
    f.i64_const(1);
    f.i64_add();
    f.local_get(2);
    f.local_get(7);
    f.local_get(5);
    f.call(mag_sub_idx);
    f.drop();
    // q[bit>>5] |= 1<<(bit&31)
    f.local_get(8);
    f.i64_const(5);
    f.i64_shr_u();
    f.local_set(9);
    h_load_limb(&mut f, 4, 9);
    f.i64_extend_i32_u();
    f.local_set(12);
    f.i64_const(1);
    f.local_get(8);
    f.i64_const(31);
    f.i64_and();
    f.i64_shl();
    f.local_get(12);
    f.i64_or();
    f.local_set(12);
    h_store_limb(&mut f, 4, 9, 12);
    f.end();
    f.local_get(8);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(8);
    f.br(0);
    f.end();
    f.end();
    f.local_get(6);
    f.local_get(7);
    f.i64_const(1);
    f.i64_add();
    f
}

fn helper_cmp_int(to_mag_idx: u32, mag_cmp_idx: u32, alloc_idx: u32) -> FB {
    // (a,b) -> -1/0/1 ; locals 2=abuf,3=bbuf,4=sa,5=na,6=sb,7=nb,8=c,9=saved_bump
    // Scratch buffers are bump-allocated per call; restore the bump
    // pointer at every return so compares do not leak arena space
    // (the result is a plain i64, never a heap Val).
    let mut f = FB::new(vec![(8, ValType::I64)]);
    f.global_get(BUMP_G);
    f.local_set(9);
    f.i64_const((MAX_MAG_LIMBS * 4) as i64);
    f.call(alloc_idx);
    f.local_set(2);
    f.i64_const((MAX_MAG_LIMBS * 4) as i64);
    f.call(alloc_idx);
    f.local_set(3);
    f.local_get(0);
    f.local_get(2);
    f.call(to_mag_idx);
    f.local_set(5);
    f.local_set(4);
    f.local_get(1);
    f.local_get(3);
    f.call(to_mag_idx);
    f.local_set(7);
    f.local_set(6);
    f.local_get(4);
    f.local_get(6);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.local_get(6);
    f.i64_gt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(1);
    f.else_();
    f.i64_const(-1);
    f.end();
    f.local_set(8);
    f.local_get(9);
    f.global_set(BUMP_G);
    f.local_get(8);
    f.return_();
    f.end();
    f.local_get(4);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(9);
    f.global_set(BUMP_G);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(2);
    f.local_get(5);
    f.local_get(3);
    f.local_get(7);
    f.call(mag_cmp_idx);
    f.local_set(8);
    f.local_get(8);
    f.local_get(4);
    f.i64_mul();
    f.local_set(8);
    f.local_get(9);
    f.global_set(BUMP_G);
    f.local_get(8);
    f
}

fn helper_bs_cmp(trap_idx: u32) -> FB {
    // (a,b) -> -1/0/1 raw ; locals 2=la,3=lb,4=n,5=i,6=ba,7=bb,8=oa,9=ob
    let mut f = FB::new(vec![(8, ValType::I64)]);
    // check headers
    for (param, outl) in [(0u32, 8u32), (1u32, 9u32)] {
        f.local_get(param);
        f.i64_const(7);
        f.i64_and();
        f.i64_const(7);
        f.i64_eq();
        f.if_(BlockType::Empty);
        f.local_get(param);
        f.i64_const(-7);
        f.i64_add();
        f.local_set(outl);
        h_load64(&mut f, outl, 0);
        f.i64_const(HEAP_BYTESTRING as i64);
        f.i64_eq();
        f.if_(BlockType::Empty);
        f.else_();
        h_trap(&mut f, trap_idx, E_TYPE);
        f.drop();
        f.end();
        f.else_();
        h_trap(&mut f, trap_idx, E_TYPE);
        f.drop();
        f.end();
    }
    h_load64(&mut f, 8, 8);
    f.local_set(2);
    h_load64(&mut f, 9, 8);
    f.local_set(3);
    f.local_get(2);
    f.local_get(3);
    f.i64_le_s();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(2);
    f.else_();
    f.local_get(3);
    f.end();
    f.local_set(4);
    f.i64_const(0);
    f.local_set(5);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(5);
    f.local_get(4);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(8);
    f.i64_const(16);
    f.i64_add();
    f.local_get(5);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(6);
    f.local_get(9);
    f.i64_const(16);
    f.i64_add();
    f.local_get(5);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(7);
    f.local_get(6);
    f.local_get(7);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(6);
    f.local_get(7);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(-1);
    f.else_();
    f.i64_const(1);
    f.end();
    f.return_();
    f.end();
    f.local_get(5);
    f.i64_const(1);
    f.i64_add();
    f.local_set(5);
    f.br(0);
    f.end();
    f.end();
    f.local_get(2);
    f.local_get(3);
    f.i64_eq();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(0);
    f.else_();
    f.local_get(2);
    f.local_get(3);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(-1);
    f.else_();
    f.i64_const(1);
    f.end();
    f.end();
    f
}

fn helper_mem_cmp() -> FB {
    // (a,b,n) -> Val(fixnum -1/0/1) ; locals 3=i,4=ba,5=bb
    let mut f = FB::new(vec![(3, ValType::I64)]);
    f.i64_const(0);
    f.local_set(3);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(3);
    f.local_get(2);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(0);
    f.local_get(3);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(4);
    f.local_get(1);
    f.local_get(3);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(5);
    f.local_get(4);
    f.local_get(5);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(4);
    f.local_get(5);
    f.i64_lt_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(-1);
    f.else_();
    f.i64_const(1);
    f.end();
    f.i64_const(1);
    f.i64_shl();
    f.return_();
    f.end();
    f.local_get(3);
    f.i64_const(1);
    f.i64_add();
    f.local_set(3);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(0);
    f
}

fn helper_case_coerce(alloc_idx: u32, trap_idx: u32) -> FB {
    // (v, nbranches) -> Val ; locals 2=obj,3=hdr,4=tmp,5=obj2,6=tmp2
    let mut f = FB::new(vec![(5, ValType::I64)]);
    // fixnum?
    f.local_get(0);
    f.i64_const(1);
    f.i64_and();
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(1);
    f.i64_shr_s();
    f.local_set(2);
    f.local_get(2);
    f.i64_const(0);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.end();
    f.i64_const(24);
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 5, 8, 2);
    f.local_get(5);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    // bool/unit specials
    for (val, maxb, tag) in [(VAL_FALSE as i64, 2i64, 0i64), (VAL_TRUE as i64, 2, 1), (VAL_UNIT as i64, 1, 0)] {
        f.local_get(0);
        f.i64_const(val);
        f.i64_eq();
        f.if_(BlockType::Empty);
        f.local_get(1);
        f.i64_const(maxb);
        f.i64_gt_s();
        f.if_(BlockType::Empty);
        h_trap(&mut f, trap_idx, E_TYPE);
        f.drop();
        f.end();
        f.i64_const(24);
        f.call(alloc_idx);
        f.local_set(5);
        f.local_get(5);
        f.i32_wrap_i64();
        f.i64_const(HEAP_CONSTR as i64);
        f.i64_store(memarg(3));
        f.local_get(5);
        f.i64_const(8);
        f.i64_add();
        f.i32_wrap_i64();
        f.i64_const(tag);
        f.i64_store(memarg(3));
        f.local_get(5);
        f.i64_const(16);
        f.i64_add();
        f.i32_wrap_i64();
        f.i64_const(0);
        f.i64_store(memarg(3));
        f.local_get(5);
        f.i64_const(7);
        f.i64_or();
        f.return_();
        f.end();
    }
    // heap?
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(2);
    h_load64(&mut f, 2, 0);
    f.local_set(3);
    // hdr == CONSTR -> return v
    f.local_get(3);
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.return_();
    f.end();
    // hdr == BIGINT -> tag from limbs
    f.local_get(3);
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(4);
    f.local_get(4);
    f.i64_const(0);
    f.i64_le_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.end();
    h_load64(&mut f, 2, 16);
    f.local_set(6);
    f.local_get(6);
    f.i64_const(2);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.end();
    f.i64_const(0);
    f.local_set(4);
    f.local_get(6);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(2);
    f.i64_const(28);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.i64_const(32);
    f.i64_shl();
    f.local_set(4);
    f.end();
    f.local_get(2);
    f.i64_const(24);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.local_get(4);
    f.i64_or();
    f.local_set(4);
    f.i64_const(24);
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 5, 8, 4);
    f.local_get(5);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    // hdr == PAIR
    f.local_get(3);
    f.i64_const(HEAP_PAIR as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i64_const(1);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.end();
    f.i64_const(40);
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(2);
    f.i64_store(memarg(3));
    h_load64(&mut f, 2, 8);
    f.local_set(4);
    h_store64(&mut f, 5, 24, 4);
    h_load64(&mut f, 2, 16);
    f.local_set(4);
    h_store64(&mut f, 5, 32, 4);
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    // hdr == LIST
    f.local_get(3);
    f.i64_const(HEAP_LIST as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.i64_const(2);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.end();
    h_load64(&mut f, 2, 16);
    f.local_set(4); // head
    f.local_get(4);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    // tag 1, no fields
    f.i64_const(24);
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(1);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    // tail list val
    f.i64_const(24);
    f.call(alloc_idx);
    f.local_set(5); // list obj temp (reuse)
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_LIST as i64);
    f.i64_store(memarg(3));
    h_load64(&mut f, 2, 8);
    f.local_set(6);
    h_store64(&mut f, 5, 8, 6);
    f.local_get(4);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(6);
    h_store64(&mut f, 5, 16, 6);
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.local_set(6); // tail val
    // constr tag0 [headval, tailval]
    f.i64_const(40);
    f.call(alloc_idx);
    f.local_set(5);
    f.local_get(5);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(2);
    f.i64_store(memarg(3));
    f.local_get(4);
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(4);
    h_store64(&mut f, 5, 24, 4);
    h_store64(&mut f, 5, 32, 6);
    f.local_get(5);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.i64_const(VAL_ERR as i64);
    f
}

fn helper_apply_slow(
    trap_idx: u32,
    arity_idx: u32,
    builtin_slow_idx: u32,
    alloc_idx: u32,
) -> FB {
    // (f, a) -> Val ; locals 2=obj,3=id,4=forces,5=nargs,6=arity,7..11=args0..4
    let mut f = FB::new(vec![(10, ValType::I64)]);
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(2);
    h_load64(&mut f, 2, 0);
    f.i64_const(HEAP_PARTIAL_BUILTIN as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(3);
    h_load64(&mut f, 2, 16);
    f.local_set(4);
    h_load64(&mut f, 2, 24);
    f.local_set(5);
    f.local_get(4);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    f.local_get(3);
    f.call(arity_idx);
    f.local_set(6);
    // load stored args into 7..11
    for i in 0..5u32 {
        f.local_get(2);
        f.i64_const(32 + i as i64 * 8);
        f.i64_add();
        f.i32_wrap_i64();
        f.i64_load(memarg(3));
        f.local_set(7 + i);
    }
    f.local_get(5);
    f.i64_const(1);
    f.i64_add();
    f.local_get(6);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    // new partial: alloc 80
    f.i64_const(80);
    f.call(alloc_idx);
    f.local_set(2);
    f.local_get(2);
    f.i32_wrap_i64();
    f.i64_const(HEAP_PARTIAL_BUILTIN as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 2, 8, 3);
    f.local_get(2);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(5);
    f.i64_const(1);
    f.i64_add();
    f.local_set(4);
    h_store64(&mut f, 2, 24, 4);
    for i in 0..5u32 {
        h_store64(&mut f, 2, 32 + i as i64 * 8, 7 + i);
    }
    // store new arg at nargs (local5) — recompute addr via temp in local4? use 4 as addr tmp after storing nargs count already done: nargs-1 in local4
    f.local_get(2);
    f.local_get(4);
    f.i64_const(-1);
    f.i64_add();
    f.i64_const(8);
    f.i64_mul();
    f.i64_const(32);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(1);
    f.i64_store(memarg(3));
    f.local_get(2);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    // saturated: dispatch by nargs (0..5): arg a at position nargs
    for n in 0..5i64 {
        f.local_get(5);
        f.i64_const(n);
        f.i64_eq();
        f.if_(BlockType::Empty);
        f.local_get(3);
        for i in 0..6i64 {
            if i < n {
                f.local_get((7 + i) as u32);
            } else if i == n {
                f.local_get(1);
            } else {
                f.i64_const(0);
            }
        }
        f.call(builtin_slow_idx);
        f.return_();
        f.end();
    }
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    f.else_();
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    f.i64_const(VAL_ERR as i64);
    f
}

fn helper_force_slow(trap_idx: u32, alloc_idx: u32) -> FB {
    // (d) -> Val ; locals 1=obj,2=id,3=forces,4=nargs,5=src,6=tmp
    let mut f = FB::new(vec![(6, ValType::I64)]);
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(1);
    h_load64(&mut f, 1, 0);
    f.i64_const(HEAP_PARTIAL_BUILTIN as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 1, 16);
    f.local_set(3);
    f.local_get(3);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    h_load64(&mut f, 1, 8);
    f.local_set(2);
    h_load64(&mut f, 1, 24);
    f.local_set(4);
    f.local_get(1);
    f.local_set(5);
    // new obj alloc 80 (reuse local1 as dest after copying fields to 2,3)
    f.i64_const(80);
    f.call(alloc_idx);
    f.local_set(1);
    f.local_get(1);
    f.i32_wrap_i64();
    f.i64_const(HEAP_PARTIAL_BUILTIN as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 1, 8, 2);
    f.local_get(3);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(3);
    h_store64(&mut f, 1, 16, 3);
    h_store64(&mut f, 1, 24, 4);
    for i in 0..5u64 {
        f.local_get(5);
        f.i64_const(32 + i as i64 * 8);
        f.i64_add();
        f.i32_wrap_i64();
        f.i64_load(memarg(3));
        f.local_set(6);
        h_store64(&mut f, 1, 32 + i as i64 * 8, 6);
    }
    f.local_get(1);
    f.i64_const(7);
    f.i64_or();
    f.return_();
    f.end();
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.i64_const(VAL_ERR as i64);
    f
}

fn helper_data_eq(
    trap_idx: u32,
    cmp_int_idx: u32,
    bs_cmp_idx: u32,
    _alloc_idx: u32,
    self_idx: u32,
) -> FB {
    // (a,b) -> i64 0/1 ; locals 2=oa,3=ob,4=ha,5=hb,6=i,7=n,8=x,9=y,10=kind
    let mut f = FB::new(vec![(9, ValType::I64)]);
    let _ = trap_idx;
    f.local_get(0);
    f.local_get(1);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(1);
    f.return_();
    f.end();
    let both_heap = |f: &mut FB| {
        f.local_get(0);
        f.i64_const(7);
        f.i64_and();
        f.local_get(1);
        f.i64_const(7);
        f.i64_and();
        f.i64_add();
        f.i64_const(14);
        f.i64_eq();
    };
    both_heap(&mut f);
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(2);
    f.local_get(1);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(3);
    h_load64(&mut f, 2, 0);
    f.local_set(4);
    h_load64(&mut f, 3, 0);
    f.local_set(5);
    f.local_get(4);
    f.local_get(5);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    // BIG INT
    f.local_get(4);
    f.i64_const(HEAP_BIGINT as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.call(cmp_int_idx);
    f.i64_const(0);
    f.i64_eq();
    f.i64_extend_i32_u();
    f.return_();
    f.end();
    // BYTESTRING
    f.local_get(4);
    f.i64_const(HEAP_BYTESTRING as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.call(bs_cmp_idx);
    f.i64_const(0);
    f.i64_eq();
    f.i64_extend_i32_u();
    f.return_();
    f.end();
    // STRING: byte-equal loops at +16 with len at +8
    f.local_get(4);
    f.i64_const(HEAP_STRING as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(7);
    h_load64(&mut f, 3, 8);
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(7);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(2);
    f.i64_const(16);
    f.i64_add();
    f.local_get(6);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(8);
    f.local_get(3);
    f.i64_const(16);
    f.i64_add();
    f.local_get(6);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load8_u(memarg(0));
    f.i64_extend_i32_u();
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(1);
    f.return_();
    f.end();
    // DATA
    f.local_get(4);
    f.i64_const(HEAP_DATA as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(10);
    h_load64(&mut f, 3, 8);
    f.local_set(9);
    f.local_get(10);
    f.local_get(9);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    // kind 3 (int) / 4 (bytes): inner at +16
    f.local_get(10);
    f.i64_const(3);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 16);
    f.local_set(8);
    h_load64(&mut f, 3, 16);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(cmp_int_idx);
    f.i64_const(0);
    f.i64_eq();
    f.i64_extend_i32_u();
    f.return_();
    f.end();
    f.local_get(10);
    f.i64_const(4);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 16);
    f.local_set(8);
    h_load64(&mut f, 3, 16);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(bs_cmp_idx);
    f.i64_const(0);
    f.i64_eq();
    f.i64_extend_i32_u();
    f.return_();
    f.end();
    // kinds 0/1/2: optional tag at +16 (kind0 only), then len, then fields
    // kind0: tag@16 len@24 fields@32 ; kind1/2: len@16 fields@24
    let (len_off, fld_off) = (16i64, 24i64);
    let _ = (len_off, fld_off);
    f.local_get(10);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 16);
    f.local_set(8);
    h_load64(&mut f, 3, 16);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    h_load64(&mut f, 2, 24);
    f.local_set(7);
    h_load64(&mut f, 3, 24);
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(7);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(2);
    f.i64_const(32);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(8);
    f.local_get(3);
    f.i64_const(32);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(1);
    f.return_();
    f.end();
    // kinds 1/2
    h_load64(&mut f, 2, 16);
    f.local_set(7);
    h_load64(&mut f, 3, 16);
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(7);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(2);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(8);
    f.local_get(3);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(1);
    f.return_();
    f.end();
    // PAIR
    f.local_get(4);
    f.i64_const(HEAP_PAIR as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(8);
    h_load64(&mut f, 3, 8);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    h_load64(&mut f, 2, 16);
    f.local_set(8);
    h_load64(&mut f, 3, 16);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.i64_extend_i32_u();
    f.return_();
    f.end();
    // ARRAY
    f.local_get(4);
    f.i64_const(HEAP_ARRAY as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(8);
    h_load64(&mut f, 3, 8);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    h_load64(&mut f, 2, 16);
    f.local_set(7);
    h_load64(&mut f, 3, 16);
    f.local_set(8);
    f.local_get(7);
    f.local_get(8);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(7);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(2);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(8);
    f.local_get(3);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.i64_const(1);
    f.return_();
    f.end();
    // LIST: ty eq + chain eq (heads via recursion)
    f.local_get(4);
    f.i64_const(HEAP_LIST as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 2, 8);
    f.local_set(8);
    h_load64(&mut f, 3, 8);
    f.local_set(9);
    f.local_get(8);
    f.local_get(9);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    h_load64(&mut f, 2, 16);
    f.local_set(8);
    h_load64(&mut f, 3, 16);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(8);
    f.i64_const(0);
    f.i64_eq();
    f.local_get(9);
    f.i64_const(0);
    f.i64_eq();
    f.i32_and();
    f.if_(BlockType::Empty);
    f.i64_const(1);
    f.return_();
    f.end();
    f.local_get(8);
    f.i64_const(0);
    f.i64_eq();
    f.local_get(9);
    f.i64_const(0);
    f.i64_eq();
    f.i32_or();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(8);
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(4);
    f.local_get(9);
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(5);
    f.local_get(4);
    f.local_get(5);
    f.call(self_idx);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.return_();
    f.end();
    f.local_get(8);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(8);
    f.local_get(9);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    f.end();
    f.i64_const(0);
    f.return_();
    f.end();
    f.i64_const(0);
    f
}

fn helper_cbor_head() -> FB {
    // (buf, cur, major, val) -> cur ; locals 4=m
    let mut f = FB::new(vec![(1, ValType::I64)]);
    f.local_get(2);
    f.i64_const(5);
    f.i64_shl();
    f.local_set(4);
    let store8 = |f: &mut FB, off_expr: &dyn Fn(&mut FB)| {
        f.local_get(0);
        f.local_get(1);
        off_expr(f);
        f.i64_add();
        f.i32_wrap_i64();
        f.i32_store8(memarg(0));
    };
    // val < 24
    let _ = &store8;
    f.local_get(3);
    f.i64_const(24);
    f.i64_lt_u();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(4);
    f.local_get(3);
    f.i64_or();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(1);
    f.i64_const(1);
    f.i64_add();
    f.return_();
    f.end();
    // val <= 0xff
    f.local_get(3);
    f.i64_const(255);
    f.i64_le_u();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(4);
    f.i64_const(24);
    f.i64_or();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(0);
    f.local_get(1);
    f.i64_const(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(3);
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(1);
    f.i64_const(2);
    f.i64_add();
    f.return_();
    f.end();
    // val <= 0xffff
    f.local_get(3);
    f.i64_const(65535);
    f.i64_le_u();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(4);
    f.i64_const(25);
    f.i64_or();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(0);
    f.local_get(1);
    f.i64_const(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(3);
    f.i64_const(8);
    f.i64_shr_u();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(0);
    f.local_get(1);
    f.i64_const(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(3);
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(1);
    f.i64_const(3);
    f.i64_add();
    f.return_();
    f.end();
    // val <= 0xffffffff
    f.local_get(3);
    f.i64_const(4294967295);
    f.i64_le_u();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.local_get(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(4);
    f.i64_const(26);
    f.i64_or();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    for i in 0..4i64 {
        f.local_get(0);
        f.local_get(1);
        f.i64_const(1 + i);
        f.i64_add();
        f.i64_add();
        f.i32_wrap_i64();
        f.local_get(3);
        f.i64_const(24 - 8 * i);
        f.i64_shr_u();
        f.i32_wrap_i64();
        f.i32_store8(memarg(0));
    }
    f.local_get(1);
    f.i64_const(5);
    f.i64_add();
    f.return_();
    f.end();
    // u64
    f.local_get(0);
    f.local_get(1);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(4);
    f.i64_const(27);
    f.i64_or();
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    for i in 0..8i64 {
        f.local_get(0);
        f.local_get(1);
        f.i64_const(1 + i);
        f.i64_add();
        f.i64_add();
        f.i32_wrap_i64();
        f.local_get(3);
        f.i64_const(56 - 8 * i);
        f.i64_shr_u();
        f.i32_wrap_i64();
        f.i32_store8(memarg(0));
    }
    f.local_get(1);
    f.i64_const(9);
    f.i64_add();
    f
}

fn helper_ser_data(
    trap_idx: u32,
    alloc_idx: u32,
    to_mag_idx: u32,
    cbor_head_idx: u32,
    self_idx: u32,
) -> FB {
    // (d, buf, cur) -> cur
    // locals 3=obj,4=kind,5=n,6=i,7=tag/u,8=magbuf,9=sign,10=nm,11=tmpbuf,12=bc,13=j,14=top
    let mut f = FB::new(vec![(12, ValType::I64)]);
    f.local_get(0);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(3);
    h_load64(&mut f, 3, 0);
    f.i64_const(HEAP_DATA as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.else_();
    h_trap(&mut f, trap_idx, E_TYPE);
        f.return_();
    f.end();
    f.else_();
    h_trap(&mut f, trap_idx, E_TYPE);
    f.return_();
    f.end();
    h_load64(&mut f, 3, 8);
    f.local_set(4);
    // mag scratch buffers (only allocated when needed cheaply)
    f.i64_const(256);
    f.call(alloc_idx);
    f.local_set(8);
    f.i64_const(256);
    f.call(alloc_idx);
    f.local_set(11);
    // ---- kind 0 constr
    f.local_get(4);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 3, 16);
    f.local_set(7);
    h_load64(&mut f, 3, 24);
    f.local_set(5);
    f.local_get(7);
    f.i64_const(7);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(6);
    f.local_get(7);
    f.i64_const(121);
    f.i64_add();
    f.call(cbor_head_idx);
    f.local_set(2);
    f.else_();
    f.local_get(7);
    f.i64_const(128);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(6);
    f.local_get(7);
    f.i64_const(1273);
    f.i64_add();
    f.call(cbor_head_idx);
    f.local_set(2);
    f.else_();
    f.local_get(1);
    f.local_get(2);
    f.i64_const(6);
    f.i64_const(102);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(4);
    f.i64_const(2);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(0);
    f.local_get(7);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.end();
    f.end();
    // fields list
    f.local_get(5);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(4);
    f.i64_const(0);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.else_();
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0x9f);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.local_set(2);
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    h_load64(&mut f, 3, 32);
    // (obj base + 32 + i*8): reload properly below via address math in temp: use local6 address trick: load from (3+32+i*8) needs computation; do manual:
    f.drop();
    f.local_get(3);
    f.i64_const(32);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_get(1);
    f.local_get(2);
    f.call(self_idx);
    f.local_set(2);
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0xff);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.local_set(2);
    f.end();
    f.local_get(2);
    f.return_();
    f.end();
    // ---- kind 1 map
    f.local_get(4);
    f.i64_const(1);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 3, 16);
    f.local_set(5);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(5);
    f.local_get(5);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(5);
    f.i64_const(2);
    f.i64_mul();
    f.local_set(5);
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(3);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_get(1);
    f.local_get(2);
    f.call(self_idx);
    f.local_set(2);
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.local_get(2);
    f.return_();
    f.end();
    // ---- kind 2 list
    f.local_get(4);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 3, 16);
    f.local_set(5);
    f.local_get(5);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(4);
    f.i64_const(0);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.else_();
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0x9f);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.local_set(2);
    f.i64_const(0);
    f.local_set(6);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(6);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(3);
    f.i64_const(24);
    f.i64_add();
    f.local_get(6);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_get(1);
    f.local_get(2);
    f.call(self_idx);
    f.local_set(2);
    f.local_get(6);
    f.i64_const(1);
    f.i64_add();
    f.local_set(6);
    f.br(0);
    f.end();
    f.end();
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0xff);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.local_set(2);
    f.end();
    f.local_get(2);
    f.return_();
    f.end();
    // ---- kind 4 bytes (before int for simpler flow)
    f.local_get(4);
    f.i64_const(4);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 3, 16);
    f.local_set(7); // bs val
    f.local_get(7);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(6); // bs obj in 6 (reuse as cursor base temp)
    h_load64(&mut f, 6, 8);
    f.local_set(5); // len
    f.local_get(5);
    f.i64_const(64);
    f.i64_le_s();
    f.if_(BlockType::Empty);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(2);
    f.local_get(5);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(6);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(5);
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    f.local_get(2);
    f.local_get(5);
    f.i64_add();
    f.return_();
    f.end();
    // chunked
    f.local_get(1);
    f.local_get(2);
    f.i32_wrap_i64();
    f.i32_const(0x5f);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.local_set(2);
    f.i64_const(0);
    f.local_set(13); // pos
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(13);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(5);
    f.local_get(13);
    f.i64_sub();
    f.i64_const(64);
    f.i64_le_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(64);
    f.else_();
    f.local_get(5);
    f.local_get(13);
    f.i64_sub();
    f.end();
    f.local_set(12); // chunk
    f.local_get(1);
    f.local_get(2);
    f.i64_const(2);
    f.local_get(12);
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(6);
    f.i64_const(16);
    f.i64_add();
    f.local_get(13);
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(12);
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    f.local_get(2);
    f.local_get(12);
    f.i64_add();
    f.local_set(2);
    f.local_get(13);
    f.local_get(12);
    f.i64_add();
    f.local_set(13);
    f.br(0);
    f.end();
    f.end();
    f.local_get(1);
    f.local_get(2);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_const(0xff);
    f.i32_store8(memarg(0));
    f.local_get(2);
    f.i64_const(1);
    f.i64_add();
    f.return_();
    f.end();
    // ---- kind 3 int
    f.local_get(4);
    f.i64_const(3);
    f.i64_eq();
    f.if_(BlockType::Empty);
    h_load64(&mut f, 3, 16);
    f.local_set(7);
    f.local_get(7);
    f.local_get(8);
    f.call(to_mag_idx);
    f.local_set(10);
    f.local_set(9);
    // if sign>=0 and n<=2: head(0, u)
    f.local_get(9);
    f.i64_const(0);
    f.i64_ge_s();
    f.local_get(10);
    f.i64_const(2);
    f.i64_le_s();
    f.i32_and();
    f.if_(BlockType::Empty);
    // u = limbs combined
    f.i64_const(0);
    f.local_set(12);
    f.local_get(10);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(8);
    f.i64_const(4);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.i64_const(32);
    f.i64_shl();
    f.local_set(12);
    f.end();
    f.local_get(10);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    f.local_get(8);
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.local_get(12);
    f.i64_or();
    f.local_set(12);
    f.end();
    f.local_get(1);
    f.local_get(2);
    f.i64_const(0);
    f.local_get(12);
    f.call(cbor_head_idx);
    f.return_();
    f.end();
    // general: magnitude bytes of (sign>=0 ? v : -v-1)
    // if sign<0: magbuf := magbuf - 1 (in tmpbuf 11 copy: value = |v|-1)
    f.local_get(9);
    f.i64_const(0);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    // copy mag -> tmpbuf, subtract 1
    f.local_get(11);
    f.i32_wrap_i64();
    f.local_get(8);
    f.i32_wrap_i64();
    f.local_get(10);
    f.i64_const(4);
    f.i64_mul();
    f.i32_wrap_i64();
    f.memory_copy(0, 0);
    // subtract 1 with borrow (locals: 13=borrow... use 13=i,14=borrow,12=limb)
    f.i64_const(1);
    f.local_set(14);
    f.i64_const(0);
    f.local_set(13);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(13);
    f.local_get(10);
    f.i64_ge_s();
    f.br_if(1);
    h_load_limb(&mut f, 11, 13);
    f.i64_extend_i32_u();
    f.local_get(14);
    f.i64_sub();
    f.local_set(12);
    f.local_get(12);
    f.i64_const(0);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.local_get(12);
    f.i64_const(4294967296);
    f.i64_add();
    f.local_set(12);
    f.i64_const(1);
    f.local_set(14);
    f.else_();
    f.i64_const(0);
    f.local_set(14);
    f.end();
    h_store_limb(&mut f, 11, 13, 12);
    f.local_get(13);
    f.i64_const(1);
    f.i64_add();
    f.local_set(13);
    f.br(0);
    f.end();
    f.end();
    // use tmpbuf as mag source now: swap locals 8 <-> 11 via 6
    f.local_get(8);
    f.local_set(6);
    f.local_get(11);
    f.local_set(8);
    f.local_get(6);
    f.local_set(11);
    f.end();
    // byte count of magnitude (in buf8, n=10): trim top zero limbs then bytes of top
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(10);
    f.i64_const(0);
    f.i64_le_s();
    f.br_if(1);
    f.local_get(10);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(13);
    h_load_limb(&mut f, 8, 13);
    f.i32_eqz();
    f.if_(BlockType::Empty);
    f.local_get(10);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(10);
    f.else_();
    f.br(2);
    f.end();
    f.br(0);
    f.end();
    f.end();
    f.i64_const(0);
    f.local_set(12); // bc
    f.local_get(10);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    f.local_get(10);
    f.i64_const(1);
    f.i64_sub();
    f.local_set(13);
    h_load_limb(&mut f, 8, 13);
    f.i64_extend_i32_u();
    f.local_set(14);
    f.end();
    f.local_get(10);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    // bc = (n-1)*4 + bytelen(top): compute bytelen via shifts on local14 (already extended? fix: extend after load above is missing; handled by extra extend inserted below via wrap)
    f.local_get(10);
    f.i64_const(1);
    f.i64_sub();
    f.i64_const(4);
    f.i64_mul();
    f.local_set(12);
    // count bytes: while top !=0 {bc++; top>>=8} using temp in 14 (i64)
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(14);
    f.i64_const(0);
    f.i64_eq();
    f.br_if(1);
    f.local_get(12);
    f.i64_const(1);
    f.i64_add();
    f.local_set(12);
    f.local_get(14);
    f.i64_const(8);
    f.i64_shr_u();
    f.local_set(14);
    f.br(0);
    f.end();
    f.end();
    f.end();
    // head: sign>=0 -> (6,2) else (6,3); but if bc fits u64 case handled earlier only for sign>=0 n<=2. For sign<0 n<=2 with negm1 fits u64: native uses head(1, negm1). Handle: if sign<0 && original n<=2 -> we already transformed mag to negm1 mag; check bc<=8 -> u64 value combine limbs:
    f.local_get(9);
    f.i64_const(0);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    f.local_get(12);
    f.i64_const(8);
    f.i64_le_s();
    f.if_(BlockType::Empty);
    // combine up to 2 limbs of tmpbuf(8)
    f.i64_const(0);
    f.local_set(7);
    f.local_get(10);
    f.i64_const(2);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(8);
    f.i64_const(4);
    f.i64_add();
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.i64_const(32);
    f.i64_shl();
    f.local_set(7);
    f.end();
    f.local_get(10);
    f.i64_const(0);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    f.local_get(8);
    f.i32_wrap_i64();
    f.i32_load(memarg(2));
    f.i64_extend_i32_u();
    f.local_get(7);
    f.i64_or();
    f.local_set(7);
    f.end();
    f.local_get(1);
    f.local_get(2);
    f.i64_const(1);
    f.local_get(7);
    f.call(cbor_head_idx);
    f.return_();
    f.end();
    f.end();
    // bignum head
    f.local_get(1);
    f.local_get(2);
    f.i64_const(6);
    f.local_get(9);
    f.i64_const(0);
    f.i64_ge_s();
    f.if_(BlockType::Result(ValType::I64));
    f.i64_const(2);
    f.else_();
    f.i64_const(3);
    f.end();
    f.call(cbor_head_idx);
    f.local_set(2);
    f.local_get(1);
    f.local_get(2);
    f.i64_const(2);
    f.local_get(12);
    f.call(cbor_head_idx);
    f.local_set(2);
    // write BE bytes: for j in 0..bc: byte = magbyte(j); store at cur + (bc-1-j)
    f.i64_const(0);
    f.local_set(13);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(13);
    f.local_get(12);
    f.i64_ge_s();
    f.br_if(1);
    // magbyte(j): limb = load(8 + (j>>2)*4); byte=(limb>>(8*(j&3)))&0xff -> temp 14
    f.local_get(13);
    f.i64_const(2);
    f.i64_shr_u();
    f.local_set(6);
    h_load_limb(&mut f, 8, 6);
    f.i64_extend_i32_u();
    f.local_get(13);
    f.i64_const(3);
    f.i64_and();
    f.i64_const(3);
    f.i64_mul();
    f.i64_shr_u();
    f.i64_const(255);
    f.i64_and();
    f.local_set(14);
    f.local_get(1);
    f.local_get(2);
    f.local_get(12);
    f.i64_const(1);
    f.i64_sub();
    f.local_get(13);
    f.i64_sub();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(14);
    f.i32_wrap_i64();
    f.i32_store8(memarg(0));
    f.local_get(13);
    f.i64_const(1);
    f.i64_add();
    f.local_set(13);
    f.br(0);
    f.end();
    f.end();
    f.local_get(2);
    f.local_get(12);
    f.i64_add();
    f.return_();
    f.end();
    h_trap(&mut f, trap_idx, E_TYPE);
    f.drop();
    f.local_get(2);
    f
}

// ---------------------------------------------------------------------
// builtin_slow dispatcher.
// Params: 0=id, 1..6 = a0..a5 (Vals). Temps from 7 (64 predeclared).
// ---------------------------------------------------------------------

struct SlowCtx {
    trap: u32,
    alloc: u32,
    to_mag: u32,
    from_mag: u32,
    mag_cmp: u32,
    mag_add: u32,
    mag_sub: u32,
    mag_mul: u32,
    mag_divmod: u32,
    cmp_int: u32,
    bs_cmp: u32,
    mem_cmp: u32,
    int_to_i64: u32,
    bi_from_i64: u32,
    data_eq: u32,
    ser_data: u32,
    guest_mem: u64,
}

struct SB {
    f: FB,
    next: u32,
    ctx: SlowCtx,
}

impl SB {
    fn temp(&mut self) -> u32 {
        let t = self.next;
        self.next += 1;
        t
    }
    fn reset(&mut self) {
        self.next = 7;
    }
    fn trap(&mut self, code: i32) {
        self.f.i32_const(code);
        let t = self.ctx.trap;
        self.f.call(t);
    }
    fn alloc_const(&mut self, bytes: i64) -> u32 {
        let d = self.temp();
        self.f.i64_const(bytes);
        let a = self.ctx.alloc;
        self.f.call(a);
        self.f.local_set(d);
        d
    }
    fn alloc_dyn(&mut self, size_local: u32) -> u32 {
        let d = self.temp();
        self.f.local_get(size_local);
        let a = self.ctx.alloc;
        self.f.call(a);
        self.f.local_set(d);
        d
    }
    fn check_heap(&mut self, v: u32, hdr: i64) -> u32 {
        let o = self.temp();
        self.f.local_get(v);
        self.f.i64_const(7);
        self.f.i64_and();
        self.f.i64_const(7);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.f.local_get(v);
        self.f.i64_const(-7);
        self.f.i64_add();
        self.f.local_set(o);
        h_load64(&mut self.f, o, 0);
        self.f.i64_const(hdr);
        self.f.i64_eq();
        self.f.if_(BlockType::Empty);
        self.f.else_();
        self.trap(E_TYPE);
        self.f.drop();
        self.f.end();
        self.f.else_();
        self.trap(E_TYPE);
        self.f.drop();
        self.f.end();
        o
    }
    fn to_i64(&mut self, v: u32) -> u32 {
        let d = self.temp();
        self.f.local_get(v);
        let idx = self.ctx.int_to_i64;
        self.f.call(idx);
        self.f.local_set(d);
        d
    }
    fn load_at(&mut self, base: u32, off: i64) -> u32 {
        let d = self.temp();
        h_load64(&mut self.f, base, off);
        self.f.local_set(d);
        d
    }
    fn store_const(&mut self, base: u32, off: i64, v: i64) {
        self.f.local_get(base);
        self.f.i64_const(off);
        self.f.i64_add();
        self.f.i32_wrap_i64();
        self.f.i64_const(v);
        self.f.i64_store(memarg(3));
    }
    fn store_local(&mut self, base: u32, off: i64, v: u32) {
        h_store64(&mut self.f, base, off, v);
    }
    fn encode_bool_from_i64_cond(&mut self) {
        // stack: i32 cond -> leave bool Val
        self.f.if_(BlockType::Result(ValType::I64));
        self.f.i64_const(VAL_TRUE as i64);
        self.f.else_();
        self.f.i64_const(VAL_FALSE as i64);
        self.f.end();
    }
    /// call to_mag(v, buf) -> temps (sign, n) pushed as new temps
    fn to_mag_call(&mut self, v: u32, buf: u32) -> (u32, u32) {
        let sign = self.temp();
        let n = self.temp();
        self.f.local_get(v);
        self.f.local_get(buf);
        let idx = self.ctx.to_mag;
        self.f.call(idx);
        self.f.local_set(n);
        self.f.local_set(sign);
        (sign, n)
    }
    fn from_mag_call(&mut self, sign: u32, buf: u32, n: u32) -> u32 {
        let d = self.temp();
        self.f.local_get(sign);
        self.f.local_get(buf);
        self.f.local_get(n);
        let idx = self.ctx.from_mag;
        self.f.call(idx);
        self.f.local_set(d);
        d
    }
    /// memory.copy(dst_expr_locals...) helper: args are locals holding i64 addrs/len
    fn mem_copy(&mut self, dst: u32, src: u32, len: u32) {
        self.f.local_get(dst);
        self.f.i32_wrap_i64();
        self.f.local_get(src);
        self.f.i32_wrap_i64();
        self.f.local_get(len);
        self.f.i32_wrap_i64();
        self.f.memory_copy(0, 0);
    }
}

const SB_TEMPS: u32 = 72;

fn builtin_slow_fn(ctx: SlowCtx) -> FB {
    let mut sb = SB {
        f: FB::new(vec![(SB_TEMPS, ValType::I64)]),
        next: 7,
        ctx,
    };
    // Dispatch: nested if-chain on id (local 0). Each case leaves Val.
    let mut cases: Vec<(i64, fn(&mut SB))> = Vec::new();
    cases.push((Builtin::AddInteger.builtin_id() as i64, slow_add_sub_mul));
    cases.push((Builtin::SubtractInteger.builtin_id() as i64, slow_add_sub_mul));
    cases.push((Builtin::MultiplyInteger.builtin_id() as i64, slow_add_sub_mul));
    cases.push((Builtin::DivideInteger.builtin_id() as i64, slow_divmod));
    cases.push((Builtin::ModInteger.builtin_id() as i64, slow_divmod));
    cases.push((Builtin::QuotientInteger.builtin_id() as i64, slow_divmod));
    cases.push((Builtin::RemainderInteger.builtin_id() as i64, slow_divmod));
    cases.push((Builtin::EqualsInteger.builtin_id() as i64, slow_int_cmp));
    cases.push((Builtin::LessThanInteger.builtin_id() as i64, slow_int_cmp));
    cases.push((Builtin::LessThanEqualsInteger.builtin_id() as i64, slow_int_cmp));
    cases.push((Builtin::ExpModInteger.builtin_id() as i64, slow_expmod));
    cases.push((Builtin::I32DivS.builtin_id() as i64, slow_i32div));
    cases.push((Builtin::I32DivU.builtin_id() as i64, slow_i32div));
    cases.push((Builtin::I32RemS.builtin_id() as i64, slow_i32div));
    cases.push((Builtin::I32RemU.builtin_id() as i64, slow_i32div));
    cases.push((Builtin::FixedDiv16.builtin_id() as i64, slow_fixed_div));
    cases.push((Builtin::F32Add.builtin_id() as i64, slow_f32));
    cases.push((Builtin::F32Sub.builtin_id() as i64, slow_f32));
    cases.push((Builtin::F32Mul.builtin_id() as i64, slow_f32));
    cases.push((Builtin::F32Div.builtin_id() as i64, slow_f32));
    cases.push((Builtin::F32Lt.builtin_id() as i64, slow_f32));
    cases.push((Builtin::F64Add.builtin_id() as i64, slow_f64));
    cases.push((Builtin::F64Sub.builtin_id() as i64, slow_f64));
    cases.push((Builtin::F64Mul.builtin_id() as i64, slow_f64));
    cases.push((Builtin::F64Div.builtin_id() as i64, slow_f64));
    cases.push((Builtin::F64Lt.builtin_id() as i64, slow_f64));
    cases.push((Builtin::LengthOfByteString.builtin_id() as i64, slow_bs_len));
    cases.push((Builtin::AppendByteString.builtin_id() as i64, slow_bs_append));
    cases.push((Builtin::ConsByteString.builtin_id() as i64, slow_bs_cons));
    cases.push((Builtin::SliceByteString.builtin_id() as i64, slow_bs_slice));
    cases.push((Builtin::IndexByteString.builtin_id() as i64, slow_bs_index));
    cases.push((Builtin::EqualsByteString.builtin_id() as i64, slow_bs_cmp_op));
    cases.push((Builtin::LessThanByteString.builtin_id() as i64, slow_bs_cmp_op));
    cases.push((Builtin::LessThanEqualsByteString.builtin_id() as i64, slow_bs_cmp_op));
    cases.push((Builtin::IntegerToByteString.builtin_id() as i64, slow_int_to_bs));
    cases.push((Builtin::ByteStringToInteger.builtin_id() as i64, slow_bs_to_int));
    cases.push((Builtin::AndByteString.builtin_id() as i64, slow_bs_bitwise));
    cases.push((Builtin::OrByteString.builtin_id() as i64, slow_bs_bitwise));
    cases.push((Builtin::XorByteString.builtin_id() as i64, slow_bs_bitwise));
    cases.push((Builtin::ComplementByteString.builtin_id() as i64, slow_bs_complement));
    cases.push((Builtin::CountSetBits.builtin_id() as i64, slow_bs_countbits));
    cases.push((Builtin::FindFirstSetBit.builtin_id() as i64, slow_bs_firstbit));
    cases.push((Builtin::ReadBit.builtin_id() as i64, slow_read_bit));
    cases.push((Builtin::WriteBits.builtin_id() as i64, slow_write_bits));
    cases.push((Builtin::ReplicateByte.builtin_id() as i64, slow_replicate));
    cases.push((Builtin::ShiftByteString.builtin_id() as i64, slow_shift_bs));
    cases.push((Builtin::RotateByteString.builtin_id() as i64, slow_rotate_bs));
    cases.push((Builtin::AppendString.builtin_id() as i64, slow_str_append));
    cases.push((Builtin::EqualsString.builtin_id() as i64, slow_str_equals));
    cases.push((Builtin::EncodeUtf8.builtin_id() as i64, slow_encode_utf8));
    cases.push((Builtin::DecodeUtf8.builtin_id() as i64, slow_decode_utf8));
    cases.push((Builtin::HeadList.builtin_id() as i64, slow_list_ops));
    cases.push((Builtin::TailList.builtin_id() as i64, slow_list_ops));
    cases.push((Builtin::NullList.builtin_id() as i64, slow_list_ops));
    cases.push((Builtin::MkCons.builtin_id() as i64, slow_list_ops));
    cases.push((Builtin::DropList.builtin_id() as i64, slow_list_ops));
    cases.push((Builtin::ChooseList.builtin_id() as i64, slow_choose_list));
    cases.push((Builtin::FstPair.builtin_id() as i64, slow_pair_ops));
    cases.push((Builtin::SndPair.builtin_id() as i64, slow_pair_ops));
    cases.push((Builtin::IfThenElse.builtin_id() as i64, slow_if));
    cases.push((Builtin::ChooseUnit.builtin_id() as i64, slow_choose_unit));
    cases.push((Builtin::Trace.builtin_id() as i64, slow_trace));
    cases.push((Builtin::ConstrData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::MapData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::ListData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::IData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::BData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::UnConstrData.builtin_id() as i64, slow_data_unpack));
    cases.push((Builtin::UnMapData.builtin_id() as i64, slow_data_unpack));
    cases.push((Builtin::UnListData.builtin_id() as i64, slow_data_unpack));
    cases.push((Builtin::UnIData.builtin_id() as i64, slow_data_unpack));
    cases.push((Builtin::UnBData.builtin_id() as i64, slow_data_unpack));
    cases.push((Builtin::EqualsData.builtin_id() as i64, slow_equals_data));
    cases.push((Builtin::MkPairData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::MkNilData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::MkNilPairData.builtin_id() as i64, slow_data_ctors));
    cases.push((Builtin::ChooseData.builtin_id() as i64, slow_choose_data));
    cases.push((Builtin::SerialiseData.builtin_id() as i64, slow_serialise));
    cases.push((Builtin::LengthOfArray.builtin_id() as i64, slow_array_ops));
    cases.push((Builtin::IndexArray.builtin_id() as i64, slow_array_ops));
    cases.push((Builtin::ListToArray.builtin_id() as i64, slow_array_ops));
    cases.push((Builtin::MemLoadI8.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadU8.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadI16.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadU16.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadI32.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadU32.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemLoadI64.builtin_id() as i64, slow_mem_load));
    cases.push((Builtin::MemStore8.builtin_id() as i64, slow_mem_store));
    cases.push((Builtin::MemStore16.builtin_id() as i64, slow_mem_store));
    cases.push((Builtin::MemStore32.builtin_id() as i64, slow_mem_store));
    cases.push((Builtin::MemStore64.builtin_id() as i64, slow_mem_store));
    cases.push((Builtin::MemCopy.builtin_id() as i64, slow_mem_copy));
    cases.push((Builtin::MemMove.builtin_id() as i64, slow_mem_copy));
    cases.push((Builtin::MemSet.builtin_id() as i64, slow_mem_set));
    cases.push((Builtin::MemCmp.builtin_id() as i64, slow_mem_cmp));
    cases.push((Builtin::MemInit.builtin_id() as i64, slow_mem_init));
    cases.push((Builtin::FfiLoad32.builtin_id() as i64, slow_ffi_load));
    cases.push((Builtin::FfiStore32.builtin_id() as i64, slow_ffi_store));
    cases.push((Builtin::FfiLoadI8.builtin_id() as i64, slow_ffi_load));
    cases.push((Builtin::FfiStore8.builtin_id() as i64, slow_ffi_store));
    cases.push((Builtin::FfiLoadU8.builtin_id() as i64, slow_ffi_load));
    cases.push((Builtin::FfiLoad16.builtin_id() as i64, slow_ffi_load));
    cases.push((Builtin::FfiStore16.builtin_id() as i64, slow_ffi_store));
    cases.push((Builtin::FfiLoad64.builtin_id() as i64, slow_ffi_load));
    cases.push((Builtin::FfiStore64.builtin_id() as i64, slow_ffi_store));
    cases.push((Builtin::FfiRead.builtin_id() as i64, slow_ffi_read));
    cases.push((Builtin::FfiWrite.builtin_id() as i64, slow_ffi_write));
    // NOTE: current builtin id is needed by case fns that branch on it.
    let mut open = 0usize;
    for (id, case_fn) in &cases {
        sb.f.local_get(0);
        sb.f.i64_const(*id);
        sb.f.i64_eq();
        sb.f.if_(BlockType::Result(ValType::I64));
        open += 1;
        sb.reset();
        case_fn(&mut sb);
        sb.f.else_();
    }
    sb.trap(E_UNSUPPORTED);
    for _ in 0..open {
        sb.f.end();
    }
    sb.f
}

fn emit_id_eq(sb: &mut SB, b: Builtin) -> u32 {
    let d = sb.temp();
    sb.f.local_get(0);
    sb.f.i64_const(b.builtin_id() as i64);
    sb.f.i64_eq();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(d);
    d
}

fn slow_add_sub_mul(sb: &mut SB) {
    // locals: 1=a, 2=b
    let abuf = sb.alloc_const(256);
    let bbuf = sb.alloc_const(256);
    let obuf = sb.alloc_const(512);
    let (sa, na) = sb.to_mag_call(1, abuf);
    let (sbv, nb) = sb.to_mag_call(2, bbuf);
    let is_mul = emit_id_eq(sb, Builtin::MultiplyInteger);
    sb.f.local_get(is_mul);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    // mul
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_mul;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let sign = sb.temp();
    sb.f.local_get(sa);
    sb.f.local_get(sbv);
    sb.f.i64_mul();
    sb.f.local_set(sign);
    let r = sb.from_mag_call(sign, obuf, n);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    // add/sub: effective sb sign
    let neg_b = sb.temp();
    sb.f.local_get(sbv);
    sb.f.i64_const(-1);
    sb.f.i64_mul();
    sb.f.local_set(neg_b);
    let is_sub = emit_id_eq(sb, Builtin::SubtractInteger);
    let sb_eff = sb.temp();
    sb.f.local_get(is_sub);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(neg_b);
    sb.f.else_();
    sb.f.local_get(sbv);
    sb.f.end();
    sb.f.local_set(sb_eff);
    // if sa == sb_eff: mag_add sign sa
    sb.f.local_get(sa);
    sb.f.local_get(sb_eff);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_add;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let r = sb.from_mag_call(sa, obuf, n);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    // cmp mags
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    let idx = sb.ctx.mag_cmp;
    sb.f.call(idx);
    let c = sb.temp();
    sb.f.local_set(c);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(0);
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_gt_s();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_sub;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let r = sb.from_mag_call(sa, obuf, n);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.else_();
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_sub;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let r = sb.from_mag_call(sb_eff, obuf, n);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    sb.f.i64_const(0);
}

fn slow_divmod(sb: &mut SB) {
    let abuf = sb.alloc_const(256);
    let bbuf = sb.alloc_const(256);
    let qbuf = sb.alloc_const(512);
    let rbuf = sb.alloc_const(512);
    let obuf = sb.alloc_const(512);
    let (sa, na) = sb.to_mag_call(1, abuf);
    let (sbv, nb) = sb.to_mag_call(2, bbuf);
    // b == 0?
    sb.f.local_get(sbv);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_DIV_ZERO);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(qbuf);
    sb.f.local_get(rbuf);
    let idx = sb.ctx.mag_divmod;
    sb.f.call(idx);
    let rn = sb.temp();
    sb.f.local_set(rn);
    let qn = sb.temp();
    sb.f.local_set(qn);
    // nonzero r?
    let r_nz = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(r_nz);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(rn);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    h_load_limb(&mut sb.f, rbuf, i);
    sb.f.i32_eqz();
    sb.f.i32_eqz();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(1);
    sb.f.local_set(r_nz);
    sb.f.end();
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let is_quot = emit_id_eq(sb, Builtin::QuotientInteger);
    let is_rem = emit_id_eq(sb, Builtin::RemainderInteger);
    let is_div = emit_id_eq(sb, Builtin::DivideInteger);
    // quot (trunc)
    sb.f.local_get(is_quot);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let sign = sb.temp();
    sb.f.local_get(sa);
    sb.f.local_get(sbv);
    sb.f.i64_mul();
    sb.f.local_set(sign);
    let r = sb.from_mag_call(sign, qbuf, qn);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    // rem (trunc)
    sb.f.local_get(is_rem);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let r = sb.from_mag_call(sa, rbuf, rn);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    // floor adjust needed? sa != sbv && r_nz
    let adj = sb.temp();
    sb.f.local_get(sa);
    sb.f.local_get(sbv);
    sb.f.i64_ne();
    sb.f.local_get(r_nz);
    sb.f.i64_const(1);
    sb.f.i64_eq();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(adj);
    // div (floor)
    sb.f.local_get(is_div);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(adj);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    // qmag+1: copy qbuf -> obuf trim? mag_add needs counts: use qn + onebuf
    let onebuf = sb.alloc_const(256);
    sb.f.local_get(onebuf);
    sb.f.i32_wrap_i64();
    sb.f.i32_const(1);
    sb.f.i32_store(memarg(2));
    // trim qn: use mag_add with counts (qn,1): result limbs count from mag_add (may include leading zeros? qbuf beyond qn+1 untouched garbage in obuf? mag_add writes max(qn,1) or +1 limbs only; from_mag trims by value so extra garbage limbs beyond returned n are ignored, but returned n may be qn with garbage top limb if q's top limbs zero... mag_add computes correctly limb-wise from inputs (zeros beyond counts read only within counts). qbuf limbs beyond qn not read. Returned n = max+carry: correct magnitude limbs produced. OK.
    sb.f.local_get(qbuf);
    sb.f.local_get(qn);
    sb.f.local_get(onebuf);
    sb.f.i64_const(1);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_add;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let sign = sb.temp();
    sb.f.local_get(sa);
    sb.f.local_get(sbv);
    sb.f.i64_mul();
    sb.f.local_set(sign);
    let r = sb.from_mag_call(sign, obuf, n);
    sb.f.local_get(r);
    sb.f.else_();
    let sign = sb.temp();
    sb.f.local_get(sa);
    sb.f.local_get(sbv);
    sb.f.i64_mul();
    sb.f.local_set(sign);
    let r = sb.from_mag_call(sign, qbuf, qn);
    sb.f.local_get(r);
    sb.f.end();
    sb.f.return_();
    sb.f.end();
    // mod (floor)
    sb.f.local_get(adj);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(bbuf);
    sb.f.local_get(nb);
    sb.f.local_get(rbuf);
    sb.f.local_get(rn);
    sb.f.local_get(obuf);
    let idx = sb.ctx.mag_sub;
    sb.f.call(idx);
    let n = sb.temp();
    sb.f.local_set(n);
    let r = sb.from_mag_call(sbv, obuf, n);
    sb.f.local_get(r);
    sb.f.return_();
    sb.f.end();
    let r = sb.from_mag_call(sa, rbuf, rn);
    sb.f.local_get(r);
}

fn slow_int_cmp(sb: &mut SB) {
    sb.f.local_get(1);
    sb.f.local_get(2);
    let idx = sb.ctx.cmp_int;
    sb.f.call(idx);
    let c = sb.temp();
    sb.f.local_set(c);
    let is_eq = emit_id_eq(sb, Builtin::EqualsInteger);
    sb.f.local_get(is_eq);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.encode_bool_from_i64_cond();
    sb.f.return_();
    sb.f.end();
    let is_lt = emit_id_eq(sb, Builtin::LessThanInteger);
    sb.f.local_get(is_lt);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.encode_bool_from_i64_cond();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.encode_bool_from_i64_cond();
}

fn slow_expmod(sb: &mut SB) {
    // args: 1=base, 2=exp, 3=mod
    let mbuf = sb.alloc_const(256);
    let (sm, nm) = sb.to_mag_call(3, mbuf);
    // mod must be > 0
    sb.f.local_get(sm);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // mod == 1?
    let m_eq_1 = sb.temp();
    sb.f.i64_const(0);
    sb.f.i32_wrap_i64();
    sb.f.local_get(mbuf);
    sb.f.i32_wrap_i64();
    sb.f.i32_load(memarg(2));
    sb.f.i32_eq();
    sb.f.local_get(nm);
    sb.f.i64_const(1);
    sb.f.i64_eq();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(m_eq_1);
    sb.f.local_get(m_eq_1);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(0);
    sb.f.return_();
    sb.f.end();
    let abuf = sb.alloc_const(256);
    let ebuf = sb.alloc_const(256);
    let qbuf = sb.alloc_const(512);
    let rbuf = sb.alloc_const(512);
    let pbuf = sb.alloc_const(512);
    let resbuf = sb.alloc_const(512);
    let basebuf = sb.alloc_const(256);
    let (sa, na) = sb.to_mag_call(1, abuf);
    let (se, ne) = sb.to_mag_call(2, ebuf);
    sb.f.local_get(se);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_UNSUPPORTED);
    sb.f.drop();
    sb.f.end();
    // base = a mod m (floor for possibly negative a; m>0): mag divmod then adjust
    sb.f.local_get(abuf);
    sb.f.local_get(na);
    sb.f.local_get(mbuf);
    sb.f.local_get(nm);
    sb.f.local_get(qbuf);
    sb.f.local_get(rbuf);
    let idx = sb.ctx.mag_divmod;
    sb.f.call(idx);
    let rn = sb.temp();
    sb.f.local_set(rn);
    let _qn = sb.temp();
    sb.f.local_set(_qn);
    // if sa<0 && r!=0: r = m - r  (mag_sub(mbuf,nm,rbuf,rn) -> basebuf)
    // nonzero check
    let r_nz = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(r_nz);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(rn);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    h_load_limb(&mut sb.f, rbuf, i);
    sb.f.i32_eqz();
    sb.f.i32_eqz();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(1);
    sb.f.local_set(r_nz);
    sb.f.end();
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let base_n = sb.temp();
    sb.f.local_get(sa);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(r_nz);
    sb.f.i64_const(1);
    sb.f.i64_eq();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(mbuf);
    sb.f.local_get(nm);
    sb.f.local_get(rbuf);
    sb.f.local_get(rn);
    sb.f.local_get(basebuf);
    let idx = sb.ctx.mag_sub;
    sb.f.call(idx);
    sb.f.local_set(base_n);
    sb.f.else_();
    // copy rbuf -> basebuf
    sb.f.local_get(basebuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rbuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rn);
    sb.f.i64_const(4);
    sb.f.i64_mul();
    sb.f.i32_wrap_i64();
    sb.f.memory_copy(0, 0);
    sb.f.local_get(rn);
    sb.f.local_set(base_n);
    sb.f.end();
    // res = 1 (resbuf[0]=1), res_n variable holds trimmed-ish count (use rn count from divmod ops)
    sb.f.local_get(resbuf);
    sb.f.i32_wrap_i64();
    sb.f.i32_const(1);
    sb.f.i32_store(memarg(2));
    let res_n = sb.temp();
    sb.f.i64_const(1);
    sb.f.local_set(res_n);
    // total bits of exp: trim ne then bitlen
    let en = sb.temp();
    sb.f.local_get(ne);
    sb.f.local_set(en);
    let idxl = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(en);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(en);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, ebuf, idxl);
    sb.f.i32_eqz();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(en);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(en);
    sb.f.else_();
    sb.f.br(2);
    sb.f.end();
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let bit = sb.temp();
    sb.f.i64_const(-1);
    sb.f.local_set(bit);
    sb.f.local_get(en);
    sb.f.i64_const(0);
    sb.f.i64_gt_s();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(en);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, ebuf, idxl);
    let x = sb.temp();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(x);
    let bl = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(bl);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(x);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(bl);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(bl);
    sb.f.local_get(x);
    sb.f.i64_const(1);
    sb.f.i64_shr_u();
    sb.f.local_set(x);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(en);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.i64_const(32);
    sb.f.i64_mul();
    sb.f.local_get(bl);
    sb.f.i64_add();
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(bit);
    sb.f.end();
    // main loop over bits
    let prod_n = sb.temp();
    let qn2 = sb.temp();
    let rn2 = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(bit);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.br_if(1);
    // res = res*res mod m
    sb.f.local_get(resbuf);
    sb.f.local_get(res_n);
    sb.f.local_get(resbuf);
    sb.f.local_get(res_n);
    sb.f.local_get(pbuf);
    let idx = sb.ctx.mag_mul;
    sb.f.call(idx);
    sb.f.local_set(prod_n);
    sb.f.local_get(pbuf);
    sb.f.local_get(prod_n);
    sb.f.local_get(mbuf);
    sb.f.local_get(nm);
    sb.f.local_get(qbuf);
    sb.f.local_get(rbuf);
    let idx = sb.ctx.mag_divmod;
    sb.f.call(idx);
    sb.f.local_set(rn2);
    sb.f.local_set(qn2);
    sb.f.local_get(resbuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rbuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rn2);
    sb.f.i64_const(4);
    sb.f.i64_mul();
    sb.f.i32_wrap_i64();
    sb.f.memory_copy(0, 0);
    sb.f.local_get(rn2);
    sb.f.local_set(res_n);
    // if bit set: res = res*base mod m
    sb.f.local_get(bit);
    sb.f.i64_const(5);
    sb.f.i64_shr_u();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, ebuf, idxl);
    sb.f.local_get(bit);
    sb.f.i64_const(31);
    sb.f.i64_and();
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.i32_const(1);
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(resbuf);
    sb.f.local_get(res_n);
    sb.f.local_get(basebuf);
    sb.f.local_get(base_n);
    sb.f.local_get(pbuf);
    let idx = sb.ctx.mag_mul;
    sb.f.call(idx);
    sb.f.local_set(prod_n);
    sb.f.local_get(pbuf);
    sb.f.local_get(prod_n);
    sb.f.local_get(mbuf);
    sb.f.local_get(nm);
    sb.f.local_get(qbuf);
    sb.f.local_get(rbuf);
    let idx = sb.ctx.mag_divmod;
    sb.f.call(idx);
    sb.f.local_set(rn2);
    sb.f.local_set(qn2);
    sb.f.local_get(resbuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rbuf);
    sb.f.i32_wrap_i64();
    sb.f.local_get(rn2);
    sb.f.i64_const(4);
    sb.f.i64_mul();
    sb.f.i32_wrap_i64();
    sb.f.memory_copy(0, 0);
    sb.f.local_get(rn2);
    sb.f.local_set(res_n);
    sb.f.end();
    sb.f.local_get(bit);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(bit);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let one = sb.temp();
    sb.f.i64_const(1);
    sb.f.local_set(one);
    let r = sb.from_mag_call(one, resbuf, res_n);
    sb.f.local_get(r);
}

fn slow_i32div(sb: &mut SB) {
    // x,y held as canonical i32-in-i64 in temps.
    let x64 = sb.to_i64(1);
    let y64 = sb.to_i64(2);
    let x = sb.temp();
    let y = sb.temp();
    sb.f.local_get(x64);
    sb.f.i32_wrap_i64();
    sb.f.i64_extend_i32_s();
    sb.f.local_set(x);
    sb.f.local_get(y64);
    sb.f.i32_wrap_i64();
    sb.f.i64_extend_i32_s();
    sb.f.local_set(y);
    let is_divs = emit_id_eq(sb, Builtin::I32DivS);
    let is_rems = emit_id_eq(sb, Builtin::I32RemS);
    let is_divu = emit_id_eq(sb, Builtin::I32DivU);
    let ovf = sb.temp();
    sb.f.local_get(x);
    sb.f.i64_const(i32::MIN as i64);
    sb.f.i64_eq();
    sb.f.local_get(y);
    sb.f.i64_const(-1);
    sb.f.i64_eq();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(ovf);
    // y == 0 -> trap
    sb.f.local_get(y);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_DIV_ZERO);
    sb.f.drop();
    sb.f.end();
    // DivS overflow -> trap
    sb.f.local_get(ovf);
    sb.f.local_get(is_divs);
    sb.f.i64_mul();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let res = sb.temp();
    // nested if(result i64)
    sb.f.local_get(ovf);
    sb.f.local_get(is_rems);
    sb.f.i64_mul();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(0);
    sb.f.else_();
    sb.f.local_get(is_divs);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(x);
    sb.f.i32_wrap_i64();
    sb.f.local_get(y);
    sb.f.i32_wrap_i64();
    sb.f.i32_div_s();
    sb.f.i64_extend_i32_s();
    sb.f.else_();
    sb.f.local_get(is_rems);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(x);
    sb.f.i32_wrap_i64();
    sb.f.local_get(y);
    sb.f.i32_wrap_i64();
    sb.f.i32_rem_s();
    sb.f.i64_extend_i32_s();
    sb.f.else_();
    sb.f.local_get(is_divu);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(x);
    sb.f.i32_wrap_i64();
    sb.f.local_get(y);
    sb.f.i32_wrap_i64();
    sb.f.i32_div_u();
    sb.f.i64_extend_i32_s();
    sb.f.else_();
    sb.f.local_get(x);
    sb.f.i32_wrap_i64();
    sb.f.local_get(y);
    sb.f.i32_wrap_i64();
    sb.f.i32_rem_u();
    sb.f.i64_extend_i32_s();
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(res);
    sb.f.local_get(res);
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_fixed_div(sb: &mut SB) {
    let x64 = sb.to_i64(1);
    let y64 = sb.to_i64(2);
    let x = sb.temp();
    let y = sb.temp();
    sb.f.local_get(x64);
    sb.f.i32_wrap_i64();
    sb.f.i64_extend_i32_s();
    sb.f.local_set(x);
    sb.f.local_get(y64);
    sb.f.i32_wrap_i64();
    sb.f.i64_extend_i32_s();
    sb.f.local_set(y);
    let res = sb.temp();
    let lhs = sb.temp();
    let rhs = sb.temp();
    sb.f.local_get(x);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(x);
    sb.f.else_();
    sb.f.local_get(x);
    sb.f.i64_const(-1);
    sb.f.i64_mul();
    sb.f.end();
    sb.f.local_set(lhs);
    sb.f.local_get(lhs);
    sb.f.i64_const(14);
    sb.f.i64_shr_u();
    sb.f.local_set(lhs);
    sb.f.local_get(y);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(y);
    sb.f.else_();
    sb.f.local_get(y);
    sb.f.i64_const(-1);
    sb.f.i64_mul();
    sb.f.end();
    sb.f.local_set(rhs);
    sb.f.local_get(lhs);
    sb.f.local_get(rhs);
    sb.f.i64_ge_u();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(x);
    sb.f.local_get(y);
    sb.f.i64_xor();
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(i32::MIN as i64);
    sb.f.else_();
    sb.f.i64_const(i32::MAX as i64);
    sb.f.end();
    sb.f.else_();
    // y != 0 here (if y==0 then rhs==0<=lhs so saturating branch taken)
    sb.f.local_get(x);
    sb.f.i64_const(16);
    sb.f.i64_shl();
    sb.f.local_get(y);
    sb.f.i64_div_s();
    sb.f.i32_wrap_i64();
    sb.f.i64_extend_i32_s();
    sb.f.end();
    sb.f.local_set(res);
    sb.f.local_get(res);
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_f32(sb: &mut SB) {
    let a = sb.to_i64(1);
    let b = sb.to_i64(2);
    for v in [a, b] {
        sb.f.local_get(v);
        sb.f.i64_const(0);
        sb.f.i64_lt_s();
        sb.f.local_get(v);
        sb.f.i64_const(4294967296);
        sb.f.i64_ge_s();
        sb.f.i32_or();
        sb.f.if_(BlockType::Empty);
        sb.trap(E_NOT_INT);
        sb.f.drop();
        sb.f.end();
    }
    let is_lt = emit_id_eq(sb, Builtin::F32Lt);
    sb.f.local_get(is_lt);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(VAL_TRUE as i64);
    sb.f.i64_const(VAL_FALSE as i64);
    sb.f.local_get(a);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.local_get(b);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.f32_lt();
    sb.f.select();
    sb.f.return_();
    sb.f.end();
    let is_add = emit_id_eq(sb, Builtin::F32Add);
    let is_sub = emit_id_eq(sb, Builtin::F32Sub);
    let is_mul = emit_id_eq(sb, Builtin::F32Mul);
    sb.f.local_get(is_add);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F32));
    sb.f.local_get(a);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.local_get(b);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.f32_add();
    sb.f.else_();
    sb.f.local_get(is_sub);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F32));
    sb.f.local_get(a);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.local_get(b);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.f32_sub();
    sb.f.else_();
    sb.f.local_get(is_mul);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F32));
    sb.f.local_get(a);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.local_get(b);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.f32_mul();
    sb.f.else_();
    sb.f.local_get(a);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.local_get(b);
    sb.f.i32_wrap_i64();
    sb.f.f32_reinterpret_i32();
    sb.f.f32_div();
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.i32_reinterpret_f32();
    sb.f.i64_extend_i32_u();
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_f64(sb: &mut SB) {
    let a = sb.to_i64(1);
    let b = sb.to_i64(2);
    let is_lt = emit_id_eq(sb, Builtin::F64Lt);
    sb.f.local_get(is_lt);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(VAL_TRUE as i64);
    sb.f.i64_const(VAL_FALSE as i64);
    sb.f.local_get(a);
    sb.f.f64_reinterpret_i64();
    sb.f.local_get(b);
    sb.f.f64_reinterpret_i64();
    sb.f.f64_lt();
    sb.f.select();
    sb.f.return_();
    sb.f.end();
    let is_add = emit_id_eq(sb, Builtin::F64Add);
    let is_sub = emit_id_eq(sb, Builtin::F64Sub);
    let is_mul = emit_id_eq(sb, Builtin::F64Mul);
    sb.f.local_get(is_add);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F64));
    sb.f.local_get(a);
    sb.f.f64_reinterpret_i64();
    sb.f.local_get(b);
    sb.f.f64_reinterpret_i64();
    sb.f.f64_add();
    sb.f.else_();
    sb.f.local_get(is_sub);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F64));
    sb.f.local_get(a);
    sb.f.f64_reinterpret_i64();
    sb.f.local_get(b);
    sb.f.f64_reinterpret_i64();
    sb.f.f64_sub();
    sb.f.else_();
    sb.f.local_get(is_mul);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::F64));
    sb.f.local_get(a);
    sb.f.f64_reinterpret_i64();
    sb.f.local_get(b);
    sb.f.f64_reinterpret_i64();
    sb.f.f64_mul();
    sb.f.else_();
    sb.f.local_get(a);
    sb.f.f64_reinterpret_i64();
    sb.f.local_get(b);
    sb.f.f64_reinterpret_i64();
    sb.f.f64_div();
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.i64_reinterpret_f64();
    let bits = sb.temp();
    sb.f.local_set(bits);
    sb.f.local_get(bits);
    let idx = sb.ctx.bi_from_i64;
    sb.f.call(idx);
}

fn slow_bs_len(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_bs_append(sb: &mut SB) {
    let oa = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let ob = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let la = sb.load_at(oa, 8);
    let lb = sb.load_at(ob, 8);
    let total = sb.temp();
    sb.f.local_get(la);
    sb.f.local_get(lb);
    sb.f.i64_add();
    sb.f.local_set(total);
    let size = sb.temp();
    sb.f.local_get(total);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, total);
    sb.mem_copy_at(obj, 16, oa, 16, la);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(la);
    sb.f.i64_add();
    let d = sb.temp();
    sb.f.local_set(d);
    sb.mem_copy_at(d, 0, ob, 16, lb);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

impl SB {
    fn mem_copy_at(&mut self, dst_base: u32, dst_off: i64, src_base: u32, src_off: i64, len: u32) {
        let d = self.temp();
        let s = self.temp();
        self.f.local_get(dst_base);
        self.f.i64_const(dst_off);
        self.f.i64_add();
        self.f.local_set(d);
        self.f.local_get(src_base);
        self.f.i64_const(src_off);
        self.f.i64_add();
        self.f.local_set(s);
        self.mem_copy(d, s, len);
    }
}

fn slow_bs_cons(sb: &mut SB) {
    // args: 1=byte, 2=bs
    let byte = sb.to_i64(1);
    sb.f.local_get(byte);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(byte);
    sb.f.i64_const(255);
    sb.f.i64_gt_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let o = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let total = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(total);
    let size = sb.temp();
    sb.f.local_get(total);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, total);
    // store byte at obj+16
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(byte);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.mem_copy_at(obj, 17, o, 16, len);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_bs_slice(sb: &mut SB) {
    // args: 1=start, 2=len, 3=bs
    let o = sb.check_heap(3, HEAP_BYTESTRING as i64);
    let blen = sb.load_at(o, 8);
    let start_i = sb.to_i64(1);
    let len_i = sb.to_i64(2);
    // clamp start [0, blen]
    let start = sb.temp();
    sb.f.local_get(start_i);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(0);
    sb.f.else_();
    sb.f.local_get(start_i);
    sb.f.local_get(blen);
    sb.f.i64_gt_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(blen);
    sb.f.else_();
    sb.f.local_get(start_i);
    sb.f.end();
    sb.f.end();
    sb.f.local_set(start);
    // take = len<=0 ? 0 : min(len, blen-start)
    let take = sb.temp();
    sb.f.local_get(len_i);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(0);
    sb.f.else_();
    sb.f.local_get(blen);
    sb.f.local_get(start);
    sb.f.i64_sub();
    sb.f.local_get(len_i);
    sb.f.i64_le_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(blen);
    sb.f.local_get(start);
    sb.f.i64_sub();
    sb.f.else_();
    sb.f.local_get(len_i);
    sb.f.end();
    sb.f.end();
    sb.f.local_set(take);
    let size = sb.temp();
    sb.f.local_get(take);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, take);
    let src = sb.temp();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(start);
    sb.f.i64_add();
    sb.f.local_set(src);
    sb.mem_copy_at(obj, 16, src, 0, take);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_bs_index(sb: &mut SB) {
    // args: 1=bs, 2=idx
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let idx = sb.to_i64(2);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(idx);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_bs_cmp_op(sb: &mut SB) {
    sb.f.local_get(1);
    sb.f.local_get(2);
    let idx = sb.ctx.bs_cmp;
    sb.f.call(idx);
    let c = sb.temp();
    sb.f.local_set(c);
    let is_eq = emit_id_eq(sb, Builtin::EqualsByteString);
    sb.f.local_get(is_eq);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.encode_bool_from_i64_cond();
    sb.f.return_();
    sb.f.end();
    let is_lt = emit_id_eq(sb, Builtin::LessThanByteString);
    sb.f.local_get(is_lt);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.encode_bool_from_i64_cond();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.encode_bool_from_i64_cond();
}

fn slow_int_to_bs(sb: &mut SB) {
    // args: 1=bigEndian(0/1 fixnum), 2=len, 3=value
    let be = sb.to_i64(1);
    let req = sb.to_i64(2);
    sb.f.local_get(req);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(req);
    sb.f.i64_const(8192);
    sb.f.i64_gt_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let buf = sb.alloc_const(256);
    let (sign, n) = sb.to_mag_call(3, buf);
    sb.f.local_get(sign);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // magbytes: trim top zero limbs -> tn; bc = (tn-1)*4 + bytelen(top)
    let tn = sb.temp();
    sb.f.local_get(n);
    sb.f.local_set(tn);
    let idxl = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(tn);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(tn);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, buf, idxl);
    sb.f.i32_eqz();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(tn);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(tn);
    sb.f.else_();
    sb.f.br(2);
    sb.f.end();
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let bc = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(bc);
    sb.f.local_get(tn);
    sb.f.i64_const(0);
    sb.f.i64_gt_s();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(tn);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.i64_const(4);
    sb.f.i64_mul();
    sb.f.local_set(bc);
    sb.f.local_get(tn);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, buf, idxl);
    let top = sb.temp();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(top);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(top);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(bc);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(bc);
    sb.f.local_get(top);
    sb.f.i64_const(8);
    sb.f.i64_shr_u();
    sb.f.local_set(top);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    // outlen = req==0 ? bc : req ; if bc>outlen && req!=0 trap
    let outlen = sb.temp();
    sb.f.local_get(req);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(bc);
    sb.f.else_();
    sb.f.local_get(req);
    sb.f.end();
    sb.f.local_set(outlen);
    sb.f.local_get(req);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.local_get(bc);
    sb.f.local_get(req);
    sb.f.i64_gt_s();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let size = sb.temp();
    sb.f.local_get(outlen);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, outlen);
    // zero-fill data region
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_const(0);
    sb.f.local_get(outlen);
    sb.f.i32_wrap_i64();
    sb.f.memory_fill(0);
    // write mag bytes: for j in 0..bc: byte=magbyte(j) at out + (be? outlen-1-j : j)
    let j = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(j);
    let byte = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(j);
    sb.f.local_get(bc);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(j);
    sb.f.i64_const(2);
    sb.f.i64_shr_u();
    sb.f.local_set(idxl);
    h_load_limb(&mut sb.f, buf, idxl);
    sb.f.i64_extend_i32_u();
    sb.f.local_get(j);
    sb.f.i64_const(3);
    sb.f.i64_and();
    sb.f.i64_const(3);
    sb.f.i64_mul();
    sb.f.i64_shr_u();
    sb.f.i64_const(255);
    sb.f.i64_and();
    sb.f.local_set(byte);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(be);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(outlen);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_get(j);
    sb.f.i64_sub();
    sb.f.else_();
    sb.f.local_get(j);
    sb.f.end();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(byte);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(j);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(j);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_bs_to_int(sb: &mut SB) {
    // args: 1=bigEndian, 2=bs
    let be = sb.to_i64(1);
    let o = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let buf = sb.alloc_const(4 * 4200);
    // zero buf (4200*4 bytes) — only need ceil(len/4) limbs but zero all allocated
    sb.f.local_get(buf);
    sb.f.i32_wrap_i64();
    sb.f.i32_const(0);
    sb.f.i32_const((4 * 4200) as i32);
    sb.f.memory_fill(0);
    // for pos in 0..len: byte = bs[pos]; magbyte index = be ? len-1-pos : pos
    let pos = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(pos);
    let byte = sb.temp();
    let mpos = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(pos);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(pos);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(byte);
    sb.f.local_get(be);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_get(pos);
    sb.f.i64_sub();
    sb.f.else_();
    sb.f.local_get(pos);
    sb.f.end();
    sb.f.local_set(mpos);
    // limb = mpos>>2 ; shift = 8*(mpos&3); buf[limb] |= byte<<shift
    let limb_i = sb.temp();
    sb.f.local_get(mpos);
    sb.f.i64_const(2);
    sb.f.i64_shr_u();
    sb.f.local_set(limb_i);
    h_load_limb(&mut sb.f, buf, limb_i);
    sb.f.i64_extend_i32_u();
    sb.f.local_get(byte);
    sb.f.local_get(mpos);
    sb.f.i64_const(3);
    sb.f.i64_and();
    sb.f.i64_const(3);
    sb.f.i64_mul();
    sb.f.i64_shl();
    sb.f.i64_or();
    let nv = sb.temp();
    sb.f.local_set(nv);
    h_store_limb(&mut sb.f, buf, limb_i, nv);
    sb.f.local_get(pos);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(pos);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let nlimbs = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(3);
    sb.f.i64_add();
    sb.f.i64_const(2);
    sb.f.i64_shr_u();
    sb.f.local_set(nlimbs);
    let one = sb.temp();
    sb.f.i64_const(1);
    sb.f.local_set(one);
    let r = sb.from_mag_call(one, buf, nlimbs);
    sb.f.local_get(r);
}

fn slow_bs_bitwise(sb: &mut SB) {
    // args: 1=padBool, 2=a, 3=b ; op from id
    let pad = sb.to_i64(1);
    let oa = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let ob = sb.check_heap(3, HEAP_BYTESTRING as i64);
    let la = sb.load_at(oa, 8);
    let lb = sb.load_at(ob, 8);
    let shorter = sb.temp();
    let longerlen = sb.temp();
    let longer_obj = sb.temp();
    sb.f.local_get(la);
    sb.f.local_get(lb);
    sb.f.i64_le_s();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(la);
    sb.f.local_set(shorter);
    sb.f.local_get(lb);
    sb.f.local_set(longerlen);
    sb.f.local_get(ob);
    sb.f.local_set(longer_obj);
    sb.f.else_();
    sb.f.local_get(lb);
    sb.f.local_set(shorter);
    sb.f.local_get(la);
    sb.f.local_set(longerlen);
    sb.f.local_get(oa);
    sb.f.local_set(longer_obj);
    sb.f.end();
    let outlen = sb.temp();
    sb.f.local_get(pad);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(longerlen);
    sb.f.else_();
    sb.f.local_get(shorter);
    sb.f.end();
    sb.f.local_set(outlen);
    let size = sb.temp();
    sb.f.local_get(outlen);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, outlen);
    let is_and = emit_id_eq(sb, Builtin::AndByteString);
    let is_or = emit_id_eq(sb, Builtin::OrByteString);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    let ba = sb.temp();
    let bb = sb.temp();
    let v = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(shorter);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(oa);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(ba);
    sb.f.local_get(ob);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(bb);
    sb.f.local_get(is_and);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(ba);
    sb.f.local_get(bb);
    sb.f.i64_and();
    sb.f.else_();
    sb.f.local_get(is_or);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(ba);
    sb.f.local_get(bb);
    sb.f.i64_or();
    sb.f.else_();
    sb.f.local_get(ba);
    sb.f.local_get(bb);
    sb.f.i64_xor();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(v);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(v);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    // pad tail: copy longer[shorter..outlen]
    sb.f.local_get(pad);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.local_get(longerlen);
    sb.f.local_get(shorter);
    sb.f.i64_gt_s();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    let tail_len = sb.temp();
    sb.f.local_get(longerlen);
    sb.f.local_get(shorter);
    sb.f.i64_sub();
    sb.f.local_set(tail_len);
    let dst = sb.temp();
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(shorter);
    sb.f.i64_add();
    sb.f.local_set(dst);
    let src = sb.temp();
    sb.f.local_get(longer_obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(shorter);
    sb.f.i64_add();
    sb.f.local_set(src);
    sb.mem_copy(dst, src, tail_len);
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_bs_complement(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i32_const(255);
    sb.f.i32_xor();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_bs_countbits(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let i = sb.temp();
    let sum = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.i64_const(0);
    sb.f.local_set(sum);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(sum);
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i32_popcnt();
    sb.f.i64_extend_i32_u();
    sb.f.i64_add();
    sb.f.local_set(sum);
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(sum);
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_bs_firstbit(sb: &mut SB) {
    // findFirstSetBit semantics: scan from last byte backward; first set bit of that byte (trailing zeros); result = 8*(zero bytes from end) + tz(byte); -1 if none.
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let i = sb.temp(); // index from end (0-based from last)
    let byte = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_get(i);
    sb.f.i64_sub();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(byte);
    sb.f.local_get(byte);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    // tz count in byte (i64): loop
    let tz = sb.temp();
    let x = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(tz);
    sb.f.local_get(byte);
    sb.f.local_set(x);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(x);
    sb.f.i64_const(1);
    sb.f.i64_and();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.br_if(1);
    sb.f.local_get(tz);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(tz);
    sb.f.local_get(x);
    sb.f.i64_const(1);
    sb.f.i64_shr_u();
    sb.f.local_set(x);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(i);
    sb.f.i64_const(3);
    sb.f.i64_shl();
    sb.f.local_get(tz);
    sb.f.i64_add();
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.i64_const(-1);
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_read_bit(sb: &mut SB) {
    // args: 1=bs, 2=index(big endian bit index)
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let idx = sb.to_i64(2);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(idx);
    sb.f.local_get(len);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_ge_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    // flip_ix = len-1-(idx>>3); little = idx&7; (bs[flip]>>little)&1
    let flip = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_get(idx);
    sb.f.i64_const(3);
    sb.f.i64_shr_u();
    sb.f.i64_sub();
    sb.f.local_set(flip);
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(flip);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(idx);
    sb.f.i64_const(7);
    sb.f.i64_and();
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.i32_const(1);
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.i64_const(1);
    sb.f.i64_shl();
}

fn slow_write_bits(sb: &mut SB) {
    // args: 1=bs, 2=listOfIndices, 3=bit(0/1)
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let bitv = sb.to_i64(3);
    sb.f.local_get(bitv);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(bitv);
    sb.f.i64_const(1);
    sb.f.i64_gt_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let lo = sb.check_heap(2, HEAP_LIST as i64);
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    sb.mem_copy_at(obj, 16, o, 16, len);
    let cur = sb.load_at(lo, 16);
    sb.f.local_get(cur);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    // walk list: while cur != 0 { idx = load64(cur) -> to_i64 via int_to_i64 call on the fly; validate; set/clear bit; cur=load64(cur+8) }
    // Note: idx Val in local via load; conversion needs call: use sb.to_i64 on a temp holding Val.
    let idx_val = sb.temp();
    let cur_l = cur;
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(cur_l);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(cur_l);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(idx_val);
    let idx = sb.to_i64(idx_val);
    // validate idx in [0, len*8)
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(idx);
    sb.f.local_get(len);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_ge_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    // big_ix = idx>>3; little = idx&7; flip_ix = len-1-big_ix
    let flip = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_get(idx);
    sb.f.i64_const(3);
    sb.f.i64_shr_u();
    sb.f.i64_sub();
    sb.f.local_set(flip);
    let addr = sb.temp();
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(flip);
    sb.f.i64_add();
    sb.f.local_set(addr);
    // mask = 1<<(idx&7)
    let mask = sb.temp();
    sb.f.i32_const(1);
    sb.f.local_get(idx);
    sb.f.i64_const(7);
    sb.f.i64_and();
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(mask);
    // cur byte
    let cur_b = sb.temp();
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(cur_b);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(bitv);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I32));
    sb.f.local_get(cur_b);
    sb.f.i32_wrap_i64();
    sb.f.local_get(mask);
    sb.f.i32_wrap_i64();
    sb.f.i32_or();
    sb.f.else_();
    sb.f.local_get(cur_b);
    sb.f.i32_wrap_i64();
    sb.f.local_get(mask);
    sb.f.i32_wrap_i64();
    sb.f.i32_const(-1);
    sb.f.i32_xor();
    sb.f.i32_and();
    sb.f.end();
    sb.f.i32_store8(memarg(0));
    // cur = next
    sb.f.local_get(cur_l);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(cur_l);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_replicate(sb: &mut SB) {
    // args: 1=count, 2=byte
    let count = sb.to_i64(1);
    let byte = sb.to_i64(2);
    sb.f.local_get(byte);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(byte);
    sb.f.i64_const(255);
    sb.f.i64_gt_s();
    sb.f.i32_or();
    sb.f.local_get(count);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.i32_or();
    sb.f.local_get(count);
    sb.f.i64_const(8192);
    sb.f.i64_gt_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let size = sb.temp();
    sb.f.local_get(count);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, count);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(byte);
    sb.f.i32_wrap_i64();
    sb.f.local_get(count);
    sb.f.i32_wrap_i64();
    sb.f.memory_fill(0);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_shift_bs(sb: &mut SB) {
    // args: 1=bs, 2=shift -- mirrors builtins::shift_bytestring exactly.
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let shift = sb.to_i64(2);
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_const(0);
    sb.f.local_get(len);
    sb.f.i32_wrap_i64();
    sb.f.memory_fill(0);
    let trivial = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.local_get(shift);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.i32_or();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(trivial);
    let bitlen = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.local_set(bitlen);
    let mag = sb.temp();
    sb.f.local_get(shift);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(shift);
    sb.f.else_();
    sb.f.local_get(shift);
    sb.f.i64_const(-1);
    sb.f.i64_mul();
    sb.f.end();
    sb.f.local_set(mag);
    let too_big = sb.temp();
    sb.f.local_get(mag);
    sb.f.local_get(bitlen);
    sb.f.i64_ge_s();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(too_big);
    sb.f.local_get(trivial);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.mem_copy_at(obj, 16, o, 16, len);
    sb.f.else_();
    sb.f.local_get(too_big);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    let big = sb.temp();
    let small = sb.temp();
    sb.f.local_get(mag);
    sb.f.i64_const(3);
    sb.f.i64_shr_u();
    sb.f.local_set(big);
    sb.f.local_get(mag);
    sb.f.i64_const(7);
    sb.f.i64_and();
    sb.f.local_set(small);
    let copy_len = sb.temp();
    sb.f.local_get(len);
    sb.f.local_get(big);
    sb.f.i64_sub();
    sb.f.local_set(copy_len);
    sb.f.local_get(shift);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Empty);
    // right shift
    let dst = sb.temp();
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(big);
    sb.f.i64_add();
    sb.f.local_set(dst);
    sb.mem_copy_at(dst, 0, o, 16, copy_len);
    sb.f.local_get(small);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let inv = sb.temp();
    sb.f.i64_const(8);
    sb.f.local_get(small);
    sb.f.i64_sub();
    sb.f.local_set(inv);
    let mask = sb.temp();
    sb.f.i32_const(0xff);
    sb.f.local_get(inv);
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(mask);
    let i = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(i);
    let addr_i = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(big);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.local_set(addr_i);
    // store addr (for store8), then value = (cur>>small) | ((prev&mask)<<inv)
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(small);
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.local_get(addr_i);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(mask);
    sb.f.i32_wrap_i64();
    sb.f.i32_and();
    sb.f.local_get(inv);
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.i32_or();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    // out[big] >>= small
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(big);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(small);
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(addr_i);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(big);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.end();
    sb.f.else_();
    // left shift
    let src = sb.temp();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(big);
    sb.f.i64_add();
    sb.f.local_set(src);
    sb.mem_copy_at(obj, 16, src, 0, copy_len);
    sb.f.local_get(small);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let inv = sb.temp();
    sb.f.i64_const(8);
    sb.f.local_get(small);
    sb.f.i64_sub();
    sb.f.local_set(inv);
    let mask = sb.temp();
    sb.f.i32_const(0xff);
    sb.f.local_get(inv);
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(mask);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    let lim = sb.temp();
    sb.f.local_get(copy_len);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(lim);
    let addr_i = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(lim);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.local_set(addr_i);
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(small);
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.local_get(addr_i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(mask);
    sb.f.i32_wrap_i64();
    sb.f.i32_and();
    sb.f.local_get(inv);
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.i32_or();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    // out[copy_len-1] <<= small : single i32 expression with addr pushed first
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(lim);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(small);
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(addr_i);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(lim);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(addr_i);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_rotate_bs(sb: &mut SB) {
    // args: 1=bs, 2=rot ; mirrors builtins::rotate_bytestring
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let rot_i = sb.to_i64(2);
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    let bit_len = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.local_set(bit_len);
    sb.f.local_get(len);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    let eff = sb.temp();
    sb.f.local_get(rot_i);
    sb.f.local_get(bit_len);
    sb.f.i64_rem_s();
    sb.f.local_get(bit_len);
    sb.f.i64_add();
    sb.f.local_get(bit_len);
    sb.f.i64_rem_s();
    sb.f.local_set(eff);
    let big = sb.temp();
    let small = sb.temp();
    sb.f.local_get(eff);
    sb.f.i64_const(3);
    sb.f.i64_shr_u();
    sb.f.local_set(big);
    sb.f.local_get(eff);
    sb.f.i64_const(7);
    sb.f.i64_and();
    sb.f.local_set(small);
    let p = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(p);
    let sp = sb.temp();
    let nx = sb.temp();
    let inv = sb.temp();
    sb.f.i64_const(8);
    sb.f.local_get(small);
    sb.f.i64_sub();
    sb.f.local_set(inv);
    let dst = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(p);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(p);
    sb.f.local_get(big);
    sb.f.i64_add();
    sb.f.local_get(len);
    sb.f.i64_rem_s();
    sb.f.local_set(sp);
    sb.f.local_get(sp);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_get(len);
    sb.f.i64_rem_s();
    sb.f.local_set(nx);
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(p);
    sb.f.i64_add();
    sb.f.local_set(dst);
    // stack: [dst32] value=(bs[sp]<<small) | (small==0?0: bs[nx]>>inv)
    sb.f.local_get(dst);
    sb.f.i32_wrap_i64();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(sp);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(small);
    sb.f.i32_wrap_i64();
    sb.f.i32_shl();
    sb.f.local_get(small);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I32));
    sb.f.i32_const(0);
    sb.f.else_();
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(nx);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(inv);
    sb.f.i32_wrap_i64();
    sb.f.i32_shr_u();
    sb.f.end();
    sb.f.i32_or();
    sb.f.i32_store8(memarg(0));
    sb.f.local_get(p);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(p);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_str_append(sb: &mut SB) {
    let oa = sb.check_heap(1, HEAP_STRING as i64);
    let ob = sb.check_heap(2, HEAP_STRING as i64);
    let la = sb.load_at(oa, 8);
    let lb = sb.load_at(ob, 8);
    let total = sb.temp();
    sb.f.local_get(la);
    sb.f.local_get(lb);
    sb.f.i64_add();
    sb.f.local_set(total);
    let size = sb.temp();
    sb.f.local_get(total);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_STRING as i64);
    sb.store_local(obj, 8, total);
    sb.mem_copy_at(obj, 16, oa, 16, la);
    let dst = sb.temp();
    sb.f.local_get(obj);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(la);
    sb.f.i64_add();
    sb.f.local_set(dst);
    sb.mem_copy_at(dst, 0, ob, 16, lb);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_str_equals(sb: &mut SB) {
    let oa = sb.check_heap(1, HEAP_STRING as i64);
    let ob = sb.check_heap(2, HEAP_STRING as i64);
    let la = sb.load_at(oa, 8);
    let lb = sb.load_at(ob, 8);
    sb.f.local_get(la);
    sb.f.local_get(lb);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    // equal lengths: byte compare loop with early false via block br
    sb.f.block(BlockType::Result(ValType::I64));
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(la);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    sb.f.local_get(oa);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.local_get(ob);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i32_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.i64_const(VAL_FALSE as i64);
    sb.f.br(3);
    sb.f.end();
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.i64_const(VAL_TRUE as i64);
    sb.f.end();
    sb.f.else_();
    sb.f.i64_const(VAL_FALSE as i64);
    sb.f.end();
}

fn slow_encode_utf8(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_STRING as i64);
    let len = sb.load_at(o, 8);
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    sb.mem_copy_at(obj, 16, o, 16, len);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_decode_utf8(sb: &mut SB) {
    // validate UTF-8 (reject overlong/surrogates/>U+10FFFF), then copy to string obj
    let o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let i = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(i);
    let b0 = sb.temp();
    let b1 = sb.temp();
    let _b2 = sb.temp();
    let cp = sb.temp();
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(i);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.br_if(1);
    // b0 = byte(i)
    sb.f.local_get(o);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_get(i);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.local_set(b0);
    // classify
    sb.f.local_get(b0);
    sb.f.i64_const(0x80);
    sb.f.i64_lt_u();
    sb.f.if_(BlockType::Empty);
    // ascii: i++
    sb.f.local_get(i);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.else_();
    // need = b0>=0xC2&&b0<0xE0 ?1 : b0>=0xE0&&b0<0xF0 ?2 : b0>=0xF0&&b0<0xF5 ?3 : trap
    let need = sb.temp();
    sb.f.local_get(b0);
    sb.f.i64_const(0xc2);
    sb.f.i64_ge_u();
    sb.f.local_get(b0);
    sb.f.i64_const(0xe0);
    sb.f.i64_lt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(1);
    sb.f.else_();
    sb.f.local_get(b0);
    sb.f.i64_const(0xe0);
    sb.f.i64_ge_u();
    sb.f.local_get(b0);
    sb.f.i64_const(0xf0);
    sb.f.i64_lt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(2);
    sb.f.else_();
    sb.f.local_get(b0);
    sb.f.i64_const(0xf0);
    sb.f.i64_ge_u();
    sb.f.local_get(b0);
    sb.f.i64_const(0xf5);
    sb.f.i64_lt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(3);
    sb.f.else_();
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.i64_const(0);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(need);
    // i+need >= len -> trap (need continuation bytes within bounds: i+need < len required)
    sb.f.local_get(i);
    sb.f.local_get(need);
    sb.f.i64_add();
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // check continuation bytes 0x80..0xBF
    let cb = sb.temp();
    for k in 1..=3i64 {
        sb.f.local_get(need);
        sb.f.i64_const(k);
        sb.f.i64_ge_s();
        sb.f.if_(BlockType::Empty);
        sb.f.local_get(o);
        sb.f.i64_const(16);
        sb.f.i64_add();
        sb.f.local_get(i);
        sb.f.i64_add();
        sb.f.i64_const(k);
        sb.f.i64_add();
        sb.f.i32_wrap_i64();
        sb.f.i32_load8_u(memarg(0));
        sb.f.i64_extend_i32_u();
        sb.f.local_set(cb);
        if k == 1 {
            sb.f.local_get(cb);
            sb.f.local_set(b1);
        }
        sb.f.local_get(cb);
        sb.f.i64_const(0x80);
        sb.f.i64_lt_u();
        sb.f.if_(BlockType::Empty);
        sb.trap(E_TYPE);
        sb.f.drop();
        sb.f.end();
        sb.f.local_get(cb);
        sb.f.i64_const(0xc0);
        sb.f.i64_ge_u();
        sb.f.if_(BlockType::Empty);
        sb.trap(E_TYPE);
        sb.f.drop();
        sb.f.end();
        sb.f.end();
    }
    // second byte range checks based on b0:
    // E0: b1>=0xA0 ; ED: b1<=0x9F ; F0: b1>=0x90 ; F4: b1<=0x8F ; also b1<=0xBF for all (continuation upper)
    // E0 && b1<0xA0 trap
    sb.f.local_get(b0);
    sb.f.i64_const(0xe0);
    sb.f.i64_eq();
    sb.f.local_get(b1);
    sb.f.i64_const(0xa0);
    sb.f.i64_lt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // ED && b1>0x9F trap
    sb.f.local_get(b0);
    sb.f.i64_const(0xed);
    sb.f.i64_eq();
    sb.f.local_get(b1);
    sb.f.i64_const(0x9f);
    sb.f.i64_gt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // F0 && b1<0x90 trap
    sb.f.local_get(b0);
    sb.f.i64_const(0xf0);
    sb.f.i64_eq();
    sb.f.local_get(b1);
    sb.f.i64_const(0x90);
    sb.f.i64_lt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    // F4 && b1>0x8F trap
    sb.f.local_get(b0);
    sb.f.i64_const(0xf4);
    sb.f.i64_eq();
    sb.f.local_get(b1);
    sb.f.i64_const(0x8f);
    sb.f.i64_gt_u();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let _ = cp;
    sb.f.local_get(i);
    sb.f.local_get(need);
    sb.f.i64_add();
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(i);
    sb.f.end();
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    // valid: copy to string obj
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_STRING as i64);
    sb.store_local(obj, 8, len);
    sb.mem_copy_at(obj, 16, o, 16, len);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_list_ops(sb: &mut SB) {
    let is_head = emit_id_eq(sb, Builtin::HeadList);
    let _is_tail = emit_id_eq(sb, Builtin::TailList);
    let is_null = emit_id_eq(sb, Builtin::NullList);
    let is_mkcons = emit_id_eq(sb, Builtin::MkCons);
    // mkCons: args 1=item, 2=list
    sb.f.local_get(is_mkcons);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let lo = sb.check_heap(2, HEAP_LIST as i64);
    let ty = sb.load_at(lo, 8);
    let head = sb.load_at(lo, 16);
    let node = sb.alloc_const(16);
    sb.store_local(node, 0, 1);
    sb.store_local(node, 8, head);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_local(obj, 8, ty);
    sb.store_local(obj, 16, node);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // dropList: args 1=n, 2=list (checked by id below via is_* flags all zero and id==DropList)
    let is_drop = emit_id_eq(sb, Builtin::DropList);
    sb.f.local_get(is_drop);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let n = sb.to_i64(1);
    let lo = sb.check_heap(2, HEAP_LIST as i64);
    let ty = sb.load_at(lo, 8);
    let cur = sb.load_at(lo, 16);
    let cnt = sb.temp();
    sb.f.local_get(n);
    sb.f.local_set(cnt);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(cnt);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.local_get(cur);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.i32_or();
    sb.f.br_if(1);
    sb.f.local_get(cur);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(cur);
    sb.f.local_get(cnt);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(cnt);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_local(obj, 8, ty);
    sb.store_local(obj, 16, cur);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // head/tail/null on args[1]
    let lo = sb.check_heap(1, HEAP_LIST as i64);
    let head = sb.load_at(lo, 16);
    sb.f.local_get(is_null);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(head);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.encode_bool_from_i64_cond();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(head);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(is_head);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(head);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.return_();
    sb.f.end();
    // tail
    let ty = sb.load_at(lo, 8);
    let nxt = sb.temp();
    sb.f.local_get(head);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(nxt);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_local(obj, 8, ty);
    sb.store_local(obj, 16, nxt);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_choose_list(sb: &mut SB) {
    // saturated: args 1=list, 2=nil, 3=cons
    let lo = sb.check_heap(1, HEAP_LIST as i64);
    let head = sb.load_at(lo, 16);
    sb.f.local_get(head);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(2);
    sb.f.else_();
    sb.f.local_get(3);
    sb.f.end();
}

fn slow_pair_ops(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_PAIR as i64);
    let is_fst = emit_id_eq(sb, Builtin::FstPair);
    sb.f.local_get(is_fst);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    h_load64(&mut sb.f, o, 8);
    sb.f.else_();
    h_load64(&mut sb.f, o, 16);
    sb.f.end();
}

fn slow_if(sb: &mut SB) {
    sb.f.local_get(1);
    sb.f.i64_const(VAL_TRUE as i64);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(2);
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(1);
    sb.f.i64_const(VAL_FALSE as i64);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(3);
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
}

fn slow_choose_unit(sb: &mut SB) {
    sb.f.local_get(1);
    sb.f.i64_const(VAL_UNIT as i64);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(2);
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.i64_const(VAL_ERR as i64);
}

fn slow_trace(sb: &mut SB) {
    let _o = sb.check_heap(1, HEAP_STRING as i64);
    sb.f.local_get(2);
}

fn sb_list_items(sb: &mut SB, list_local: u32) -> (u32, u32, u32) {
    // returns (elem_ty, count, head) temps; list_local is a Val local
    let lo = sb.check_heap(list_local, HEAP_LIST as i64);
    let ty = sb.load_at(lo, 8);
    let head = sb.load_at(lo, 16);
    let n = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(n);
    let c = sb.temp();
    sb.f.local_get(head);
    sb.f.local_set(c);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(n);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(n);
    sb.f.local_get(c);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(c);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    (ty, n, head)
}

fn slow_data_ctors(sb: &mut SB) {
    let is_iconstr = emit_id_eq(sb, Builtin::ConstrData);
    let is_map = emit_id_eq(sb, Builtin::MapData);
    let is_listd = emit_id_eq(sb, Builtin::ListData);
    let is_idata = emit_id_eq(sb, Builtin::IData);
    let is_bdata = emit_id_eq(sb, Builtin::BData);
    let is_mkpair = emit_id_eq(sb, Builtin::MkPairData);
    let is_mknil = emit_id_eq(sb, Builtin::MkNilData);
    let is_mknilpair = emit_id_eq(sb, Builtin::MkNilPairData);
    // IData: args[1] int val
    sb.f.local_get(is_idata);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_DATA as i64);
    sb.store_const(obj, 8, 3);
    sb.store_local(obj, 16, 1);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // BData: args[1] bs val (check hdr5)
    sb.f.local_get(is_bdata);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let _o = sb.check_heap(1, HEAP_BYTESTRING as i64);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_DATA as i64);
    sb.store_const(obj, 8, 4);
    sb.store_local(obj, 16, 1);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // MkPairData: args 1,2 data vals -> PAIR (hdr2, ty ids Data=5,Data=5)
    sb.f.local_get(is_mkpair);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let _a = sb.check_heap(1, HEAP_DATA as i64);
    let _b = sb.check_heap(2, HEAP_DATA as i64);
    let obj = sb.alloc_const(40);
    sb.store_const(obj, 0, HEAP_PAIR as i64);
    sb.store_local(obj, 8, 1);
    sb.store_local(obj, 16, 2);
    sb.store_const(obj, 24, 5);
    sb.store_const(obj, 32, 5);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // MkNilData / MkNilPairData: args[1] unit -> empty list (ty 5 / pair ty id: use 64 slot? use ty id 10 for Pair(Data,Data) consistent within module builders: ConstBuilder interns Pair(Data,Data) dynamically... mismatch possible vs constants; use 5 for nilData, and for nilPair use fresh id 1000+ : choose 999 constant (self-consistent for lists created here; equality of ty ids between const-built and runtime-built lists could differ in exotic cases — accepted).
    sb.f.local_get(is_mknil);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_const(obj, 8, 5);
    sb.store_const(obj, 16, 0);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(is_mknilpair);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_const(obj, 8, 999);
    sb.store_const(obj, 16, 0);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // ListData: args[1] list of data
    sb.f.local_get(is_listd);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let (_ty, n, head) = sb_list_items(sb, 1);
    let size = sb.temp();
    sb.f.local_get(n);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_DATA as i64);
    sb.store_const(obj, 8, 2);
    sb.store_local(obj, 16, n);
    let c = sb.temp();
    let idx = sb.temp();
    sb.f.local_get(head);
    sb.f.local_set(c);
    sb.f.i64_const(0);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(c);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let v = sb.temp();
    sb.f.local_set(v);
    let _chk = sb.check_heap(v, HEAP_DATA as i64);
    sb.f.local_get(obj);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(v);
    sb.f.i64_store(memarg(3));
    sb.f.local_get(c);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(c);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(idx);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // ConstrData: args 1=tag, 2=list of data
    sb.f.local_get(is_iconstr);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let tag = sb.to_i64(1);
    sb.f.local_get(tag);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_TYPE);
    sb.f.drop();
    sb.f.end();
    let (_ty, n, head) = sb_list_items(sb, 2);
    let size = sb.temp();
    sb.f.local_get(n);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_const(32);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_DATA as i64);
    sb.store_const(obj, 8, 0);
    sb.store_local(obj, 16, tag);
    sb.store_local(obj, 24, n);
    let c = sb.temp();
    let idx = sb.temp();
    sb.f.local_get(head);
    sb.f.local_set(c);
    sb.f.i64_const(0);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(c);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let v = sb.temp();
    sb.f.local_set(v);
    let _chk = sb.check_heap(v, HEAP_DATA as i64);
    sb.f.local_get(obj);
    sb.f.i64_const(32);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(v);
    sb.f.i64_store(memarg(3));
    sb.f.local_get(c);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(c);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(idx);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    // MapData: args[1] list of Pair(Data,Data)
    sb.f.local_get(is_map);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    let (_ty, n, head) = sb_list_items(sb, 1);
    let npairs = n;
    let size = sb.temp();
    sb.f.local_get(npairs);
    sb.f.i64_const(16);
    sb.f.i64_mul();
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_DATA as i64);
    sb.store_const(obj, 8, 1);
    sb.store_local(obj, 16, npairs);
    let c = sb.temp();
    let idx = sb.temp();
    sb.f.local_get(head);
    sb.f.local_set(c);
    sb.f.i64_const(0);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(c);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let pv = sb.temp();
    sb.f.local_set(pv);
    let po = sb.check_heap(pv, HEAP_PAIR as i64);
    let kf = sb.load_at(po, 8);
    let vf = sb.load_at(po, 16);
    let _k = sb.check_heap(kf, HEAP_DATA as i64);
    let _v = sb.check_heap(vf, HEAP_DATA as i64);
    sb.f.local_get(obj);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(16);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(kf);
    sb.f.i64_store(memarg(3));
    sb.f.local_get(obj);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(16);
    sb.f.i64_mul();
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(vf);
    sb.f.i64_store(memarg(3));
    sb.f.local_get(c);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(c);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(idx);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);

}

fn slow_data_unpack(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_DATA as i64);
    let kind = sb.load_at(o, 8);
    let is_uconstr = emit_id_eq(sb, Builtin::UnConstrData);
    let is_umap = emit_id_eq(sb, Builtin::UnMapData);
    let is_ulist = emit_id_eq(sb, Builtin::UnListData);
    let is_uidata = emit_id_eq(sb, Builtin::UnIData);
    let is_ubdata = emit_id_eq(sb, Builtin::UnBData);
    // UnIData: kind must be 3 -> inner at +16
    sb.f.local_get(is_uidata);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(kind);
    sb.f.i64_const(3);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    h_load64(&mut sb.f, o, 16);
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.return_();
    sb.f.end();
    // UnBData: kind 4
    sb.f.local_get(is_ubdata);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(kind);
    sb.f.i64_const(4);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    h_load64(&mut sb.f, o, 16);
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.return_();
    sb.f.end();
    // UnListData: kind 2 -> list of data vals (elem ty 5)
    sb.f.local_get(is_ulist);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(kind);
    sb.f.i64_const(2);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    let n = sb.load_at(o, 16);
    // build cons chain backwards from n-1
    let head = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(head);
    let idx = sb.temp();
    sb.f.local_get(n);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idx);
    sb.f.local_get(o);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let v = sb.temp();
    sb.f.local_set(v);
    let node = sb.alloc_const(16);
    sb.store_local(node, 0, v);
    sb.store_local(node, 8, head);
    sb.f.local_get(node);
    sb.f.local_set(head);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_const(obj, 8, 5);
    sb.store_local(obj, 16, head);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.return_();
    sb.f.end();
    // UnMapData: kind 1 -> list of pairs
    sb.f.local_get(is_umap);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(kind);
    sb.f.i64_const(1);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    let n = sb.load_at(o, 16);
    let head = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(head);
    let idx = sb.temp();
    sb.f.local_get(n);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idx);
    let kf = sb.temp();
    sb.f.local_get(o);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(16);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(kf);
    let vf = sb.temp();
    sb.f.local_get(o);
    sb.f.i64_const(32);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(16);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(vf);
    let pair = sb.alloc_const(40);
    sb.store_const(pair, 0, HEAP_PAIR as i64);
    sb.store_local(pair, 8, kf);
    sb.store_local(pair, 16, vf);
    sb.store_const(pair, 24, 5);
    sb.store_const(pair, 32, 5);
    sb.f.local_get(pair);
    sb.f.i64_const(7);
    sb.f.i64_or();
    let pv = sb.temp();
    sb.f.local_set(pv);
    let node = sb.alloc_const(16);
    sb.store_local(node, 0, pv);
    sb.store_local(node, 8, head);
    sb.f.local_get(node);
    sb.f.local_set(head);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let obj = sb.alloc_const(24);
    sb.store_const(obj, 0, HEAP_LIST as i64);
    sb.store_const(obj, 8, 999);
    sb.store_local(obj, 16, head);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.return_();
    sb.f.end();
    // UnConstrData: kind 0 -> Pair(tagInt, ListData(fields))
    sb.f.local_get(is_uconstr);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(kind);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    let tagv = sb.load_at(o, 16);
    let tag_int = sb.temp();
    sb.f.local_get(tagv);
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.local_set(tag_int);
    let n = sb.load_at(o, 24);
    let head = sb.temp();
    sb.f.i64_const(0);
    sb.f.local_set(head);
    let idx = sb.temp();
    sb.f.local_get(n);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_le_s();
    sb.f.br_if(1);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_sub();
    sb.f.local_set(idx);
    sb.f.local_get(o);
    sb.f.i64_const(32);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let v = sb.temp();
    sb.f.local_set(v);
    let node = sb.alloc_const(16);
    sb.store_local(node, 0, v);
    sb.store_local(node, 8, head);
    sb.f.local_get(node);
    sb.f.local_set(head);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    let list_obj = sb.alloc_const(24);
    sb.store_const(list_obj, 0, HEAP_LIST as i64);
    sb.store_const(list_obj, 8, 5);
    sb.store_local(list_obj, 16, head);
    sb.f.local_get(list_obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    let lv = sb.temp();
    sb.f.local_set(lv);
    let pair = sb.alloc_const(40);
    sb.store_const(pair, 0, HEAP_PAIR as i64);
    sb.store_local(pair, 8, tag_int);
    sb.store_local(pair, 16, lv);
    sb.store_const(pair, 24, 0);
    sb.store_const(pair, 32, 5);
    sb.f.local_get(pair);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);
    sb.f.return_();
    sb.f.end();
    sb.trap(E_TYPE);

}

fn slow_equals_data(sb: &mut SB) {
    let _a = sb.check_heap(1, HEAP_DATA as i64);
    let _b = sb.check_heap(2, HEAP_DATA as i64);
    sb.f.local_get(1);
    sb.f.local_get(2);
    let idx = sb.ctx.data_eq;
    sb.f.call(idx);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.encode_bool_from_i64_cond();
}

fn slow_choose_data(sb: &mut SB) {
    let o = sb.check_heap(1, HEAP_DATA as i64);
    let kind = sb.load_at(o, 8);
    // nested if chain on kind 0..4 -> args 2..6
    sb.f.local_get(kind);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(2);
    sb.f.else_();
    sb.f.local_get(kind);
    sb.f.i64_const(1);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(3);
    sb.f.else_();
    sb.f.local_get(kind);
    sb.f.i64_const(2);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(4);
    sb.f.else_();
    sb.f.local_get(kind);
    sb.f.i64_const(3);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.local_get(5);
    sb.f.else_();
    sb.f.local_get(6);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.end();
}

fn slow_serialise(sb: &mut SB) {
    let _o = sb.check_heap(1, HEAP_DATA as i64);
    // scratch buf 1 MiB
    let buf = sb.alloc_const(1 << 20);
    sb.f.local_get(1);
    sb.f.local_get(buf);
    sb.f.i64_const(0);
    let idx = sb.ctx.ser_data;
    sb.f.call(idx);
    let used = sb.temp();
    sb.f.local_set(used);
    let size = sb.temp();
    sb.f.local_get(used);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, used);
    sb.mem_copy_at(obj, 16, buf, 0, used);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_array_ops(sb: &mut SB) {
    let is_len = emit_id_eq(sb, Builtin::LengthOfArray);
    let is_index = emit_id_eq(sb, Builtin::IndexArray);
    // listToArray: args[1] list
    sb.f.local_get(is_len);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.local_get(is_index);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.i32_and();
    sb.f.if_(BlockType::Empty);
    let (_ty, n, head) = sb_list_items(sb, 1);
    let tyv = _ty;
    let size = sb.temp();
    sb.f.local_get(n);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_ARRAY as i64);
    sb.store_local(obj, 8, tyv);
    sb.store_local(obj, 16, n);
    let c = sb.temp();
    let idx = sb.temp();
    sb.f.local_get(head);
    sb.f.local_set(c);
    sb.f.i64_const(0);
    sb.f.local_set(idx);
    sb.f.block(BlockType::Empty);
    sb.f.loop_(BlockType::Empty);
    sb.f.local_get(c);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.br_if(1);
    sb.f.local_get(c);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let v = sb.temp();
    sb.f.local_set(v);
    sb.f.local_get(obj);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.local_get(v);
    sb.f.i64_store(memarg(3));
    sb.f.local_get(c);
    sb.f.i64_const(8);
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    sb.f.local_set(c);
    sb.f.local_get(idx);
    sb.f.i64_const(1);
    sb.f.i64_add();
    sb.f.local_set(idx);
    sb.f.br(0);
    sb.f.end();
    sb.f.end();
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
    sb.f.return_();
    sb.f.end();
    let o = sb.check_heap(1, HEAP_ARRAY as i64);
    let len = sb.load_at(o, 16);
    sb.f.local_get(is_len);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(len);
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    // indexArray args 1=array 2=idx
    let idx = sb.to_i64(2);
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.local_get(idx);
    sb.f.local_get(len);
    sb.f.i64_ge_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(o);
    sb.f.i64_const(24);
    sb.f.i64_add();
    sb.f.local_get(idx);
    sb.f.i64_const(8);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
}

fn slow_mem_load(sb: &mut SB) {
    let addr = sb.to_i64(1);
    let is_i8 = emit_id_eq(sb, Builtin::MemLoadI8);
    let is_u8 = emit_id_eq(sb, Builtin::MemLoadU8);
    let is_i16 = emit_id_eq(sb, Builtin::MemLoadI16);
    let is_u16 = emit_id_eq(sb, Builtin::MemLoadU16);
    let is_i32 = emit_id_eq(sb, Builtin::MemLoadI32);
    let is_u32 = emit_id_eq(sb, Builtin::MemLoadU32);
    let width = sb.temp();
    sb.f.local_get(is_i8);
    sb.f.local_get(is_u8);
    sb.f.i64_add();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(1);
    sb.f.else_();
    sb.f.local_get(is_i16);
    sb.f.local_get(is_u16);
    sb.f.i64_add();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(2);
    sb.f.else_();
    sb.f.local_get(is_i32);
    sb.f.local_get(is_u32);
    sb.f.i64_add();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(4);
    sb.f.else_();
    sb.f.i64_const(8);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(width);
    let ok = sb.temp();
    sb.f.local_get(addr);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.local_get(addr);
    sb.f.local_get(width);
    sb.f.i64_add();
    sb.f.i64_const(sb.ctx.guest_mem as i64);
    sb.f.i64_le_s();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(ok);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    // dispatch load
    let res = sb.temp();
    for (flag, kind) in [
        (is_i8, 0),
        (is_u8, 1),
        (is_i16, 2),
        (is_u16, 3),
        (is_i32, 4),
        (is_u32, 5),
    ] {
        sb.f.local_get(flag);
        sb.f.i64_const(0);
        sb.f.i64_ne();
        sb.f.if_(BlockType::Empty);
        sb.f.local_get(addr);
        sb.f.i32_wrap_i64();
        match kind {
            0 => {
                sb.f.i32_load8_s(memarg(0));
                sb.f.i64_extend_i32_s();
            }
            1 => {
                sb.f.i32_load8_u(memarg(0));
                sb.f.i64_extend_i32_u();
            }
            2 => {
                sb.f.i32_load16_s(memarg(1));
                sb.f.i64_extend_i32_s();
            }
            3 => {
                sb.f.i32_load16_u(memarg(1));
                sb.f.i64_extend_i32_u();
            }
            4 => {
                sb.f.i32_load(memarg(2));
                sb.f.i64_extend_i32_s();
            }
            _ => {
                sb.f.i32_load(memarg(2));
                sb.f.i64_extend_i32_u();
            }
        }
        sb.f.i64_const(1);
        sb.f.i64_shl();
        sb.f.local_set(res);
        sb.f.local_get(res);
        sb.f.return_();
        sb.f.end();
    }
    // I64
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let idx = sb.ctx.bi_from_i64;
    sb.f.call(idx);
}

fn slow_mem_store(sb: &mut SB) {
    let addr = sb.to_i64(1);
    let val = sb.to_i64(2);
    let is8 = emit_id_eq(sb, Builtin::MemStore8);
    let is16 = emit_id_eq(sb, Builtin::MemStore16);
    let is32 = emit_id_eq(sb, Builtin::MemStore32);
    let width = sb.temp();
    sb.f.local_get(is8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(1);
    sb.f.else_();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(2);
    sb.f.else_();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(4);
    sb.f.else_();
    sb.f.i64_const(8);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(width);
    let ok = sb.temp();
    sb.f.local_get(addr);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.local_get(addr);
    sb.f.local_get(width);
    sb.f.i64_add();
    sb.f.i64_const(sb.ctx.guest_mem as i64);
    sb.f.i64_le_s();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(ok);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(is8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.else_();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store16(memarg(1));
    sb.f.else_();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store(memarg(2));
    sb.f.else_();
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i64_store(memarg(3));
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.i64_const(VAL_UNIT as i64);
}

fn slow_range_ok(sb: &mut SB, base: u32, len: u32) -> u32 {
    let ok = sb.temp();
    sb.f.local_get(base);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.local_get(len);
    sb.f.i64_const(0);
    sb.f.i64_ge_s();
    sb.f.i32_and();
    sb.f.local_get(base);
    sb.f.local_get(len);
    sb.f.i64_add();
    sb.f.i64_const(sb.ctx.guest_mem as i64);
    sb.f.i64_le_s();
    sb.f.i32_and();
    sb.f.i64_extend_i32_u();
    sb.f.local_set(ok);
    ok
}

fn slow_mem_copy(sb: &mut SB) {
    let dst = sb.to_i64(1);
    let src = sb.to_i64(2);
    let len = sb.to_i64(3);
    let ok1 = slow_range_ok(sb, dst, len);
    let ok2 = slow_range_ok(sb, src, len);
    sb.f.local_get(ok1);
    sb.f.local_get(ok2);
    sb.f.i64_and();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.mem_copy(dst, src, len);
    sb.f.i64_const(VAL_UNIT as i64);
}

fn slow_mem_set(sb: &mut SB) {
    let dst = sb.to_i64(1);
    let byte = sb.to_i64(2);
    let len = sb.to_i64(3);
    let ok = slow_range_ok(sb, dst, len);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(dst);
    sb.f.i32_wrap_i64();
    sb.f.local_get(byte);
    sb.f.i32_wrap_i64();
    sb.f.local_get(len);
    sb.f.i32_wrap_i64();
    sb.f.memory_fill(0);
    sb.f.i64_const(VAL_UNIT as i64);
}

fn slow_mem_cmp(sb: &mut SB) {
    let a = sb.to_i64(1);
    let b = sb.to_i64(2);
    let n = sb.to_i64(3);
    let ok1 = slow_range_ok(sb, a, n);
    let ok2 = slow_range_ok(sb, b, n);
    sb.f.local_get(ok1);
    sb.f.local_get(ok2);
    sb.f.i64_and();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(a);
    sb.f.local_get(b);
    sb.f.local_get(n);
    let idx = sb.ctx.mem_cmp;
    sb.f.call(idx);
}

fn slow_mem_init(sb: &mut SB) {
    let dst = sb.to_i64(1);
    let o = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let ok = slow_range_ok(sb, dst, len);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.mem_copy_at(dst, 0, o, 16, len);
    sb.f.i64_const(VAL_UNIT as i64);
}

fn slow_ffi_addr(sb: &mut SB, scale: i64) -> u32 {
    // addr = raw(args1) + scale*raw(args2)
    let ptr = sb.to_i64(1);
    let idx = sb.to_i64(2);
    let addr = sb.temp();
    sb.f.local_get(ptr);
    sb.f.local_get(idx);
    sb.f.i64_const(scale);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.local_set(addr);
    // ptr must be != 0? native ffi would segfault; mirror jit: check ptr==0 trap
    sb.f.local_get(ptr);
    sb.f.i64_const(0);
    sb.f.i64_eq();
    sb.f.local_get(idx);
    sb.f.i64_const(0);
    sb.f.i64_lt_s();
    sb.f.i32_or();
    sb.f.if_(BlockType::Empty);
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    addr
}

fn slow_ffi_load(sb: &mut SB) {
    let is32 = emit_id_eq(sb, Builtin::FfiLoad32);
    let is_i8 = emit_id_eq(sb, Builtin::FfiLoadI8);
    let is_u8 = emit_id_eq(sb, Builtin::FfiLoadU8);
    let is16 = emit_id_eq(sb, Builtin::FfiLoad16);
    let scale = sb.temp();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(4);
    sb.f.else_();
    sb.f.local_get(is_i8);
    sb.f.local_get(is_u8);
    sb.f.i64_add();
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(1);
    sb.f.else_();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(2);
    sb.f.else_();
    sb.f.i64_const(8);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(scale);
    let addr = slow_ffi_addr(sb, 0);
    // recompute with scale: addr currently ptr + 0*idx; fix by adding scale*idx:
    // (slow_ffi_addr was called with scale=0 to allocate; adjust here)
    let idxv = sb.to_i64(2);
    sb.f.local_get(addr);
    sb.f.local_get(idxv);
    sb.f.local_get(scale);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.local_set(addr);
    let widthloc = scale;
    let ok = slow_range_ok(sb, addr, widthloc);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.f.local_get(is_i8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_s(memarg(0));
    sb.f.i64_extend_i32_s();
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(is_u8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i32_load8_u(memarg(0));
    sb.f.i64_extend_i32_u();
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i32_load16_s(memarg(1));
    sb.f.i64_extend_i32_s();
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i32_load(memarg(2));
    sb.f.i64_extend_i32_s();
    sb.f.i64_const(1);
    sb.f.i64_shl();
    sb.f.return_();
    sb.f.end();
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.i64_load(memarg(3));
    let idx = sb.ctx.bi_from_i64;
    sb.f.call(idx);
}

fn slow_ffi_store(sb: &mut SB) {
    let is32 = emit_id_eq(sb, Builtin::FfiStore32);
    let is8 = emit_id_eq(sb, Builtin::FfiStore8);
    let is16 = emit_id_eq(sb, Builtin::FfiStore16);
    let scale = sb.temp();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(4);
    sb.f.else_();
    sb.f.local_get(is8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(1);
    sb.f.else_();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Result(ValType::I64));
    sb.f.i64_const(2);
    sb.f.else_();
    sb.f.i64_const(8);
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.local_set(scale);
    let addr = slow_ffi_addr(sb, 0);
    let idxv = sb.to_i64(2);
    sb.f.local_get(addr);
    sb.f.local_get(idxv);
    sb.f.local_get(scale);
    sb.f.i64_mul();
    sb.f.i64_add();
    sb.f.local_set(addr);
    let ok = slow_range_ok(sb, addr, scale);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    let val = sb.to_i64(3);
    sb.f.local_get(is8);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store8(memarg(0));
    sb.f.else_();
    sb.f.local_get(is16);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store16(memarg(1));
    sb.f.else_();
    sb.f.local_get(is32);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i32_wrap_i64();
    sb.f.i32_store(memarg(2));
    sb.f.else_();
    sb.f.local_get(addr);
    sb.f.i32_wrap_i64();
    sb.f.local_get(val);
    sb.f.i64_store(memarg(3));
    sb.f.end();
    sb.f.end();
    sb.f.end();
    sb.f.i64_const(VAL_UNIT as i64);
}

fn slow_ffi_read(sb: &mut SB) {
    // wasm analog: copy guest bytes [ptr, ptr+len) into a fresh ByteString Val
    let ptr = sb.to_i64(1);
    let len = sb.to_i64(2);
    let ok = slow_range_ok(sb, ptr, len);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    let size = sb.temp();
    sb.f.local_get(len);
    sb.f.i64_const(16);
    sb.f.i64_add();
    sb.f.local_set(size);
    let obj = sb.alloc_dyn(size);
    sb.store_const(obj, 0, HEAP_BYTESTRING as i64);
    sb.store_local(obj, 8, len);
    sb.mem_copy_at(obj, 16, ptr, 0, len);
    sb.f.local_get(obj);
    sb.f.i64_const(7);
    sb.f.i64_or();
}

fn slow_ffi_write(sb: &mut SB) {
    // wasm analog: copy ByteString bytes to guest [ptr, ptr+len)
    let ptr = sb.to_i64(1);
    let o = sb.check_heap(2, HEAP_BYTESTRING as i64);
    let len = sb.load_at(o, 8);
    let ok = slow_range_ok(sb, ptr, len);
    sb.f.local_get(ok);
    sb.f.i64_const(0);
    sb.f.i64_ne();
    sb.f.if_(BlockType::Empty);
    sb.f.else_();
    sb.trap(E_OOB);
    sb.f.drop();
    sb.f.end();
    sb.mem_copy_at(ptr, 0, o, 16, len);
    sb.f.i64_const(VAL_UNIT as i64);
}

// ---------------------------------------------------------------------
// Module assembly.
// ---------------------------------------------------------------------

fn count_inline_locals(
    e: &IrExpr,
    ir: &IrModule,
    plan: &Plan,
    depth: usize,
) -> usize {
    if depth == 0 {
        return 0;
    }
    fn mx(parts: impl Iterator<Item = usize>) -> usize {
        parts.max().unwrap_or(0)
    }
    match e {
        IrExpr::Let { rhs, body, .. } => mx([
            count_inline_locals(rhs, ir, plan, depth),
            count_inline_locals(body, ir, plan, depth),
        ].into_iter()),
        IrExpr::AddSteps { inner, .. } => count_inline_locals(inner, ir, plan, depth),
        IrExpr::Apply { func, arg } => mx([
            count_inline_locals(func, ir, plan, depth),
            count_inline_locals(arg, ir, plan, depth),
        ].into_iter()),
        IrExpr::Force { expr } => count_inline_locals(expr, ir, plan, depth),
        IrExpr::SaturatedBuiltin { args, .. } => {
            mx(args.iter().map(|a| count_inline_locals(a, ir, plan, depth)))
        }
        IrExpr::IfThenElse { cond, then_branch, else_branch, .. } => mx([
            count_inline_locals(cond, ir, plan, depth),
            count_inline_locals(then_branch, ir, plan, depth),
            count_inline_locals(else_branch, ir, plan, depth),
        ].into_iter()),
        IrExpr::ChooseList { list, nil_branch, cons_branch, .. } => mx([
            count_inline_locals(list, ir, plan, depth),
            count_inline_locals(nil_branch, ir, plan, depth),
            count_inline_locals(cons_branch, ir, plan, depth),
        ].into_iter()),
        IrExpr::Constr { fields, .. } => {
            mx(fields.iter().map(|f| count_inline_locals(f, ir, plan, depth)))
        }
        IrExpr::Case { scrutinee, branches } => {
            let mut best = count_inline_locals(scrutinee, ir, plan, depth);
            for b in branches {
                best = best.max(count_inline_locals(&b.fallback, ir, plan, depth));
                if let Some(d) = &b.direct {
                    let canon = plan.alias[d.func_id as usize];
                    if plan.inline_case.contains(&canon) {
                        let tf = &ir.functions[canon as usize];
                        let need = tf.env_len as usize
                            + tf.num_locals as usize
                            + count_inline_locals(&tf.body, ir, plan, depth - 1);
                        best = best.max(need);
                    }
                }
            }
            best
        }
        IrExpr::InlineCase { scrutinee, branches } => {
            let mut best = count_inline_locals(scrutinee, ir, plan, depth);
            for b in branches {
                best = best.max(count_inline_locals(&b.body, ir, plan, depth));
                if let Some(f) = &b.fallback {
                    best = best.max(count_inline_locals(f, ir, plan, depth));
                }
            }
            best
        }
        IrExpr::LoopContinue { args, .. } | IrExpr::CallLoop { args, .. } => {
            mx(args.iter().map(|a| count_inline_locals(a, ir, plan, depth)))
        }
        IrExpr::CallCaseTarget { func_id, .. } => {
            let canon = plan.alias[*func_id as usize];
            if plan.inline_case.contains(&canon) {
                let tf = &ir.functions[canon as usize];
                tf.env_len as usize
                    + tf.num_locals as usize
                    + count_inline_locals(&tf.body, ir, plan, depth - 1)
            } else {
                0
            }
        }
        _ => 0,
    }
}
const FC_TEMPS: usize = 48;

fn emit_user_func(
    ir: &IrModule,
    plan: &Plan,
    helpers: Helpers,
    const_vals: &[i64],
    canon_id: u32,
    guest_mem: u64,
) -> EResult<FB> {
    let func = &ir.functions[canon_id as usize];
    let (nparams, arity): (u32, usize) = match func.kind {
        FuncKind::Closure => (2, 0),
        FuncKind::Delay => (1, 0),
        FuncKind::CaseTarget(a) => (2, a),
        FuncKind::Loop(a) => (1 + a as u32, a),
        FuncKind::Entry => (1, 0),
    };
    let inline_pool = count_inline_locals(&func.body, ir, plan, 12) as u32;
    let env_len = func.env_len;
    let declared: u32 = env_len + func.num_locals + FC_TEMPS as u32 + 2 + inline_pool;
    let mut f = FB::new(vec![(declared, ValType::I64)]);
    // locals mapping
    let mut next: u32 = nparams;
    let mut env_locals: Vec<u32> = Vec::with_capacity(env_len as usize);
    for _ in 0..env_len {
        env_locals.push(next);
        next += 1;
    }
    let mut locals: Vec<u32> = Vec::with_capacity(func.num_locals as usize);
    match func.kind {
        FuncKind::Closure => {
            for id in 0..func.num_locals {
                if Some(id) == func.param {
                    locals.push(1);
                } else {
                    locals.push(next);
                    next += 1;
                }
            }
        }
        FuncKind::Loop(_) => {
            for id in 0..func.num_locals {
                if (id as usize) < arity {
                    locals.push(1 + id);
                } else {
                    locals.push(next);
                    next += 1;
                }
            }
        }
        _ => {
            for _ in 0..func.num_locals {
                locals.push(next);
                next += 1;
            }
        }
    }
    // CaseTarget: load fields ptr (local 1) into locals 0..arity
    if let FuncKind::CaseTarget(a) = func.kind {
        for j in 0..a {
            let l = locals[j];
            f.local_get(1);
            f.i64_const(j as i64 * 8);
            f.i64_add();
            f.i32_wrap_i64();
            f.i64_load(memarg(3));
            f.local_set(l);
        }
    }
    let temps_start = next;
    let temps: Vec<u32> = (0..FC_TEMPS as u32).map(|k| temps_start + k).collect();
    next += FC_TEMPS as u32;
    let alloc_t0 = next;
    next += 2;
    let loop_params: Vec<u32> = match func.kind {
        FuncKind::Loop(a) => (0..a).map(|j| locals[j]).collect(),
        _ => Vec::new(),
    };
    let mut fc = FC {
        f,
        ir,
        plan,
        alias: &plan.alias,
        helpers,
        const_vals,
        locals,
        env_locals,
        env_ptr_local: 0,
        next_local: next,
        temps,
        temp_sp: 0,
        alloc_t0,
        open: 0,
        loop_open: None,
        loop_params,
        cur_func: canon_id,
        guest_mem,
    };
    match func.kind {
        FuncKind::Loop(_) => {
            fc.f.block(BlockType::Result(ValType::I64));
            fc.open += 1;
            fc.f.loop_(BlockType::Empty);
            fc.open += 1;
            fc.loop_open = Some(fc.open);
            fc.emit_expr(&func.body, false)?;
            fc.f.br(1);
            fc.f.end();
            fc.f.i64_const(0);
            fc.f.end();
        }
        _ => {
            fc.emit_expr(&func.body, true)?;
        }
    }
    Ok(fc.f)
}

pub fn compile_program_to_wasm(p: &Program) -> Result<Vec<u8>, WasmBackendError> {
    let ir = crate::ir::lower_program(p).map_err(|e| WasmBackendError(e.to_string()))?;
    compile_ir_to_wasm(&ir)
}

pub fn compile_ir_to_wasm(ir: &IrModule) -> Result<Vec<u8>, WasmBackendError> {
    let plan = plan(ir);
    let const_base = GUEST_MEM_SIZE;
    let mut cb = ConstBuilder::new(const_base);
    let const_vals: Vec<i64> = ir.constants.iter().map(|c| cb.constant(c)).collect();
    let const_img = std::mem::take(&mut cb.img);
    let arena_base = (const_base + const_img.len() as u64 + PAGE - 1) / PAGE * PAGE;
    let arena_end = arena_base + ARENA_SIZE;
    let total_pages = arena_end / PAGE;

    let n_user = plan.func_of_wasm.len() as u32;
    // helper indices in emission order
    let hnames = [
        "alloc", "trap", "apply_slow", "force_slow", "builtin_slow", "case_coerce",
        "make_builtin", "bi_from_i64", "cmp_int", "bs_cmp", "mem_cmp", "to_mag",
        "from_mag", "mag_cmp", "mag_add", "mag_sub", "mag_mul", "mag_divmod",
        "arity_of", "int_to_i64", "data_eq", "cbor_head", "ser_data",
        "add_int", "sub_int", "mul_int", "div_int", "mod_int", "quot_int",
        "rem_int", "eq_int", "lt_int", "le_int", "case_fallback", "case_curry",
    ];
    let hidx = |name: &str| -> u32 {
        n_user + hnames.iter().position(|n| *n == name).unwrap() as u32
    };
    let helpers = Helpers {
        alloc: hidx("alloc"),
        trap: hidx("trap"),
        apply_slow: hidx("apply_slow"),
        force_slow: hidx("force_slow"),
        builtin_slow: hidx("builtin_slow"),
        case_coerce: hidx("case_coerce"),
        make_builtin: hidx("make_builtin"),
        bi_from_i64: hidx("bi_from_i64"),
        cmp_int: hidx("cmp_int"),
        bs_cmp: hidx("bs_cmp"),
        mem_cmp: hidx("mem_cmp"),
        to_mag: hidx("to_mag"),
        from_mag: hidx("from_mag"),
        mag_cmp: hidx("mag_cmp"),
        mag_add: hidx("mag_add"),
        mag_sub: hidx("mag_sub"),
        mag_mul: hidx("mag_mul"),
        mag_divmod: hidx("mag_divmod"),
        arity_of: hidx("arity_of"),
        int_to_i64: hidx("int_to_i64"),
        data_eq: hidx("data_eq"),
        cbor_head: hidx("cbor_head"),
        ser_data: hidx("ser_data"),
        add_int: hidx("add_int"),
        sub_int: hidx("sub_int"),
        mul_int: hidx("mul_int"),
        div_int: hidx("div_int"),
        mod_int: hidx("mod_int"),
        quot_int: hidx("quot_int"),
        rem_int: hidx("rem_int"),
        eq_int: hidx("eq_int"),
        lt_int: hidx("lt_int"),
        le_int: hidx("le_int"),
        case_fallback: hidx("case_fallback"),
        case_curry: hidx("case_curry"),
    };
    let n_helpers = hnames.len() as u32;
    let n_table = n_user + n_helpers;
    let export_base = n_table;
    let exp_idx = |k: u32| export_base + k;

    // ---- types ----
    // loop types in plan-assigned index order (2..)
    let mut loop_types: Vec<(usize, u32)> = plan
        .loop_ty
        .iter()
        .map(|(a, i)| (*a, *i))
        .collect();
    loop_types.sort_by_key(|(_, i)| *i);
    let next_ty_after_loops = 2 + loop_types.len() as u32;
    let tys = TyIdx {
        trap: next_ty_after_loops,
        builtin_slow: next_ty_after_loops + 1,
        mem_cmp: next_ty_after_loops + 2,
        to_mag: next_ty_after_loops + 3,
        from_mag: next_ty_after_loops + 4,
        mag_cmp: next_ty_after_loops + 5,
        mag_arith: next_ty_after_loops + 6,
        mag_divmod: next_ty_after_loops + 7,
        fb_info: next_ty_after_loops + 8,
        i32_ret: next_ty_after_loops + 9,
        init_ty: next_ty_after_loops + 10,
        unit_i64: next_ty_after_loops + 11,
    };
    let ty_void = next_ty_after_loops + 12;
    let ty_i32_unit = next_ty_after_loops + 13;
    let ty_cbor = next_ty_after_loops + 14;

    let mut type_sec = TypeSection::new();
    type_sec.ty().function(
        vec![ValType::I64, ValType::I64],
        vec![ValType::I64],
    ); // 0 closure
    type_sec.ty().function(vec![ValType::I64], vec![ValType::I64]); // 1 delay
    for (arity, _) in &loop_types {
        let mut params = vec![ValType::I64];
        params.extend(std::iter::repeat(ValType::I64).take(*arity));
        type_sec.ty().function(params, vec![ValType::I64]);
    }
    type_sec.ty().function(vec![ValType::I32], vec![ValType::I64]); // trap
    type_sec.ty().function(vec![ValType::I64; 7], vec![ValType::I64]); // builtin_slow
    type_sec.ty().function(vec![ValType::I64; 3], vec![ValType::I64]); // mem_cmp / ser_data
    type_sec
        .ty()
        .function(vec![ValType::I64, ValType::I64], vec![ValType::I64, ValType::I64]); // to_mag
    type_sec.ty().function(vec![ValType::I64; 3], vec![ValType::I64]); // from_mag
    type_sec.ty().function(vec![ValType::I64; 4], vec![ValType::I64]); // mag_cmp
    type_sec.ty().function(vec![ValType::I64; 5], vec![ValType::I64]); // mag_arith
    type_sec
        .ty()
        .function(vec![ValType::I64; 6], vec![ValType::I64, ValType::I64]); // mag_divmod
    type_sec.ty().function(vec![], vec![ValType::I32, ValType::I32]); // fb_info
    type_sec.ty().function(vec![ValType::I32], vec![ValType::I32]); // i32_ret
    type_sec
        .ty()
        .function(vec![ValType::I32, ValType::I32], vec![ValType::I32]); // init
    type_sec.ty().function(vec![], vec![ValType::I64]); // unit_i64
    type_sec.ty().function(vec![], vec![]); // void
    type_sec.ty().function(vec![], vec![ValType::I32]); // i32_unit
    type_sec.ty().function(vec![ValType::I64; 4], vec![ValType::I64]); // cbor_head

    // ---- function section ----
    let mut func_sec = FunctionSection::new();
    let mut user_tys: Vec<u32> = Vec::with_capacity(plan.func_of_wasm.len());
    for &cid in &plan.func_of_wasm {
        let ty = match ir.functions[cid as usize].kind {
            FuncKind::Closure | FuncKind::CaseTarget(_) => TY_CLOSURE,
            FuncKind::Delay | FuncKind::Entry => TY_DELAY,
            FuncKind::Loop(a) => plan.loop_ty[&a],
        };
        user_tys.push(ty);
        func_sec.function(ty);
    }
    let helper_tys: Vec<u32> = vec![
        TY_DELAY,          // alloc
        tys.trap,          // trap
        TY_CLOSURE,        // apply_slow
        TY_DELAY,          // force_slow
        tys.builtin_slow,  // builtin_slow
        TY_CLOSURE,        // case_coerce
        TY_DELAY,          // make_builtin
        TY_DELAY,          // bi_from_i64
        TY_CLOSURE,        // cmp_int
        TY_CLOSURE,        // bs_cmp
        tys.mem_cmp,       // mem_cmp
        tys.to_mag,        // to_mag
        tys.from_mag,      // from_mag
        tys.mag_cmp,       // mag_cmp
        tys.mag_arith,     // mag_add
        tys.mag_arith,     // mag_sub
        tys.mag_arith,     // mag_mul
        tys.mag_divmod,    // mag_divmod
        TY_DELAY,          // arity_of
        TY_DELAY,          // int_to_i64
        TY_CLOSURE,        // data_eq
        ty_cbor,           // cbor_head
        tys.mem_cmp,       // ser_data (same shape)
        TY_CLOSURE,        // add_int
        TY_CLOSURE,        // sub_int
        TY_CLOSURE,        // mul_int
        TY_CLOSURE,        // div_int
        TY_CLOSURE,        // mod_int
        TY_CLOSURE,        // quot_int
        TY_CLOSURE,        // rem_int
        TY_CLOSURE,        // eq_int
        TY_CLOSURE,        // lt_int
        TY_CLOSURE,        // le_int
        tys.mem_cmp,       // case_fallback (i64,i64,i64)->i64 shape
        TY_CLOSURE,        // case_curry
    ];
    for t in &helper_tys {
        func_sec.function(*t);
    }
    // exports: run_entry, init, tick, fb_info, arena_reset, arena_watermark,
    // key_down, key_up, key_mask, last_error
    let export_tys: Vec<u32> = vec![
        tys.unit_i64,
        tys.init_ty,
        tys.i32_ret,
        tys.fb_info,
        ty_void,
        ty_i32_unit,
        tys.i32_ret,
        tys.i32_ret,
        ty_i32_unit,
        ty_i32_unit,
    ];
    for t in &export_tys {
        func_sec.function(*t);
    }

    // ---- table + memory + globals ----
    let mut table_sec = TableSection::new();
    table_sec.table(TableType {
        element_type: RefType::FUNCREF,
        table64: false,
        minimum: n_table as u64,
        maximum: None,
        shared: false,
    });
    let mut mem_sec = MemorySection::new();
    mem_sec.memory(MemoryType {
        minimum: total_pages,
        // Growable arena: helper_alloc grows linear memory on demand
        // (the guest re-evaluates its pack builder on every
        // cross-function call during init, allocating far more than
        // any fixed arena we could reasonably pre-commit).
        maximum: Some(MAX_MEMORY_PAGES),
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut glob_sec = GlobalSection::new();
    let gvals: Vec<i64> = vec![
        arena_base as i64, // BUMP_G
        arena_end as i64,  // BUMP_END_G
        arena_base as i64, // WATERMARK_G
        0,                 // ERR_G
        0,                 // ROOT_G
        0,                 // INIT_G
        0,                 // TICK_G
        0,                 // FB_G
        0,                 // KEYDOWN_G
        0,                 // KEYUP_G
        0,                 // KEYMASK_G
    ];
    for v in &gvals {
        glob_sec.global(
            GlobalType {
                val_type: ValType::I64,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i64_const(*v),
        );
    }

    // ---- exports ----
    let mut exp_sec = wasm_encoder::ExportSection::new();
    exp_sec.export("memory", ExportKind::Memory, 0);
    let exp_names = [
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
    ];
    for (i, n) in exp_names.iter().enumerate() {
        exp_sec.export(n, ExportKind::Func, exp_idx(i as u32));
    }

    // ---- elements ----
    let mut elem_sec2 = wasm_encoder::ElementSection::new();
    elem_sec2.active(
        Some(0),
        &ConstExpr::i32_const(0),
        Elements::Functions((0..n_table).collect::<Vec<u32>>().into()),
    );

    // ---- code ----
    let mut code_sec = wasm_encoder::CodeSection::new();
    for &cid in &plan.func_of_wasm {
        let fun = emit_user_func(ir, &plan, helpers, &const_vals, cid, GUEST_MEM_SIZE)?;
        code_sec.function(&fun.finish());
    }
    // helpers in order
    code_sec.function(&helper_alloc(helpers.trap).finish());
    code_sec.function(&helper_trap().finish());
    code_sec.function(&helper_apply_slow(helpers.trap, helpers.arity_of, helpers.builtin_slow, helpers.alloc).finish());
    code_sec.function(&helper_force_slow(helpers.trap, helpers.alloc).finish());
    code_sec.function(&builtin_slow_fn(SlowCtx {
        trap: helpers.trap,
        alloc: helpers.alloc,
        to_mag: helpers.to_mag,
        from_mag: helpers.from_mag,
        mag_cmp: helpers.mag_cmp,
        mag_add: helpers.mag_add,
        mag_sub: helpers.mag_sub,
        mag_mul: helpers.mag_mul,
        mag_divmod: helpers.mag_divmod,
        cmp_int: helpers.cmp_int,
        bs_cmp: helpers.bs_cmp,
        mem_cmp: helpers.mem_cmp,
        int_to_i64: helpers.int_to_i64,
        bi_from_i64: helpers.bi_from_i64,
        data_eq: helpers.data_eq,
        ser_data: helpers.ser_data,
        guest_mem: GUEST_MEM_SIZE,
    }).finish());
    code_sec.function(&helper_case_coerce(helpers.alloc, helpers.trap).finish());
    code_sec.function(&helper_make_builtin(helpers.alloc).finish());
    code_sec.function(&helper_bi_from_i64(helpers.alloc).finish());
    code_sec.function(&helper_cmp_int(helpers.to_mag, helpers.mag_cmp, helpers.alloc).finish());
    code_sec.function(&helper_bs_cmp(helpers.trap).finish());
    code_sec.function(&helper_mem_cmp().finish());
    code_sec.function(&helper_to_mag(helpers.trap).finish());
    code_sec.function(&helper_from_mag(helpers.alloc, helpers.trap).finish());
    code_sec.function(&helper_mag_cmp().finish());
    code_sec.function(&helper_mag_add().finish());
    code_sec.function(&helper_mag_sub().finish());
    code_sec.function(&helper_mag_mul().finish());
    code_sec.function(&helper_mag_divmod(helpers.mag_cmp, helpers.mag_sub, helpers.trap).finish());
    code_sec.function(&helper_arity_of().finish());
    code_sec.function(&helper_int_to_i64(helpers.trap).finish());
    code_sec.function(&helper_data_eq(
        helpers.trap,
        helpers.cmp_int,
        helpers.bs_cmp,
        helpers.alloc,
        helpers.data_eq,
    ).finish());
    code_sec.function(&helper_cbor_head().finish());
    code_sec.function(&helper_ser_data(
        helpers.trap,
        helpers.alloc,
        helpers.to_mag,
        helpers.cbor_head,
        helpers.ser_data,
    ).finish());
    code_sec.function(&helper_add_sub_mul(0, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_mul).finish());
    code_sec.function(&helper_add_sub_mul(1, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_mul).finish());
    code_sec.function(&helper_add_sub_mul(2, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_mul).finish());
    code_sec.function(&helper_divmod_kind(0, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_divmod).finish());
    code_sec.function(&helper_divmod_kind(1, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_divmod).finish());
    code_sec.function(&helper_divmod_kind(2, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_divmod).finish());
    code_sec.function(&helper_divmod_kind(3, helpers.alloc, helpers.trap, helpers.to_mag, helpers.from_mag, helpers.mag_cmp, helpers.mag_add, helpers.mag_sub, helpers.mag_divmod).finish());
    code_sec.function(&helper_int_cmp_wrap(0, helpers.cmp_int).finish());
    code_sec.function(&helper_int_cmp_wrap(1, helpers.cmp_int).finish());
    code_sec.function(&helper_int_cmp_wrap(2, helpers.cmp_int).finish());
    code_sec.function(&helper_case_fallback(helpers.apply_slow).finish());
    code_sec.function(&helper_case_curry(helpers.case_curry, helpers.alloc).finish());
    // exports
    let entry_wasm = plan.wasm_of[&plan.alias[ir.entry as usize]];
    code_sec.function(&export_run_entry(entry_wasm).finish());
    code_sec.function(&export_init(
        entry_wasm,
        helpers.trap,
        helpers.apply_slow,
        helpers.alloc,
    ).finish());
    code_sec.function(&export_tick(helpers.trap, helpers.apply_slow).finish());
    code_sec.function(&export_fb_info(helpers.trap, helpers.apply_slow).finish());
    code_sec.function(&export_arena_reset().finish());
    code_sec.function(&export_arena_watermark().finish());
    code_sec.function(&export_key(helpers.apply_slow, true).finish());
    code_sec.function(&export_key(helpers.apply_slow, false).finish());
    code_sec.function(&export_key_mask().finish());
    code_sec.function(&export_last_error().finish());

    // ---- data ----
    let mut data_sec = wasm_encoder::DataSection::new();
    if !const_img.is_empty() {
        data_sec.active(0, &ConstExpr::i32_const(const_base as i32), const_img);
    }

    let mut module = Module::new();
    module.section(&type_sec);
    module.section(&func_sec);
    module.section(&table_sec);
    module.section(&mem_sec);
    module.section(&glob_sec);
    module.section(&exp_sec);
    module.section(&elem_sec2);
    module.section(&code_sec);
    module.section(&data_sec);
    Ok(module.finish())
}


// ---------------------------------------------------------------------
// Exported host entrypoints (generated WASM functions).
// ---------------------------------------------------------------------

fn exp_trap_call(f: &mut FB, trap_idx: u32, code: i32) {
    f.i32_const(code);
    f.call(trap_idx);
    f.drop();
}

/// Generic apply used by exports: f in local `fl`, a in local `al`.
fn exp_apply(f: &mut FB, fl: u32, al: u32, apply_slow_idx: u32) {
    f.block(BlockType::Result(ValType::I64));
    f.local_get(fl);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(3);
    f.i64_eq();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(fl);
    f.i64_const(13);
    f.i64_add();
    f.local_get(al);
    f.local_get(fl);
    f.i64_const(-3);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.i32_wrap_i64();
    f.call_indirect(TY_CLOSURE, 0);
    f.else_();
    f.local_get(fl);
    f.local_get(al);
    f.call(apply_slow_idx);
    f.end();
    f.end();
}

fn export_run_entry(entry_wasm: u32) -> FB {
    let mut f = FB::new([]);
    f.i64_const(0);
    f.call(entry_wasm);
    f.global_set(ROOT_G);
    f.global_get(ROOT_G);
    f
}

fn export_init(
    entry_wasm: u32,
    trap_idx: u32,
    apply_slow_idx: u32,
    alloc_idx: u32,
) -> FB {
    // (wad_ptr i32, wad_len i32) -> i32
    // locals 0,1 params(i32); i64 temps 2..10
    let mut f = FB::new(vec![(9, ValType::I64)]);
    let root = 2u32;
    let obj = 3u32;
    let flen = 4u32;
    let args_obj = 5u32;
    let args_val = 6u32;
    let fv = 7u32;
    let tmp = 8u32;
    f.i64_const(0);
    f.call(entry_wasm);
    f.local_set(root);
    f.local_get(root);
    f.global_set(ROOT_G);
    // heap constr check
    f.local_get(root);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(7);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.local_get(root);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(obj);
    h_load64(&mut f, obj, 0);
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.else_();
    exp_trap_call(&mut f, trap_idx, E_TYPE);
    f.end();
    f.else_();
    exp_trap_call(&mut f, trap_idx, E_TYPE);
    f.end();
    h_load64(&mut f, obj, 16);
    f.local_set(flen);
    f.local_get(flen);
    f.i64_const(3);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    exp_trap_call(&mut f, trap_idx, E_TYPE);
    f.end();
    h_load64(&mut f, obj, 24);
    f.global_set(INIT_G);
    h_load64(&mut f, obj, 32);
    f.global_set(TICK_G);
    h_load64(&mut f, obj, 40);
    f.global_set(FB_G);
    f.local_get(flen);
    f.i64_const(3);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_load64(&mut f, obj, 48);
    f.global_set(KEYDOWN_G);
    f.end();
    f.local_get(flen);
    f.i64_const(4);
    f.i64_gt_s();
    f.if_(BlockType::Empty);
    h_load64(&mut f, obj, 56);
    f.global_set(KEYUP_G);
    f.end();
    // args = Constr 0 [fix(wad_ptr), fix(wad_len)]
    f.i64_const(40);
    f.call(alloc_idx);
    f.local_set(args_obj);
    f.local_get(args_obj);
    f.i32_wrap_i64();
    f.i64_const(HEAP_CONSTR as i64);
    f.i64_store(memarg(3));
    f.local_get(args_obj);
    f.i64_const(8);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(0);
    f.i64_store(memarg(3));
    f.local_get(args_obj);
    f.i64_const(16);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_const(2);
    f.i64_store(memarg(3));
    f.local_get(0);
    f.i64_extend_i32_s();
    f.i64_const(1);
    f.i64_shl();
    f.local_set(tmp);
    h_store64(&mut f, args_obj, 24, tmp);
    f.local_get(1);
    f.i64_extend_i32_s();
    f.i64_const(1);
    f.i64_shl();
    f.local_set(tmp);
    h_store64(&mut f, args_obj, 32, tmp);
    f.local_get(args_obj);
    f.i64_const(7);
    f.i64_or();
    f.local_set(args_val);
    f.global_get(INIT_G);
    f.local_set(fv);
    exp_apply(&mut f, fv, args_val, apply_slow_idx);
    f.drop();
    f.global_get(BUMP_G);
    f.global_set(WATERMARK_G);
    f.i32_const(0);
    f
}

fn export_tick(trap_idx: u32, apply_slow_idx: u32) -> FB {
    // (tic i32) -> i32 ; i64 temps 1..4 (param 0 is tic)
    let mut f = FB::new(vec![(4, ValType::I64)]);
    let fv = 1u32;
    let arg = 2u32;
    f.global_get(TICK_G);
    f.local_set(fv);
    f.local_get(fv);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    exp_trap_call(&mut f, trap_idx, E_TYPE);
    f.end();
    f.local_get(0);
    f.i64_extend_i32_s();
    f.i64_const(1);
    f.i64_shl();
    f.local_set(arg);
    exp_apply(&mut f, fv, arg, apply_slow_idx);
    f.drop();
    f.global_get(WATERMARK_G);
    f.global_set(BUMP_G);
    f.i32_const(0);
    f
}

fn export_fb_info(trap_idx: u32, apply_slow_idx: u32) -> FB {
    // () -> (i32, i32); locals 0,1 = i32 results; i64 temps 2..
    let mut f = FB::new(vec![(2, ValType::I32), (8, ValType::I64)]);
    let fv = 2u32;
    let res = 3u32;
    let obj = 4u32;
    let f0 = 5u32;
    let f1 = 6u32;
    f.global_get(FB_G);
    f.local_set(fv);
    f.local_get(fv);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    exp_trap_call(&mut f, trap_idx, E_TYPE);
    f.end();
    f.i64_const(VAL_UNIT as i64);
    let arg = 7u32;
    f.local_set(arg);
    exp_apply(&mut f, fv, arg, apply_slow_idx);
    f.local_set(res);
    f.local_get(res);
    f.i64_const(-7);
    f.i64_add();
    f.local_set(obj);
    h_load64(&mut f, obj, 24);
    f.local_set(f0);
    h_load64(&mut f, obj, 32);
    f.local_set(f1);
    f.local_get(f0);
    f.i64_const(1);
    f.i64_shr_s();
    f.i32_wrap_i64();
    f.local_set(0);
    f.local_get(f1);
    f.i64_const(1);
    f.i64_shr_s();
    f.i32_wrap_i64();
    f.local_set(1);
    f.global_get(WATERMARK_G);
    f.global_set(BUMP_G);
    f.local_get(0);
    f.local_get(1);
    f
}

fn export_arena_reset() -> FB {
    let mut f = FB::new([]);
    f.global_get(WATERMARK_G);
    f.global_set(BUMP_G);
    f
}

fn export_arena_watermark() -> FB {
    let mut f = FB::new([]);
    f.global_get(WATERMARK_G);
    f.i32_wrap_i64();
    f
}

fn export_key(apply_slow_idx: u32, is_down: bool) -> FB {
    // (code i32) -> i32 ; i64 temps 1..
    let mut f = FB::new(vec![(5, ValType::I64)]);
    let bit = 1u32;
    let fv = 2u32;
    let arg = 3u32;
    f.i32_const(1);
    f.local_get(0);
    f.i32_const(63);
    f.i32_and();
    f.i32_shl();
    f.i64_extend_i32_u();
    f.local_set(bit);
    if is_down {
        f.global_get(KEYMASK_G);
        f.local_get(bit);
        f.i64_or();
        f.global_set(KEYMASK_G);
        f.global_get(KEYDOWN_G);
    } else {
        f.global_get(KEYMASK_G);
        f.local_get(bit);
        f.i64_const(-1);
        f.i64_xor();
        f.i64_and();
        f.global_set(KEYMASK_G);
        f.global_get(KEYUP_G);
    }
    f.local_set(fv);
    f.local_get(fv);
    f.i64_const(0);
    f.i64_ne();
    f.if_(BlockType::Empty);
    f.local_get(0);
    f.i64_extend_i32_s();
    f.i64_const(1);
    f.i64_shl();
    f.local_set(arg);
    exp_apply(&mut f, fv, arg, apply_slow_idx);
    f.drop();
    f.global_get(WATERMARK_G);
    f.global_set(BUMP_G);
    f.end();
    f.i32_const(0);
    f
}

fn export_key_mask() -> FB {
    let mut f = FB::new([]);
    f.global_get(KEYMASK_G);
    f.i32_wrap_i64();
    f
}

fn export_last_error() -> FB {
    let mut f = FB::new([]);
    f.global_get(ERR_G);
    f.i32_wrap_i64();
    f
}

// ---------------------------------------------------------------------
// Standalone integer helpers (called from emit_saturated sites).
// kind: 0=add, 1=sub, 2=mul ; divmod kind: 0=div(floor),1=mod,2=quot,3=rem
// ---------------------------------------------------------------------

struct IB {
    f: FB,
    next: u32,
    trap: u32,
    alloc: u32,
    to_mag: u32,
    from_mag: u32,
}
impl IB {
    fn temp(&mut self) -> u32 {
        let t = self.next;
        self.next += 1;
        t
    }
    fn alloc_buf(&mut self, bytes: i64) -> u32 {
        let d = self.temp();
        self.f.i64_const(bytes);
        let a = self.alloc;
        self.f.call(a);
        self.f.local_set(d);
        d
    }
    fn to_mag(&mut self, v: u32, buf: u32) -> (u32, u32) {
        let sign = self.temp();
        let n = self.temp();
        self.f.local_get(v);
        self.f.local_get(buf);
        let idx = self.to_mag;
        self.f.call(idx);
        self.f.local_set(n);
        self.f.local_set(sign);
        (sign, n)
    }
    fn from_mag(&mut self, sign: u32, buf: u32, n: u32) -> u32 {
        let d = self.temp();
        self.f.local_get(sign);
        self.f.local_get(buf);
        self.f.local_get(n);
        let idx = self.from_mag;
        self.f.call(idx);
        self.f.local_set(d);
        d
    }
    fn trap(&mut self, code: i32) {
        self.f.i32_const(code);
        let t = self.trap;
        self.f.call(t);
    }
}

fn helper_add_sub_mul(
    kind: u32,
    alloc_idx: u32,
    trap_idx: u32,
    to_mag_idx: u32,
    from_mag_idx: u32,
    mag_cmp_idx: u32,
    mag_add_idx: u32,
    mag_sub_idx: u32,
    mag_mul_idx: u32,
) -> FB {
    let mut ib = IB {
        f: FB::new(vec![(40, ValType::I64)]),
        next: 2,
        trap: trap_idx,
        alloc: alloc_idx,
        to_mag: to_mag_idx,
        from_mag: from_mag_idx,
    };
    // fixnum fast path
    ib.f.local_get(0);
    ib.f.local_get(1);
    ib.f.i64_or();
    ib.f.i64_const(1);
    ib.f.i64_and();
    ib.f.i64_const(0);
    ib.f.i64_eq();
    ib.f.if_(BlockType::Empty);
    if kind == 2 {
        // mul: araw==0 -> 0 ; araw==-1 -> (b==MIN ? bigint : -b) ; else overflow check
        ib.f.local_get(0);
        ib.f.i64_const(1);
        ib.f.i64_shr_s();
        ib.f.i64_const(0);
        ib.f.i64_eq();
        ib.f.if_(BlockType::Empty);
        ib.f.i64_const(0);
        ib.f.return_();
        ib.f.end();
        ib.f.local_get(0);
        ib.f.i64_const(1);
        ib.f.i64_shr_s();
        ib.f.i64_const(-1);
        ib.f.i64_eq();
        ib.f.if_(BlockType::Empty);
        ib.f.local_get(1);
        ib.f.i64_const(i64::MIN);
        ib.f.i64_ne();
        ib.f.if_(BlockType::Empty);
        ib.f.i64_const(0);
        ib.f.local_get(1);
        ib.f.i64_sub();
        ib.f.return_();
        ib.f.end();
        ib.f.else_();
        let p = ib.temp();
        ib.f.local_get(0);
        ib.f.i64_const(1);
        ib.f.i64_shr_s();
        ib.f.local_get(1);
        ib.f.i64_mul();
        ib.f.local_set(p);
        ib.f.local_get(p);
        ib.f.local_get(0);
        ib.f.i64_const(1);
        ib.f.i64_shr_s();
        ib.f.i64_div_s();
        ib.f.local_get(1);
        ib.f.i64_eq();
        ib.f.if_(BlockType::Empty);
        ib.f.local_get(p);
        ib.f.return_();
        ib.f.end();
        ib.f.end();
    } else {
        let r = ib.temp();
        ib.f.local_get(0);
        ib.f.local_get(1);
        if kind == 0 {
            ib.f.i64_add();
        } else {
            ib.f.i64_sub();
        }
        ib.f.local_set(r);
        // overflow?
        ib.f.local_get(0);
        ib.f.local_get(r);
        ib.f.i64_xor();
        if kind == 0 {
            ib.f.local_get(1);
        } else {
            ib.f.local_get(0);
        }
        ib.f.local_get(r);
        ib.f.i64_xor();
        ib.f.i64_and();
        ib.f.i64_const(0);
        ib.f.i64_ge_s();
        ib.f.if_(BlockType::Empty);
        ib.f.local_get(r);
        ib.f.return_();
        ib.f.end();
    }
    ib.f.end();
    // bigint path
    let abuf = ib.alloc_buf(256);
    let bbuf = ib.alloc_buf(256);
    let obuf = ib.alloc_buf(512);
    let (sa, na) = ib.to_mag(0, abuf);
    let (sbv, nb) = ib.to_mag(1, bbuf);
    if kind == 2 {
        ib.f.local_get(abuf);
        ib.f.local_get(na);
        ib.f.local_get(bbuf);
        ib.f.local_get(nb);
        ib.f.local_get(obuf);
        ib.f.call(mag_mul_idx);
        let n = ib.temp();
        ib.f.local_set(n);
        let sign = ib.temp();
        ib.f.local_get(sa);
        ib.f.local_get(sbv);
        ib.f.i64_mul();
        ib.f.local_set(sign);
        let r = ib.from_mag(sign, obuf, n);
        ib.f.local_get(r);
        return ib.f;
    }
    let sb_eff = sbv;
    if kind == 1 {
        let neg = ib.temp();
        ib.f.local_get(sbv);
        ib.f.i64_const(-1);
        ib.f.i64_mul();
        ib.f.local_set(neg);
        // use neg as sb_eff by swapping: recompute via local copy trick: store into sbv temp (mutate)
        ib.f.local_get(neg);
        ib.f.local_set(sbv);
    }
    let _ = sb_eff;
    ib.f.local_get(sa);
    ib.f.local_get(sbv);
    ib.f.i64_eq();
    ib.f.if_(BlockType::Empty);
    ib.f.local_get(abuf);
    ib.f.local_get(na);
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.local_get(obuf);
    ib.f.call(mag_add_idx);
    let n = ib.temp();
    ib.f.local_set(n);
    let r = ib.from_mag(sa, obuf, n);
    ib.f.local_get(r);
    ib.f.return_();
    ib.f.end();
    ib.f.local_get(abuf);
    ib.f.local_get(na);
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.call(mag_cmp_idx);
    let c = ib.temp();
    ib.f.local_set(c);
    ib.f.local_get(c);
    ib.f.i64_const(0);
    ib.f.i64_eq();
    ib.f.if_(BlockType::Empty);
    ib.f.i64_const(0);
    ib.f.return_();
    ib.f.end();
    ib.f.local_get(c);
    ib.f.i64_const(0);
    ib.f.i64_gt_s();
    ib.f.if_(BlockType::Empty);
    ib.f.local_get(abuf);
    ib.f.local_get(na);
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.local_get(obuf);
    ib.f.call(mag_sub_idx);
    let n = ib.temp();
    ib.f.local_set(n);
    let r = ib.from_mag(sa, obuf, n);
    ib.f.local_get(r);
    ib.f.return_();
    ib.f.else_();
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.local_get(abuf);
    ib.f.local_get(na);
    ib.f.local_get(obuf);
    ib.f.call(mag_sub_idx);
    let n = ib.temp();
    ib.f.local_set(n);
    let r = ib.from_mag(sbv, obuf, n);
    ib.f.local_get(r);
    ib.f.return_();
    ib.f.end();
    ib.f.i64_const(0);
    ib.f
}

fn helper_divmod_kind(
    kind: u32,
    alloc_idx: u32,
    trap_idx: u32,
    to_mag_idx: u32,
    from_mag_idx: u32,
    mag_cmp_idx: u32,
    mag_add_idx: u32,
    mag_sub_idx: u32,
    mag_divmod_idx: u32,
) -> FB {
    let _ = (mag_cmp_idx, mag_divmod_idx);
    let mut ib = IB {
        f: FB::new(vec![(40, ValType::I64)]),
        next: 2,
        trap: trap_idx,
        alloc: alloc_idx,
        to_mag: to_mag_idx,
        from_mag: from_mag_idx,
    };
    // fixnum fast path: both fix && b_raw != 0
    ib.f.local_get(0);
    ib.f.local_get(1);
    ib.f.i64_or();
    ib.f.i64_const(1);
    ib.f.i64_and();
    ib.f.i64_const(0);
    ib.f.i64_eq();
    ib.f.local_get(1);
    ib.f.i64_const(1);
    ib.f.i64_shr_s();
    ib.f.i64_const(0);
    ib.f.i64_ne();
    ib.f.i32_and();
    ib.f.if_(BlockType::Empty);
    // raw a,b in temps
    let araw = ib.temp();
    let braw = ib.temp();
    ib.f.local_get(0);
    ib.f.i64_const(1);
    ib.f.i64_shr_s();
    ib.f.local_set(araw);
    ib.f.local_get(1);
    ib.f.i64_const(1);
    ib.f.i64_shr_s();
    ib.f.local_set(braw);
    match kind {
        2 => {
            // quot trunc
            ib.f.local_get(araw);
            ib.f.local_get(braw);
            ib.f.i64_div_s();
            ib.f.i64_const(1);
            ib.f.i64_shl();
            ib.f.return_();
        }
        3 => {
            ib.f.local_get(araw);
            ib.f.local_get(braw);
            ib.f.i64_rem_s();
            ib.f.i64_const(1);
            ib.f.i64_shl();
            ib.f.return_();
        }
        0 => {
            // div floor
            let q = ib.temp();
            let r = ib.temp();
            ib.f.local_get(araw);
            ib.f.local_get(braw);
            ib.f.i64_div_s();
            ib.f.local_set(q);
            ib.f.local_get(araw);
            ib.f.local_get(braw);
            ib.f.i64_rem_s();
            ib.f.local_set(r);
            ib.f.local_get(r);
            ib.f.i64_const(0);
            ib.f.i64_ne();
            ib.f.if_(BlockType::Empty);
            ib.f.local_get(r);
            ib.f.i64_const(0);
            ib.f.i64_lt_s();
            ib.f.local_get(braw);
            ib.f.i64_const(0);
            ib.f.i64_lt_s();
            ib.f.i32_ne();
            ib.f.if_(BlockType::Empty);
            ib.f.local_get(q);
            ib.f.i64_const(1);
            ib.f.i64_sub();
            ib.f.local_set(q);
            ib.f.end();
            ib.f.end();
            ib.f.local_get(q);
            ib.f.i64_const(1);
            ib.f.i64_shl();
            ib.f.return_();
        }
        _ => {
            // mod floor
            let r = ib.temp();
            ib.f.local_get(araw);
            ib.f.local_get(braw);
            ib.f.i64_rem_s();
            ib.f.local_set(r);
            ib.f.local_get(r);
            ib.f.i64_const(0);
            ib.f.i64_ne();
            ib.f.if_(BlockType::Empty);
            ib.f.local_get(r);
            ib.f.i64_const(0);
            ib.f.i64_lt_s();
            ib.f.local_get(braw);
            ib.f.i64_const(0);
            ib.f.i64_lt_s();
            ib.f.i32_ne();
            ib.f.if_(BlockType::Empty);
            ib.f.local_get(r);
            ib.f.local_get(braw);
            ib.f.i64_add();
            ib.f.local_set(r);
            ib.f.end();
            ib.f.end();
            ib.f.local_get(r);
            ib.f.i64_const(1);
            ib.f.i64_shl();
            ib.f.return_();
        }
    }
    ib.f.end();
    // bigint path (mirrors slow_divmod)
    let abuf = ib.alloc_buf(256);
    let bbuf = ib.alloc_buf(256);
    let qbuf = ib.alloc_buf(512);
    let rbuf = ib.alloc_buf(512);
    let obuf = ib.alloc_buf(512);
    let (sa, na) = ib.to_mag(0, abuf);
    let (sbv, nb) = ib.to_mag(1, bbuf);
    ib.f.local_get(sbv);
    ib.f.i64_const(0);
    ib.f.i64_eq();
    ib.f.if_(BlockType::Empty);
    ib.trap(E_DIV_ZERO);
    ib.f.return_();
    ib.f.end();
    ib.f.local_get(abuf);
    ib.f.local_get(na);
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.local_get(qbuf);
    ib.f.local_get(rbuf);
    ib.f.call(mag_divmod_idx);
    let rn = ib.temp();
    ib.f.local_set(rn);
    let qn = ib.temp();
    ib.f.local_set(qn);
    let r_nz = ib.temp();
    ib.f.i64_const(0);
    ib.f.local_set(r_nz);
    let i = ib.temp();
    ib.f.i64_const(0);
    ib.f.local_set(i);
    ib.f.block(BlockType::Empty);
    ib.f.loop_(BlockType::Empty);
    ib.f.local_get(i);
    ib.f.local_get(rn);
    ib.f.i64_ge_s();
    ib.f.br_if(1);
    h_load_limb(&mut ib.f, rbuf, i);
    ib.f.i32_eqz();
    ib.f.i32_eqz();
    ib.f.if_(BlockType::Empty);
    ib.f.i64_const(1);
    ib.f.local_set(r_nz);
    ib.f.end();
    ib.f.local_get(i);
    ib.f.i64_const(1);
    ib.f.i64_add();
    ib.f.local_set(i);
    ib.f.br(0);
    ib.f.end();
    ib.f.end();
    match kind {
        2 => {
            let sign = ib.temp();
            ib.f.local_get(sa);
            ib.f.local_get(sbv);
            ib.f.i64_mul();
            ib.f.local_set(sign);
            let r = ib.from_mag(sign, qbuf, qn);
            ib.f.local_get(r);
            return ib.f;
        }
        3 => {
            let r = ib.from_mag(sa, rbuf, rn);
            ib.f.local_get(r);
            return ib.f;
        }
        _ => {}
    }
    let adj = ib.temp();
    ib.f.local_get(sa);
    ib.f.local_get(sbv);
    ib.f.i64_ne();
    ib.f.local_get(r_nz);
    ib.f.i64_const(1);
    ib.f.i64_eq();
    ib.f.i32_and();
    ib.f.i64_extend_i32_u();
    ib.f.local_set(adj);
    if kind == 0 {
        // div floor
        ib.f.local_get(adj);
        ib.f.i64_const(0);
        ib.f.i64_ne();
        ib.f.if_(BlockType::Empty);
        let onebuf = ib.alloc_buf(256);
        ib.f.local_get(onebuf);
        ib.f.i32_wrap_i64();
        ib.f.i32_const(1);
        ib.f.i32_store(memarg(2));
        ib.f.local_get(qbuf);
        ib.f.local_get(qn);
        ib.f.local_get(onebuf);
        ib.f.i64_const(1);
        ib.f.local_get(obuf);
        ib.f.call(mag_add_idx);
        let n = ib.temp();
        ib.f.local_set(n);
        let sign = ib.temp();
        ib.f.local_get(sa);
        ib.f.local_get(sbv);
        ib.f.i64_mul();
        ib.f.local_set(sign);
        let r = ib.from_mag(sign, obuf, n);
        ib.f.local_get(r);
        ib.f.return_();
        ib.f.end();
        let sign = ib.temp();
        ib.f.local_get(sa);
        ib.f.local_get(sbv);
        ib.f.i64_mul();
        ib.f.local_set(sign);
        let r = ib.from_mag(sign, qbuf, qn);
        ib.f.local_get(r);
        return ib.f;
    }
    // mod floor
    ib.f.local_get(adj);
    ib.f.i64_const(0);
    ib.f.i64_ne();
    ib.f.if_(BlockType::Empty);
    ib.f.local_get(bbuf);
    ib.f.local_get(nb);
    ib.f.local_get(rbuf);
    ib.f.local_get(rn);
    ib.f.local_get(obuf);
    ib.f.call(mag_sub_idx);
    let n = ib.temp();
    ib.f.local_set(n);
    let r = ib.from_mag(sbv, obuf, n);
    ib.f.local_get(r);
    ib.f.return_();
    ib.f.end();
    let r = ib.from_mag(sa, rbuf, rn);
    ib.f.local_get(r);
    ib.f
}

fn helper_int_cmp_wrap(kind: u32, cmp_idx: u32) -> FB {
    // kind 0=eq 1=lt 2=le ; (a,b)->bool Val via cmp_int
    let mut f = FB::new(vec![(1, ValType::I64)]);
    f.local_get(0);
    f.local_get(1);
    f.call(cmp_idx);
    f.local_set(2);
    f.i64_const(VAL_TRUE as i64);
    f.i64_const(VAL_FALSE as i64);
    f.local_get(2);
    f.i64_const(0);
    match kind {
        0 => f.i64_eq(),
        1 => f.i64_lt_s(),
        _ => f.i64_le_s(),
    };
    f.select();
    f
}

fn helper_case_fallback(apply_slow_idx: u32) -> FB {
    // (fallback_val, obj_ptr, flen) -> Val ; locals 3=cur,4=i,5=ftmp
    let mut f = FB::new(vec![(3, ValType::I64)]);
    f.local_get(0);
    f.local_set(3);
    f.i64_const(0);
    f.local_set(4);
    f.block(BlockType::Result(ValType::I64));
    f.loop_(BlockType::Empty);
    f.local_get(4);
    f.local_get(2);
    f.i64_ge_s();
    f.if_(BlockType::Empty);
    f.local_get(3);
    f.br(2);
    f.end();
    // ftmp = load(obj + 24 + i*8)  (obj in local1)
    f.local_get(1);
    f.i64_const(24);
    f.i64_add();
    f.local_get(4);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(5);
    // cur = apply(cur, ftmp)
    f.block(BlockType::Result(ValType::I64));
    f.local_get(3);
    f.i64_const(7);
    f.i64_and();
    f.i64_const(3);
    f.i64_eq();
    f.if_(BlockType::Result(ValType::I64));
    f.local_get(3);
    f.i64_const(13);
    f.i64_add();
    f.local_get(5);
    f.local_get(3);
    f.i64_const(-3);
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.i32_wrap_i64();
    f.call_indirect(TY_CLOSURE, 0);
    f.else_();
    f.local_get(3);
    f.local_get(5);
    f.call(apply_slow_idx);
    f.end();
    f.end();
    f.local_set(3);
    f.local_get(4);
    f.i64_const(1);
    f.i64_add();
    f.local_set(4);
    f.br(0);
    f.end();
    f.local_get(3);
    f.end();
    f
}

/// Shared curry-stage closure body replacing the per-`Case` shim
/// closures the lowerer synthesizes (see `Plan::curry_stage`).
/// Env layout (capture words at obj+16): [target_idx, arity,
/// n_applied, target_env_len, target_env..., applied_args...].
/// (env, arg) -> Val: while n+1 < arity, build the next-stage
/// closure; on the last argument, pack fields + target env and
/// call_indirect the CaseTarget (type 0 == (env, fields) shape).
fn helper_case_curry(self_idx: u32, alloc_idx: u32) -> FB {
    // locals: 0 env, 1 arg, 2 t_idx, 3 arity, 4 n, 5 c, 6 ptr,
    // 7 fields, 8 env2, 9 i, 10 tmp, 11 total, 12 res
    let mut f = FB::new(vec![(11, ValType::I64)]);
    for (dst, off) in [(2u32, 0i64), (3, 8), (4, 16), (5, 24)] {
        h_load64(&mut f, 0, off);
        f.local_set(dst);
    }
    f.local_get(4);
    f.i64_const(1);
    f.i64_add();
    f.local_get(3);
    f.i64_lt_s();
    f.if_(BlockType::Empty);
    // total = 4 + c + n + 1
    f.local_get(5);
    f.local_get(4);
    f.i64_add();
    f.i64_const(5);
    f.i64_add();
    f.local_set(11);
    // ptr = alloc(16 + total*8)
    f.local_get(11);
    f.i64_const(8);
    f.i64_mul();
    f.i64_const(16);
    f.i64_add();
    f.call(alloc_idx);
    f.local_set(6);
    // word0 = self_idx, word1 = total
    f.local_get(6);
    f.i32_wrap_i64();
    f.i64_const(self_idx as i64);
    f.i64_store(memarg(3));
    h_store64(&mut f, 6, 8, 11);
    // copy 4+c+n words env -> ptr+16
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(11);
    f.i64_const(1);
    f.i64_sub();
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(0);
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(10);
    f.local_get(6);
    f.i64_const(16);
    f.i64_add();
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(10);
    f.i64_store(memarg(3));
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    // store(ptr + 16 + 8*(total-1), arg)
    f.local_get(6);
    f.i64_const(16);
    f.i64_add();
    f.local_get(11);
    f.i64_const(1);
    f.i64_sub();
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(1);
    f.i64_store(memarg(3));
    f.local_get(6);
    f.i64_const(3);
    f.i64_or();
    f.local_set(12);
    f.else_();
    // fields = alloc(arity*8)
    f.local_get(3);
    f.i64_const(8);
    f.i64_mul();
    f.call(alloc_idx);
    f.local_set(7);
    // copy n applied args: fields[8*i] = env[32 + 8*c + 8*i]
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(4);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(0);
    f.i64_const(32);
    f.i64_add();
    f.local_get(5);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(10);
    f.local_get(7);
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(10);
    f.i64_store(memarg(3));
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    // fields[8*n] = arg
    f.local_get(7);
    f.local_get(4);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(1);
    f.i64_store(memarg(3));
    // env2 = c==0 ? 0 : alloc+copy of target env words
    f.local_get(5);
    f.i64_const(0);
    f.i64_eq();
    f.if_(BlockType::Empty);
    f.i64_const(0);
    f.local_set(8);
    f.else_();
    f.local_get(5);
    f.i64_const(8);
    f.i64_mul();
    f.call(alloc_idx);
    f.local_set(8);
    f.i64_const(0);
    f.local_set(9);
    f.block(BlockType::Empty);
    f.loop_(BlockType::Empty);
    f.local_get(9);
    f.local_get(5);
    f.i64_ge_s();
    f.br_if(1);
    f.local_get(0);
    f.i64_const(32);
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.i64_load(memarg(3));
    f.local_set(10);
    f.local_get(8);
    f.local_get(9);
    f.i64_const(8);
    f.i64_mul();
    f.i64_add();
    f.i32_wrap_i64();
    f.local_get(10);
    f.i64_store(memarg(3));
    f.local_get(9);
    f.i64_const(1);
    f.i64_add();
    f.local_set(9);
    f.br(0);
    f.end();
    f.end();
    f.end();
    // res = call_indirect(env2, fields, t_idx)
    f.local_get(8);
    f.local_get(7);
    f.local_get(2);
    f.i32_wrap_i64();
    f.call_indirect(TY_CLOSURE, 0);
    f.local_set(12);
    f.end();
    f.local_get(12);
    f
}
