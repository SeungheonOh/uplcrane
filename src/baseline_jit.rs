use std::mem::offset_of;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::ast::{Builtin, EvalError, EvalResult, ExBudget, Term, cost};
use crate::flat_ast::{FlatAst, FlatNode, NodeId};
use crate::jit::{
    JitCompileError, JitConfig, JitMemory, LazyCodePool, RtHelper, SlabPool, discharge_jit_ast,
};
use crate::runtime::{
    CLOSURE_HEADER_SIZE, CONSTR_HEADER_SIZE, CTX_OFF_BUMP_END, CTX_OFF_BUMP_PTR,
    CTX_OFF_CPU_BUDGET, CTX_OFF_LAZY_INNER, CTX_OFF_MEM_BUDGET, CTX_OFF_RT_HELPERS, HEAP_CONSTR,
    HEAP_LIST, ListObj, RuntimeCtx, TAG_CLOSURE, TAG_DELAY, TAG_HEAP, TAG_MASK, VAL_ERR,
    VAL_FALSE, VAL_TRUE, VAL_UNIT, Val,
};

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use crate::jit::{pthread_jit_write_protect_np, sys_icache_invalidate};

#[derive(Debug, Clone, Copy)]
pub struct BaselineStats {
    pub total_nodes: usize,
    pub compiled_funcs: usize,
    pub init_compile: Duration,
    pub lazy_compile: Duration,
    pub code_bytes: usize,
}

pub(crate) struct BaselineStubs {
    _mem: JitMemory,
    pub(crate) clo_stub_addr: usize,
    pub(crate) del_stub_addr: usize,
}

impl BaselineStubs {
    pub(crate) fn new() -> Result<Self, JitCompileError> {
        let mut a = MacroAsm::new();
        let clo_off = a.emit_lazy_stub(true);
        while a.len() % 16 != 0 {
            a.emit_nop();
        }
        let del_off = a.emit_lazy_stub(false);
        let code = a.finalize_in_place();
        let page_size = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize).max(4096);
        let alloc_size = ((code.len().max(4) + page_size - 1) / page_size) * page_size;

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        let base = unsafe {
            libc::mmap(
                ptr::null_mut(),
                alloc_size,
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANON | libc::MAP_JIT,
                -1,
                0,
            )
        };
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        let base = unsafe {
            libc::mmap(
                ptr::null_mut(),
                alloc_size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };

        if base == libc::MAP_FAILED {
            return Err(JitCompileError::new("mmap failed for baseline stubs"));
        }
        let base_u8 = base as *mut u8;
        let mem = JitMemory {
            base: base_u8,
            size: alloc_size,
        };

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(0);
            ptr::copy_nonoverlapping(code.as_ptr(), base_u8, code.len());
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(base, code.len());
        }
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        unsafe {
            ptr::copy_nonoverlapping(code.as_ptr(), base_u8, code.len());
            if libc::mprotect(base, alloc_size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                return Err(JitCompileError::new("mprotect RX failed for baseline stubs"));
            }
        }

        let base_addr = base_u8 as usize;
        Ok(Self {
            _mem: mem,
            clo_stub_addr: base_addr + clo_off,
            del_stub_addr: base_addr + del_off,
        })
    }
}

struct BaselineBufs {
    asm: MacroAsm,
    bindings: Vec<VarLoc>,
    lam_ends_buf: Vec<u32>,
    cap_tmp: Vec<u32>,
    fv_spans: Vec<u64>,
    fv_pool: Vec<u32>,
}

struct BaselineCompilerState {
    pool: LazyCodePool,
    bufs: BaselineBufs,
    compiled_count: usize,
    code_bytes: usize,
    lazy_compile_ns: u64,
}

struct BaselineInner {
    ast: FlatAst,
    code_table: Box<[AtomicUsize]>,
    track_budget: bool,
    clo_stub_addr: usize,
    del_stub_addr: usize,
    _stubs: Arc<BaselineStubs>,
    compiler: Mutex<BaselineCompilerState>,
}

unsafe impl Send for BaselineCompilerState {}
unsafe impl Send for BaselineInner {}
unsafe impl Sync for BaselineInner {}

pub struct BaselineCompiledProgram {
    inner: Box<BaselineInner>,
    entry_addr: usize,
    init_compile: Duration,
}

impl BaselineCompiledProgram {
    pub fn execute(&self, budget: ExBudget) -> EvalResult {
        self.execute_with_stats(budget).0
    }

    pub fn execute_with_stats(&self, budget: ExBudget) -> (EvalResult, usize) {
        let mut ctx = self.new_ctx(budget);
        let res = self.execute_in_ctx(&mut ctx, budget);
        let bytes = ctx.arena_bytes_used();
        (res, bytes)
    }

    pub fn new_ctx(&self, budget: ExBudget) -> RuntimeCtx {
        RuntimeCtx::new(budget, self.inner.track_budget, &self.inner.ast.constants)
    }

    pub fn execute_in_ctx(&self, ctx: &mut RuntimeCtx, budget: ExBudget) -> EvalResult {
        ctx.reset(budget, self.inner.track_budget);
        ctx.lazy_inner = (&*self.inner as *const BaselineInner) as usize;
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val, Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        let val = entry_fn(ctx as *mut RuntimeCtx, ptr::null(), 0);
        let result = ctx.val_to_output(val);
        let budget_spent = if self.inner.track_budget {
            ctx.spent()
        } else {
            ExBudget::new(0, 0)
        };
        EvalResult {
            value: result,
            budget_spent,
            logs: std::mem::take(&mut ctx.logs),
        }
    }

    pub fn execute_val_in_ctx(&self, ctx: &mut RuntimeCtx, budget: ExBudget) -> Val {
        ctx.reset(budget, self.inner.track_budget);
        ctx.lazy_inner = (&*self.inner as *const BaselineInner) as usize;
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val, Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        entry_fn(ctx as *mut RuntimeCtx, ptr::null(), 0)
    }

    #[inline]
    pub fn call_closure_in_ctx(&self, ctx: &mut RuntimeCtx, func: Val, arg: Val) -> Val {
        ctx.lazy_inner = (&*self.inner as *const BaselineInner) as usize;
        ctx.call_closure(func, arg)
    }

    pub fn execute_term(&self, budget: ExBudget) -> Result<Term, EvalError> {
        let mut ctx = self.new_ctx(budget);
        ctx.lazy_inner = (&*self.inner as *const BaselineInner) as usize;
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val, Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        let val = entry_fn(&mut ctx as *mut RuntimeCtx, ptr::null(), 0);
        discharge_baseline_val(&ctx, val, &self.inner.ast)
    }

    pub fn stats(&self) -> BaselineStats {
        let comp = self.inner.compiler.lock().expect("baseline compiler lock");
        BaselineStats {
            total_nodes: self.inner.ast.nodes.len(),
            compiled_funcs: comp.compiled_count,
            init_compile: self.init_compile,
            lazy_compile: Duration::from_nanos(comp.lazy_compile_ns),
            code_bytes: comp.code_bytes,
        }
    }
}

fn discharge_baseline_val(ctx: &RuntimeCtx, v: Val, ast: &FlatAst) -> Result<Term, EvalError> {
    ctx.val_to_term_with(v, &|c, val| {
        let tag = val & TAG_MASK;
        if tag == TAG_CLOSURE || tag == TAG_DELAY {
            let obj_ptr = (val - tag) as *const u8;
            let meta = unsafe { *(obj_ptr.add(8) as *const u64) };
            let node_id = (meta >> 32) as u32;
            let env_len = (meta & 0xffff_ffff) as usize;
            let env_ptr = unsafe { obj_ptr.add(CLOSURE_HEADER_SIZE) as *const Val };
            let env_slice = unsafe { std::slice::from_raw_parts(env_ptr, env_len) };

            let (is_closure, body_id, init_depth) = match ast.nodes.get(node_id as usize) {
                Some(&FlatNode::Lam(b)) => (true, b, 1u32),
                Some(&FlatNode::Delay(b)) => (false, b, 0u32),
                _ => {
                    return Some(Err(EvalError::TypeError(
                        "invalid node id for baseline closure/delay".into(),
                    )));
                }
            };
            let mut lam_ends_buf = Vec::new();
            let mut cap_rels = Vec::new();
            ast.free_vars(body_id, init_depth, &mut lam_ends_buf, &mut cap_rels);
            let rels: Vec<usize> = cap_rels.into_iter().map(|r| r as usize).collect();
            let term = ast.to_term(body_id);
            let res = discharge_flat_ast_term(c, &term, init_depth as usize, &rels, env_slice, ast);
            return Some(res.map(|body| {
                if is_closure {
                    Term::Lam {
                        param: "_".into(),
                        body: Box::new(body),
                    }
                } else {
                    Term::Delay(Box::new(body))
                }
            }));
        }
        None
    })
}

fn discharge_flat_ast_term(
    ctx: &RuntimeCtx,
    term: &Term,
    depth: usize,
    capture_rels: &[usize],
    env_slice: &[Val],
    ast: &FlatAst,
) -> Result<Term, EvalError> {
    match term {
        Term::Var(name) => {
            if name.index == 0 {
                return Ok(Term::Var(name.clone()));
            }
            if name.index <= depth {
                Ok(Term::Var(name.clone()))
            } else {
                let rel = name.index - depth;
                let slot = capture_rels
                    .iter()
                    .position(|&r| r == rel)
                    .ok_or_else(|| EvalError::UnboundVariable(name.text.clone()))?;
                discharge_baseline_val(ctx, env_slice[slot], ast)
            }
        }
        Term::Lam { param, body } => Ok(Term::Lam {
            param: param.clone(),
            body: Box::new(discharge_flat_ast_term(
                ctx,
                body,
                depth + 1,
                capture_rels,
                env_slice,
                ast,
            )?),
        }),
        Term::Delay(inner) => Ok(Term::Delay(Box::new(discharge_flat_ast_term(
            ctx,
            inner,
            depth,
            capture_rels,
            env_slice,
            ast,
        )?))),
        Term::Force(inner) => Ok(Term::Force(Box::new(discharge_flat_ast_term(
            ctx,
            inner,
            depth,
            capture_rels,
            env_slice,
            ast,
        )?))),
        Term::Apply(f, a) => Ok(Term::Apply(
            Box::new(discharge_flat_ast_term(
                ctx,
                f,
                depth,
                capture_rels,
                env_slice,
                ast,
            )?),
            Box::new(discharge_flat_ast_term(
                ctx,
                a,
                depth,
                capture_rels,
                env_slice,
                ast,
            )?),
        )),
        Term::Constant(c) => Ok(Term::Constant(c.clone())),
        Term::Error => Ok(Term::Error),
        Term::Builtin(b) => Ok(Term::Builtin(*b)),
        Term::Constr { tag, fields } => {
            let mut out = Vec::with_capacity(fields.len());
            for f in fields {
                out.push(discharge_flat_ast_term(
                    ctx,
                    f,
                    depth,
                    capture_rels,
                    env_slice,
                    ast,
                )?);
            }
            Ok(Term::Constr {
                tag: *tag,
                fields: out,
            })
        }
        Term::Case {
            scrutinee,
            branches,
        } => {
            let mut out = Vec::with_capacity(branches.len());
            for br in branches {
                out.push(discharge_flat_ast_term(
                    ctx,
                    br,
                    depth,
                    capture_rels,
                    env_slice,
                    ast,
                )?);
            }
            Ok(Term::Case {
                scrutinee: Box::new(discharge_flat_ast_term(
                    ctx,
                    scrutinee,
                    depth,
                    capture_rels,
                    env_slice,
                    ast,
                )?),
                branches: out,
            })
        }
    }
}

pub(crate) fn compile_baseline_with_pools(
    ast: FlatAst,
    config: JitConfig,
    slab_pool: Arc<SlabPool>,
    stubs: Arc<BaselineStubs>,
) -> Result<BaselineCompiledProgram, JitCompileError> {
    let _ = discharge_jit_ast;
    let t0 = Instant::now();
    let n_nodes = ast.nodes.len();
    let mut table_vec = Vec::with_capacity(n_nodes);
    for _ in 0..n_nodes {
        table_vec.push(AtomicUsize::new(0));
    }
    let code_table = table_vec.into_boxed_slice();

    let inner = Box::new(BaselineInner {
        ast,
        code_table,
        track_budget: config.track_budget,
        clo_stub_addr: stubs.clo_stub_addr,
        del_stub_addr: stubs.del_stub_addr,
        _stubs: stubs,
        compiler: Mutex::new(BaselineCompilerState {
            pool: LazyCodePool::new_with_pool(slab_pool),
            bufs: BaselineBufs {
                asm: MacroAsm::new(),
                bindings: Vec::with_capacity(64),
                lam_ends_buf: Vec::with_capacity(32),
                cap_tmp: Vec::with_capacity(32),
                fv_spans: vec![u64::MAX; n_nodes],
                fv_pool: Vec::with_capacity(256),
            },
            compiled_count: 0,
            code_bytes: 0,
            lazy_compile_ns: 0,
        }),
    });

    let entry_addr = {
        let mut comp = inner.compiler.lock().expect("baseline compiler lock");
        let comp_ref = &mut *comp;
        let code = compile_baseline_fn(&inner, &mut comp_ref.bufs, 0, FnKind::Entry)?;
        let len = code.len();
        let addr = comp_ref.pool.emit_bytes(code)?;
        comp_ref.compiled_count = 1;
        comp_ref.code_bytes = len;
        addr
    };

    Ok(BaselineCompiledProgram {
        inner,
        entry_addr,
        init_compile: t0.elapsed(),
    })
}

unsafe extern "C" fn rt_baseline_compile(inner_ptr: usize, node_id: u64) -> usize {
    let inner = unsafe { &*(inner_ptr as *const BaselineInner) };
    let idx = node_id as usize;
    let mut comp = inner.compiler.lock().expect("baseline compiler lock");
    let existing = inner.code_table[idx].load(Ordering::Acquire);
    if existing != 0 && existing != inner.clo_stub_addr && existing != inner.del_stub_addr {
        return existing;
    }
    let t0 = Instant::now();
    let kind = match inner.ast.nodes[idx] {
        FlatNode::Lam(_) => FnKind::Closure,
        FlatNode::Delay(_) => FnKind::Delay,
        _ => panic!("invalid node kind in rt_baseline_compile"),
    };
    let comp_ref = &mut *comp;
    let code = compile_baseline_fn(inner, &mut comp_ref.bufs, node_id as u32, kind)
        .expect("baseline fn compile failed");
    let len = code.len();
    let addr = comp_ref
        .pool
        .emit_bytes(code)
        .expect("baseline pool emit failed");
    let dt = t0.elapsed().as_nanos() as u64;
    comp_ref.compiled_count += 1;
    comp_ref.code_bytes += len;
    comp_ref.lazy_compile_ns += dt;
    inner.code_table[idx].store(addr, Ordering::Release);
    addr
}

#[derive(Clone, Copy)]
enum FnKind {
    Entry,
    Closure,
    Delay,
}

#[derive(Clone, Copy)]
enum VarLoc {
    Slot(u32),
    Env(u32),
}

struct BaselineFnCompiler<'a> {
    ast: &'a FlatAst,
    inner: &'a BaselineInner,
    a: &'a mut MacroAsm,
    track_budget: bool,
    pending_steps: i64,
    next_slot: u32,
    max_slots: u32,
    bindings: &'a mut Vec<VarLoc>,
    cap_start: usize,
    cap_len: usize,
    lam_ends_buf: &'a mut Vec<u32>,
    cap_tmp: &'a mut Vec<u32>,
    fv_spans: &'a mut [u64],
    fv_pool: &'a mut Vec<u32>,
    err_lbl: Option<Label>,
    oob_lbl: Option<Label>,
}

fn get_or_compute_fv(
    ast: &FlatAst,
    node_id: NodeId,
    body_id: NodeId,
    init_depth: u32,
    lam_ends_buf: &mut Vec<u32>,
    cap_tmp: &mut Vec<u32>,
    fv_spans: &mut [u64],
    fv_pool: &mut Vec<u32>,
) -> (usize, usize) {
    let span = fv_spans[node_id as usize];
    if span != u64::MAX {
        let start = (span >> 32) as usize;
        let len = (span & 0xFFFF_FFFF) as usize;
        return (start, len);
    }
    ast.free_vars(body_id, init_depth, lam_ends_buf, cap_tmp);
    let start = fv_pool.len();
    let len = cap_tmp.len();
    fv_pool.extend_from_slice(cap_tmp);
    fv_spans[node_id as usize] = ((start as u64) << 32) | (len as u64);
    (start, len)
}

fn compile_baseline_fn<'a>(
    inner: &BaselineInner,
    bufs: &'a mut BaselineBufs,
    func_node_id: NodeId,
    kind: FnKind,
) -> Result<&'a [u8], JitCompileError> {
    let ast = &inner.ast;
    bufs.asm.clear();
    bufs.bindings.clear();
    bufs.lam_ends_buf.clear();
    let mut next_slot = 0u32;

    let (body_id, cap_start, cap_len) = match kind {
        FnKind::Entry => (0, 0, 0),
        FnKind::Closure => {
            let FlatNode::Lam(b) = ast.nodes[func_node_id as usize] else {
                return Err(JitCompileError::new("expected Lam node"));
            };
            let (s, l) = get_or_compute_fv(
                ast,
                func_node_id,
                b,
                1,
                &mut bufs.lam_ends_buf,
                &mut bufs.cap_tmp,
                &mut bufs.fv_spans,
                &mut bufs.fv_pool,
            );
            bufs.bindings.push(VarLoc::Slot(0));
            next_slot = 1;
            (b, s, l)
        }
        FnKind::Delay => {
            let FlatNode::Delay(b) = ast.nodes[func_node_id as usize] else {
                return Err(JitCompileError::new("expected Delay node"));
            };
            let (s, l) = get_or_compute_fv(
                ast,
                func_node_id,
                b,
                0,
                &mut bufs.lam_ends_buf,
                &mut bufs.cap_tmp,
                &mut bufs.fv_spans,
                &mut bufs.fv_pool,
            );
            (b, s, l)
        }
    };

    let mut fc = BaselineFnCompiler {
        ast,
        inner,
        a: &mut bufs.asm,
        track_budget: inner.track_budget,
        pending_steps: 0,
        next_slot,
        max_slots: next_slot,
        bindings: &mut bufs.bindings,
        cap_start,
        cap_len,
        lam_ends_buf: &mut bufs.lam_ends_buf,
        cap_tmp: &mut bufs.cap_tmp,
        fv_spans: &mut bufs.fv_spans,
        fv_pool: &mut bufs.fv_pool,
        err_lbl: None,
        oob_lbl: None,
    };

    let frame_patch = fc.a.emit_prologue();
    if matches!(kind, FnKind::Closure) {
        fc.a.store_slot(0, Reg::Arg2);
    }

    if fc.emit_node(body_id, true) {
        fc.flush_steps();
        fc.a.emit_ret();
    }

    if let Some(lbl) = fc.err_lbl {
        fc.a.bind_label(lbl);
        fc.a.mov_imm(Reg::R0, VAL_ERR as i64);
        fc.a.emit_ret();
    }
    if let Some(lbl) = fc.oob_lbl {
        fc.a.bind_label(lbl);
        fc.a.emit_call_rt1(RtHelper::OutOfBudget as usize, Reg::Ctx);
        fc.a.emit_ret();
    }

    let frame_bytes = (((fc.max_slots as usize) * 8) + 15) & !15;
    fc.a.patch_prologue(frame_patch, frame_bytes as u32);
    Ok(bufs.asm.finalize_in_place())
}

impl<'a> BaselineFnCompiler<'a> {
    #[inline]
    fn alloc_slot(&mut self) -> u32 {
        let s = self.next_slot;
        self.next_slot += 1;
        if self.next_slot > self.max_slots {
            self.max_slots = self.next_slot;
        }
        s
    }

    #[inline]
    fn add_steps(&mut self, steps: i64) {
        if self.track_budget {
            self.pending_steps += steps;
        }
    }

    #[inline]
    fn take_steps(&mut self) -> i64 {
        let s = self.pending_steps;
        self.pending_steps = 0;
        s
    }

    #[inline]
    fn flush_steps(&mut self) {
        if self.track_budget && self.pending_steps > 0 {
            let s = self.take_steps();
            self.emit_charge_budget(s * cost::STEP_CPU, s * cost::STEP_MEM);
        }
    }

    #[inline]
    fn err_ret_label(&mut self) -> Label {
        if let Some(l) = self.err_lbl {
            l
        } else {
            let l = self.a.new_label();
            self.err_lbl = Some(l);
            l
        }
    }

    #[inline]
    fn oob_label(&mut self) -> Label {
        if let Some(l) = self.oob_lbl {
            l
        } else {
            let l = self.a.new_label();
            self.oob_lbl = Some(l);
            l
        }
    }

    fn resolve_var(&self, db: u32) -> Option<VarLoc> {
        if db == 0 {
            return None;
        }
        let d = db as usize;
        if d <= self.bindings.len() {
            Some(self.bindings[self.bindings.len() - d])
        } else {
            let rel = (d - self.bindings.len()) as u32;
            self.fv_pool[self.cap_start..self.cap_start + self.cap_len]
                .iter()
                .position(|&r| r == rel)
                .map(|pos| VarLoc::Env(pos as u32))
        }
    }

    fn emit_load_var(&mut self, loc: VarLoc, dst: Reg) {
        match loc {
            VarLoc::Slot(s) => self.a.load_slot(dst, s),
            VarLoc::Env(e) => self.a.load_mem(dst, Reg::Env, (e * 8) as i32),
        }
    }

    fn emit_charge_budget(&mut self, cpu: i64, mem: i64) {
        if !self.track_budget || (cpu == 0 && mem == 0) {
            return;
        }
        let oob = self.oob_label();
        self.a.emit_charge_budget(cpu, mem, oob);
    }

    fn emit_err_check_r0(&mut self) {
        let err = self.err_ret_label();
        self.a.br_eq_imm(Reg::R0, VAL_ERR as i64, err);
    }

    fn emit_type_error(&mut self, code: i64) {
        self.a
            .emit_call_rt2_imm(RtHelper::TypeError as usize, Reg::Ctx, code);
        self.a.emit_ret();
    }

    fn ensure_code_slot(&self, node_id: NodeId, stub_addr: usize) -> usize {
        let slot = &self.inner.code_table[node_id as usize];
        if slot.load(Ordering::Relaxed) == 0 {
            slot.store(stub_addr, Ordering::Release);
        }
        (slot as *const AtomicUsize) as usize
    }

    fn emit_make_closure_or_delay(&mut self, node_id: NodeId, is_closure: bool) {
        let (body_id, init_depth, stub_addr, tag) = match self.ast.nodes[node_id as usize] {
            FlatNode::Lam(b) if is_closure => (b, 1u32, self.inner.clo_stub_addr, TAG_CLOSURE),
            FlatNode::Delay(b) if !is_closure => (b, 0u32, self.inner.del_stub_addr, TAG_DELAY),
            _ => unreachable!("invalid node for MakeClosure/MakeDelay"),
        };
        let slot_addr = self.ensure_code_slot(node_id, stub_addr);
        let (fv_start, env_len) = get_or_compute_fv(
            self.ast,
            node_id,
            body_id,
            init_depth,
            self.lam_ends_buf,
            self.cap_tmp,
            self.fv_spans,
            self.fv_pool,
        );

        let alloc_bytes = CLOSURE_HEADER_SIZE + env_len * 8;
        self.a.emit_bump_alloc(alloc_bytes);
        // R0 now holds `ptr`. Move `ptr` into R2 (safe across no-call var loads).
        if env_len > 0 {
            self.a.mov(Reg::R2, Reg::R0);
            // Store code_ptr
            self.a.mov_imm(Reg::R1, slot_addr as i64);
            self.a.load_mem(Reg::R1, Reg::R1, 0);
            self.a.store_mem(Reg::R2, 0, Reg::R1);
            // Store meta
            let meta = ((node_id as u64) << 32) | (env_len as u64);
            self.a.mov_imm(Reg::R1, meta as i64);
            self.a.store_mem(Reg::R2, 8, Reg::R1);

            for i in 0..env_len {
                let rel = self.fv_pool[fv_start + i];
                if let Some(vloc) = self.resolve_var(rel) {
                    self.emit_load_var(vloc, Reg::R1);
                } else {
                    self.a.mov_imm(Reg::R1, VAL_ERR as i64);
                }
                self.a
                    .store_mem(Reg::R2, (CLOSURE_HEADER_SIZE + i * 8) as i32, Reg::R1);
            }
            self.a.add_imm(Reg::R0, Reg::R2, tag as i64);
        } else {
            self.a.mov_imm(Reg::R1, slot_addr as i64);
            self.a.load_mem(Reg::R1, Reg::R1, 0);
            self.a.store_mem(Reg::R0, 0, Reg::R1);
            let meta = (node_id as u64) << 32;
            self.a.mov_imm(Reg::R1, meta as i64);
            self.a.store_mem(Reg::R0, 8, Reg::R1);
            self.a.add_imm(Reg::R0, Reg::R0, tag as i64);
        }
        self.add_steps(1);
    }

    fn emit_node(&mut self, node_id: NodeId, in_tail: bool) -> bool {
        match self.ast.nodes[node_id as usize] {
            FlatNode::Var(db) => {
                self.add_steps(1);
                if let Some(vloc) = self.resolve_var(db) {
                    self.emit_load_var(vloc, Reg::R0);
                    true
                } else {
                    self.flush_steps();
                    self.emit_type_error(7);
                    false
                }
            }
            FlatNode::Fixnum(n) => {
                self.add_steps(1);
                self.a.mov_imm(Reg::R0, n << 1);
                true
            }
            FlatNode::Bool(b) => {
                self.add_steps(1);
                let raw = if b { VAL_TRUE } else { VAL_FALSE };
                self.a.mov_imm(Reg::R0, raw as i64);
                true
            }
            FlatNode::Unit => {
                self.add_steps(1);
                self.a.mov_imm(Reg::R0, VAL_UNIT as i64);
                true
            }
            FlatNode::Const(cid) => {
                self.add_steps(1);
                self.a
                    .emit_call_rt2_imm(RtHelper::Const as usize, Reg::Ctx, cid as i64);
                true
            }
            FlatNode::Error => {
                self.add_steps(1);
                self.flush_steps();
                self.a.emit_call_rt1(RtHelper::Error as usize, Reg::Ctx);
                self.a.emit_ret();
                false
            }
            FlatNode::Builtin(b) => {
                self.add_steps(1);
                self.a.emit_call_rt2_imm(
                    RtHelper::MakeBuiltin as usize,
                    Reg::Ctx,
                    b.builtin_id() as i64,
                );
                true
            }
            FlatNode::Lam(_) => {
                self.emit_make_closure_or_delay(node_id, true);
                true
            }
            FlatNode::Delay(_) => {
                self.emit_make_closure_or_delay(node_id, false);
                true
            }
            FlatNode::Force(inner) => {
                // 1. Force-Delay cancellation
                if let FlatNode::Delay(delayed_body) = self.ast.nodes[inner as usize] {
                    self.add_steps(3);
                    return self.emit_node(delayed_body, in_tail);
                }

                // 2. Lazy branch fusion for ifThenElse / chooseList
                if let Some((b, args)) = peel_builtin_apply_ast(self.ast, inner) {
                    if b == Builtin::IfThenElse
                        && args.len() == 3
                        && let (FlatNode::Delay(then_id), FlatNode::Delay(else_id)) = (
                            self.ast.nodes[args[1] as usize],
                            self.ast.nodes[args[2] as usize],
                        )
                    {
                        return self.emit_if_then_else(args[0], then_id, else_id, 13, in_tail);
                    }
                    if b == Builtin::ChooseList
                        && args.len() == 3
                        && let (FlatNode::Delay(nil_id), FlatNode::Delay(cons_id)) = (
                            self.ast.nodes[args[1] as usize],
                            self.ast.nodes[args[2] as usize],
                        )
                    {
                        return self.emit_choose_list(args[0], nil_id, cons_id, 15, in_tail);
                    }
                }

                // 3. General Force
                if !self.emit_node(inner, false) {
                    return false;
                }
                self.add_steps(2);
                self.flush_steps();
                self.emit_force_r0(in_tail)
            }
            FlatNode::Apply(_, _) => {
                let (head_id, args) = peel_apply_spine_ast(self.ast, node_id);

                // 1. Saturated builtin recognition
                if let Some(b) = peel_builtin_from_spine(self.ast, head_id, args.len())
                    && args.len() == b.arity() as usize
                {
                    return self.emit_saturated_builtin(b, &args);
                }

                // 2. Immediate beta-reduction (`Let`-lifting)
                let lam_count = count_leading_lams_ast(self.ast, head_id);
                if lam_count > 0 {
                    let n = lam_count.min(args.len());
                    let saved_slot = self.next_slot;
                    let mut rhs_slots = SmallBuf::<u32, 8>::new();
                    for &arg_id in &args[..n] {
                        if !self.emit_node(arg_id, false) {
                            self.next_slot = saved_slot;
                            return false;
                        }
                        self.add_steps(3);
                        let loc = self.alloc_slot();
                        self.a.store_slot(loc, Reg::R0);
                        rhs_slots.push(loc);
                    }
                    let mut trail_slots = SmallBuf::<u32, 8>::new();
                    for &arg_id in &args[n..] {
                        if !self.emit_node(arg_id, false) {
                            self.next_slot = saved_slot;
                            return false;
                        }
                        let loc = self.alloc_slot();
                        self.a.store_slot(loc, Reg::R0);
                        trail_slots.push(loc);
                    }

                    let mut cur_body = head_id;
                    for (i, &loc) in rhs_slots.iter().enumerate() {
                        self.bindings.push(VarLoc::Slot(loc));
                        let _ = i;
                        match self.ast.nodes[cur_body as usize] {
                            FlatNode::Lam(b) => cur_body = b,
                            _ => unreachable!(),
                        }
                    }

                    let mut ok = self.emit_node(cur_body, in_tail && trail_slots.is_empty());
                    for _ in 0..n {
                        self.bindings.pop();
                    }

                    if ok && !trail_slots.is_empty() {
                        for (idx, &tslot) in trail_slots.iter().enumerate() {
                            let f_slot = self.alloc_slot();
                            self.a.store_slot(f_slot, Reg::R0);
                            self.a.load_slot(Reg::R0, f_slot);
                            self.a.load_slot(Reg::R1, tslot);
                            self.add_steps(2);
                            self.flush_steps();
                            let last = idx + 1 == trail_slots.len();
                            ok = self.emit_apply_r0_r1(in_tail && last);
                            if !ok {
                                break;
                            }
                        }
                    }
                    self.next_slot = saved_slot;
                    return ok;
                }

                // 3. General application chain: eval(head), then eval arg_i and apply in CBV order
                let saved_slot = self.next_slot;
                if !self.emit_node(head_id, false) {
                    return false;
                }
                for (idx, &arg_id) in args.iter().enumerate() {
                    let f_slot = self.alloc_slot();
                    self.a.store_slot(f_slot, Reg::R0);
                    if !self.emit_node(arg_id, false) {
                        self.next_slot = saved_slot;
                        return false;
                    }
                    self.a.mov(Reg::R1, Reg::R0);
                    self.a.load_slot(Reg::R0, f_slot);
                    self.next_slot = f_slot;
                    self.add_steps(2);
                    self.flush_steps();
                    let last = idx + 1 == args.len();
                    if !self.emit_apply_r0_r1(in_tail && last) {
                        self.next_slot = saved_slot;
                        return false;
                    }
                }
                self.next_slot = saved_slot;
                true
            }
            FlatNode::Constr { tag, start, len } => {
                let saved_slot = self.next_slot;
                let n = len as usize;
                let mut f_slots = SmallBuf::<u32, 8>::new();
                for i in 0..n {
                    let fid = self.ast.children[start as usize + i];
                    if !self.emit_node(fid, false) {
                        self.next_slot = saved_slot;
                        return false;
                    }
                    let s = self.alloc_slot();
                    self.a.store_slot(s, Reg::R0);
                    f_slots.push(s);
                }
                self.add_steps(1);
                let bytes = CONSTR_HEADER_SIZE + n * 8;
                self.a.emit_bump_alloc(bytes);
                self.a.mov(Reg::R2, Reg::R0);
                self.a.mov_imm(Reg::R1, HEAP_CONSTR as i64);
                self.a.store_mem(Reg::R2, 0, Reg::R1);
                self.a.mov_imm(Reg::R1, tag as i64);
                self.a.store_mem(Reg::R2, 8, Reg::R1);
                self.a.mov_imm(Reg::R1, n as i64);
                self.a.store_mem(Reg::R2, 16, Reg::R1);
                for (i, &s) in f_slots.iter().enumerate() {
                    self.a.load_slot(Reg::R1, s);
                    self.a
                        .store_mem(Reg::R2, (CONSTR_HEADER_SIZE + i * 8) as i32, Reg::R1);
                }
                self.a.add_imm(Reg::R0, Reg::R2, TAG_HEAP as i64);
                self.next_slot = saved_slot;
                true
            }
            FlatNode::Case {
                scrutinee,
                start,
                len,
            } => self.emit_case(scrutinee, start, len, in_tail),
        }
    }

    fn emit_if_then_else(
        &mut self,
        cond_id: NodeId,
        then_id: NodeId,
        else_id: NodeId,
        steps: i64,
        in_tail: bool,
    ) -> bool {
        if !self.emit_node(cond_id, false) {
            return false;
        }
        let (b_cpu, b_mem) = cost::builtin_cost(Builtin::IfThenElse);
        let total_steps = self.take_steps() + steps;
        if self.track_budget {
            self.emit_charge_budget(
                total_steps * cost::STEP_CPU + b_cpu,
                total_steps * cost::STEP_MEM + b_mem,
            );
        }

        let then_lbl = self.a.new_label();
        let else_lbl = self.a.new_label();
        let merge_lbl = if !in_tail {
            Some(self.a.new_label())
        } else {
            None
        };

        self.a.br_eq_imm(Reg::R0, VAL_TRUE as i64, then_lbl);
        self.a.br_eq_imm(Reg::R0, VAL_FALSE as i64, else_lbl);
        self.emit_type_error(1);

        let mut merged = false;
        self.a.bind_label(then_lbl);
        if self.emit_node(then_id, in_tail) {
            self.flush_steps();
            if let Some(mb) = merge_lbl {
                self.a.jmp(mb);
                merged = true;
            } else {
                self.a.emit_ret();
            }
        }

        self.a.bind_label(else_lbl);
        if self.emit_node(else_id, in_tail) {
            self.flush_steps();
            if let Some(mb) = merge_lbl {
                self.a.jmp(mb);
                merged = true;
            } else {
                self.a.emit_ret();
            }
        }

        if let (Some(mb), true) = (merge_lbl, merged) {
            self.a.bind_label(mb);
            true
        } else {
            false
        }
    }

    fn emit_choose_list(
        &mut self,
        list_id: NodeId,
        nil_id: NodeId,
        cons_id: NodeId,
        steps: i64,
        in_tail: bool,
    ) -> bool {
        if !self.emit_node(list_id, false) {
            return false;
        }
        let (b_cpu, b_mem) = cost::builtin_cost(Builtin::ChooseList);
        let total_steps = self.take_steps() + steps;
        if self.track_budget {
            self.emit_charge_budget(
                total_steps * cost::STEP_CPU + b_cpu,
                total_steps * cost::STEP_MEM + b_mem,
            );
        }

        let err_type_lbl = self.a.new_label();
        let nil_lbl = self.a.new_label();
        let cons_lbl = self.a.new_label();
        let merge_lbl = if !in_tail {
            Some(self.a.new_label())
        } else {
            None
        };

        self.a.and_imm(Reg::R1, Reg::R0, TAG_MASK);
        self.a.br_ne_imm(Reg::R1, TAG_HEAP as i64, err_type_lbl);
        self.a.sub_imm(Reg::R1, Reg::R0, TAG_HEAP as i64);
        self.a.load_mem(Reg::R2, Reg::R1, 0);
        self.a.br_ne_imm(Reg::R2, HEAP_LIST as i64, err_type_lbl);
        self.a
            .load_mem(Reg::R2, Reg::R1, offset_of!(ListObj, head) as i32);
        self.a.br_eq_imm(Reg::R2, 0, nil_lbl);
        self.a.jmp(cons_lbl);

        self.a.bind_label(err_type_lbl);
        self.emit_type_error(2);

        let mut merged = false;
        self.a.bind_label(nil_lbl);
        if self.emit_node(nil_id, in_tail) {
            self.flush_steps();
            if let Some(mb) = merge_lbl {
                self.a.jmp(mb);
                merged = true;
            } else {
                self.a.emit_ret();
            }
        }

        self.a.bind_label(cons_lbl);
        if self.emit_node(cons_id, in_tail) {
            self.flush_steps();
            if let Some(mb) = merge_lbl {
                self.a.jmp(mb);
                merged = true;
            } else {
                self.a.emit_ret();
            }
        }

        if let (Some(mb), true) = (merge_lbl, merged) {
            self.a.bind_label(mb);
            true
        } else {
            false
        }
    }

    /// Emits `Apply` when `f_val` is in `R0` and `a_val` is in `R1`.
    fn emit_apply_r0_r1(&mut self, in_tail: bool) -> bool {
        let slow_lbl = self.a.new_label();
        let merge_lbl = if !in_tail {
            Some(self.a.new_label())
        } else {
            None
        };

        self.a.and_imm(Reg::R2, Reg::R0, TAG_MASK);
        self.a.br_ne_imm(Reg::R2, TAG_CLOSURE as i64, slow_lbl);

        // Fast path: ClosureObj
        self.a.sub_imm(Reg::R2, Reg::R0, TAG_CLOSURE as i64); // R2 = obj_ptr
        self.a.load_mem(Reg::R3, Reg::R2, 0); // R3 = code_ptr
        self.a
            .add_imm(Reg::R2, Reg::R2, CLOSURE_HEADER_SIZE as i64); // R2 = env_ptr
        // R1 = a_val, R2 = env_ptr, R3 = code_ptr
        if in_tail {
            self.a.emit_tail_jit_closure(Reg::R3, Reg::R2, Reg::R1);
        } else {
            self.a.emit_call_jit_closure(Reg::R3, Reg::R2, Reg::R1);
            self.a.jmp(merge_lbl.unwrap());
        }

        // Slow path: rt_apply_slow(ctx, f_val, a_val)
        self.a.bind_label(slow_lbl);
        self.a.emit_call_rt3_regs(
            RtHelper::ApplySlow as usize,
            Reg::Ctx,
            Reg::R0,
            Reg::R1,
        );
        if in_tail {
            self.a.emit_ret();
            false
        } else {
            let mb = merge_lbl.unwrap();
            self.a.bind_label(mb);
            self.emit_err_check_r0();
            true
        }
    }

    /// Emits `Force` when `d_val` is in `R0`.
    fn emit_force_r0(&mut self, in_tail: bool) -> bool {
        let slow_lbl = self.a.new_label();
        let merge_lbl = if !in_tail {
            Some(self.a.new_label())
        } else {
            None
        };

        self.a.and_imm(Reg::R2, Reg::R0, TAG_MASK);
        self.a.br_ne_imm(Reg::R2, TAG_DELAY as i64, slow_lbl);

        self.a.sub_imm(Reg::R2, Reg::R0, TAG_DELAY as i64); // R2 = obj_ptr
        self.a.load_mem(Reg::R3, Reg::R2, 0); // R3 = code_ptr
        self.a
            .add_imm(Reg::R2, Reg::R2, CLOSURE_HEADER_SIZE as i64); // R2 = env_ptr
        if in_tail {
            self.a.emit_tail_jit_delay(Reg::R3, Reg::R2);
        } else {
            self.a.emit_call_jit_delay(Reg::R3, Reg::R2);
            self.a.jmp(merge_lbl.unwrap());
        }

        self.a.bind_label(slow_lbl);
        self.a
            .emit_call_rt2_reg(RtHelper::ForceSlow as usize, Reg::Ctx, Reg::R0);
        if in_tail {
            self.a.emit_ret();
            false
        } else {
            let mb = merge_lbl.unwrap();
            self.a.bind_label(mb);
            self.emit_err_check_r0();
            true
        }
    }

    fn emit_saturated_builtin(&mut self, b: Builtin, args: &[NodeId]) -> bool {
        let saved_slot = self.next_slot;
        let mut arg_slots = SmallBuf::<u32, 8>::new();
        for &arg_id in args {
            if !self.emit_node(arg_id, false) {
                self.next_slot = saved_slot;
                return false;
            }
            let s = self.alloc_slot();
            self.a.store_slot(s, Reg::R0);
            arg_slots.push(s);
        }

        let (b_cpu, b_mem) = cost::builtin_cost(b);
        let steps = (b.force_count() as i64) * 2 + (b.arity() as i64) * 2 + 1;
        let total_steps = self.take_steps() + steps;
        if self.track_budget {
            self.emit_charge_budget(
                total_steps * cost::STEP_CPU + b_cpu,
                total_steps * cost::STEP_MEM + b_mem,
            );
        }

        match b {
            Builtin::AddInteger | Builtin::SubtractInteger | Builtin::MultiplyInteger => {
                self.a.load_slot(Reg::R0, arg_slots[0]);
                self.a.load_slot(Reg::R1, arg_slots[1]);
                let slow_lbl = self.a.new_label();
                let merge_lbl = self.a.new_label();

                self.a.or_reg(Reg::R2, Reg::R0, Reg::R1);
                self.a.br_if_odd(Reg::R2, slow_lbl);
                match b {
                    Builtin::AddInteger => self.a.adds_or_br_ovf(Reg::R0, Reg::R0, Reg::R1, slow_lbl),
                    Builtin::SubtractInteger => {
                        self.a.subs_or_br_ovf(Reg::R0, Reg::R0, Reg::R1, slow_lbl)
                    }
                    Builtin::MultiplyInteger => {
                        self.a.mul_fixnum_or_br_ovf(Reg::R0, Reg::R0, Reg::R1, slow_lbl)
                    }
                    _ => unreachable!(),
                }
                self.a.jmp(merge_lbl);

                self.a.bind_label(slow_lbl);
                self.a.emit_call_builtin2_slots(
                    RtHelper::Builtin2 as usize,
                    b.builtin_id() as i64,
                    arg_slots[0],
                    arg_slots[1],
                );
                self.emit_err_check_r0();

                self.a.bind_label(merge_lbl);
            }
            Builtin::EqualsInteger | Builtin::LessThanInteger | Builtin::LessThanEqualsInteger => {
                self.a.load_slot(Reg::R0, arg_slots[0]);
                self.a.load_slot(Reg::R1, arg_slots[1]);
                let slow_lbl = self.a.new_label();
                let merge_lbl = self.a.new_label();

                self.a.or_reg(Reg::R2, Reg::R0, Reg::R1);
                self.a.br_if_odd(Reg::R2, slow_lbl);
                let cc = match b {
                    Builtin::EqualsInteger => CmpKind::Eq,
                    Builtin::LessThanInteger => CmpKind::Lt,
                    Builtin::LessThanEqualsInteger => CmpKind::Le,
                    _ => unreachable!(),
                };
                self.a.cmp_fixnum_encode_bool(Reg::R0, Reg::R0, Reg::R1, cc);
                self.a.jmp(merge_lbl);

                self.a.bind_label(slow_lbl);
                self.a.emit_call_builtin2_slots(
                    RtHelper::Builtin2 as usize,
                    b.builtin_id() as i64,
                    arg_slots[0],
                    arg_slots[1],
                );
                self.emit_err_check_r0();

                self.a.bind_label(merge_lbl);
            }
            _ => {
                let bid = b.builtin_id() as i64;
                match arg_slots.len() {
                    1 => {
                        self.a.emit_call_builtin1_slot(
                            RtHelper::Builtin1 as usize,
                            bid,
                            arg_slots[0],
                        );
                    }
                    2 => {
                        self.a.emit_call_builtin2_slots(
                            RtHelper::Builtin2 as usize,
                            bid,
                            arg_slots[0],
                            arg_slots[1],
                        );
                    }
                    3 => {
                        self.a.emit_call_builtin3_slots(
                            RtHelper::Builtin3 as usize,
                            bid,
                            arg_slots[0],
                            arg_slots[1],
                            arg_slots[2],
                        );
                    }
                    4 => {
                        self.a.emit_call_builtin4_slots(
                            RtHelper::Builtin4 as usize,
                            bid,
                            arg_slots[0],
                            arg_slots[1],
                            arg_slots[2],
                            arg_slots[3],
                        );
                    }
                    6 => {
                        self.a.emit_call_builtin6_slots(
                            RtHelper::Builtin6 as usize,
                            bid,
                            [
                                arg_slots[0],
                                arg_slots[1],
                                arg_slots[2],
                                arg_slots[3],
                                arg_slots[4],
                                arg_slots[5],
                            ],
                        );
                    }
                    n => unreachable!("unexpected builtin arity {n}"),
                }
                self.emit_err_check_r0();
            }
        }

        self.next_slot = saved_slot;
        true
    }

    fn emit_case(&mut self, scrutinee: NodeId, start: u32, len: u32, in_tail: bool) -> bool {
        if !self.emit_node(scrutinee, false) {
            return false;
        }
        self.add_steps(1);
        self.flush_steps();

        let n_branches = len as usize;
        let saved_slot = self.next_slot;
        let obj_slot = self.alloc_slot();
        let len_slot = self.alloc_slot();

        let coerce_lbl = self.a.new_label();
        let dispatch_lbl = self.a.new_label();

        self.a.and_imm(Reg::R1, Reg::R0, TAG_MASK);
        self.a.br_ne_imm(Reg::R1, TAG_HEAP as i64, coerce_lbl);
        self.a.sub_imm(Reg::R1, Reg::R0, TAG_HEAP as i64);
        self.a.load_mem(Reg::R2, Reg::R1, 0);
        self.a.br_ne_imm(Reg::R2, HEAP_CONSTR as i64, coerce_lbl);
        self.a.store_slot(obj_slot, Reg::R1);
        self.a.jmp(dispatch_lbl);

        self.a.bind_label(coerce_lbl);
        self.a.emit_call_rt3_reg_imm(
            RtHelper::CaseCoerce as usize,
            Reg::Ctx,
            Reg::R0,
            n_branches as i64,
        );
        self.emit_err_check_r0();
        self.a.sub_imm(Reg::R1, Reg::R0, TAG_HEAP as i64);
        self.a.store_slot(obj_slot, Reg::R1);

        self.a.bind_label(dispatch_lbl);
        if n_branches == 0 {
            self.emit_type_error(4);
            self.next_slot = saved_slot;
            return false;
        }

        self.a.load_slot(Reg::R1, obj_slot);
        self.a.load_mem(Reg::R2, Reg::R1, 16); // fields_len
        self.a.store_slot(len_slot, Reg::R2);
        self.a.load_mem(Reg::R0, Reg::R1, 8); // ctor_tag

        let merge_lbl = if !in_tail {
            Some(self.a.new_label())
        } else {
            None
        };
        let mut branch_lbls = SmallBuf::<Label, 8>::new();
        for i in 0..n_branches {
            let bl = self.a.new_label();
            self.a.br_eq_imm(Reg::R0, i as i64, bl);
            branch_lbls.push(bl);
        }
        self.emit_type_error(4);

        let mut any_merged = false;
        for (i, &bl) in branch_lbls.iter().enumerate() {
            self.a.bind_label(bl);
            let br_id = self.ast.children[start as usize + i];
            let k = count_leading_lams_ast(self.ast, br_id);

            if k > 0 {
                let direct_lbl = self.a.new_label();
                let fallback_lbl = self.a.new_label();
                self.a.load_slot(Reg::R2, len_slot);
                self.a.br_eq_imm(Reg::R2, k as i64, direct_lbl);
                self.a.jmp(fallback_lbl);

                // Direct uncurried path (`fields_len == k`)
                self.a.bind_label(direct_lbl);
                let direct_saved = self.next_slot;
                self.add_steps((2 * k) as i64);
                let mut cur = br_id;
                self.a.load_slot(Reg::R1, obj_slot);
                for j in 0..k {
                    let s = self.alloc_slot();
                    self.a
                        .load_mem(Reg::R0, Reg::R1, (CONSTR_HEADER_SIZE + j * 8) as i32);
                    self.a.store_slot(s, Reg::R0);
                    self.bindings.push(VarLoc::Slot(s));
                    match self.ast.nodes[cur as usize] {
                        FlatNode::Lam(b) => cur = b,
                        _ => unreachable!(),
                    }
                }
                if self.emit_node(cur, in_tail) {
                    self.flush_steps();
                    if let Some(mb) = merge_lbl {
                        self.a.jmp(mb);
                        any_merged = true;
                    } else {
                        self.a.emit_ret();
                    }
                }
                for _ in 0..k {
                    self.bindings.pop();
                }
                self.next_slot = direct_saved;

                // Fallback path (`fields_len != k`)
                self.a.bind_label(fallback_lbl);
                let fb_saved = self.next_slot;
                if self.emit_case_fallback_loop(br_id, obj_slot, len_slot, in_tail, merge_lbl) {
                    any_merged = true;
                }
                self.next_slot = fb_saved;
            } else {
                let fb_saved = self.next_slot;
                if self.emit_case_fallback_loop(br_id, obj_slot, len_slot, in_tail, merge_lbl) {
                    any_merged = true;
                }
                self.next_slot = fb_saved;
            }
        }

        self.next_slot = saved_slot;
        if let (Some(mb), true) = (merge_lbl, any_merged) {
            self.a.bind_label(mb);
            true
        } else {
            false
        }
    }

    fn emit_case_fallback_loop(
        &mut self,
        br_id: NodeId,
        obj_slot: u32,
        len_slot: u32,
        in_tail: bool,
        merge_lbl: Option<Label>,
    ) -> bool {
        if !self.emit_node(br_id, false) {
            return false;
        }
        self.flush_steps();

        let cur_fn_slot = self.alloc_slot();
        let idx_slot = self.alloc_slot();
        self.a.store_slot(cur_fn_slot, Reg::R0);
        self.a.mov_imm(Reg::R1, 0);
        self.a.store_slot(idx_slot, Reg::R1);

        let zero_lbl = self.a.new_label();
        let loop_head = self.a.new_label();

        self.a.load_slot(Reg::R2, len_slot);
        self.a.br_eq_imm(Reg::R2, 0, zero_lbl);
        self.a.jmp(loop_head);

        let mut merged = false;
        self.a.bind_label(zero_lbl);
        self.a.load_slot(Reg::R0, cur_fn_slot);
        if in_tail {
            self.a.emit_ret();
        } else if let Some(mb) = merge_lbl {
            self.a.jmp(mb);
            merged = true;
        }

        self.a.bind_label(loop_head);
        if self.track_budget {
            self.emit_charge_budget(cost::STEP_CPU, cost::STEP_MEM);
        }
        // Load arg = *(obj_ptr + CONSTR_HEADER_SIZE + idx * 8)
        self.a.load_slot(Reg::R2, idx_slot);
        self.a.load_slot(Reg::R3, obj_slot);
        self.a
            .load_mem_scaled8(Reg::R1, Reg::R3, Reg::R2, CONSTR_HEADER_SIZE as i32);

        // next_idx = idx + 1; store back to idx_slot
        self.a.add_imm(Reg::R2, Reg::R2, 1);
        self.a.store_slot(idx_slot, Reg::R2);

        // Load cur_fn into R0
        self.a.load_slot(Reg::R0, cur_fn_slot);
        if in_tail {
            let tail_lbl = self.a.new_label();
            let step_lbl = self.a.new_label();
            self.a.load_slot(Reg::R3, len_slot);
            self.a.br_eq_reg(Reg::R2, Reg::R3, tail_lbl);
            self.a.jmp(step_lbl);

            self.a.bind_label(tail_lbl);
            self.emit_apply_r0_r1(true);

            self.a.bind_label(step_lbl);
            if self.emit_apply_r0_r1(false) {
                self.a.store_slot(cur_fn_slot, Reg::R0);
                self.a.jmp(loop_head);
            }
        } else if self.emit_apply_r0_r1(false) {
            self.a.store_slot(cur_fn_slot, Reg::R0);
            self.a.load_slot(Reg::R2, idx_slot);
            self.a.load_slot(Reg::R3, len_slot);
            let mb = merge_lbl.unwrap();
            self.a.br_eq_reg(Reg::R2, Reg::R3, mb);
            self.a.jmp(loop_head);
            merged = true;
        }

        merged
    }
}

struct SmallBuf<T: Copy, const N: usize> {
    inline: [std::mem::MaybeUninit<T>; N],
    len: usize,
    heap: Vec<T>,
}

impl<T: Copy, const N: usize> SmallBuf<T, N> {
    #[inline]
    fn new() -> Self {
        Self {
            inline: unsafe { std::mem::MaybeUninit::<[std::mem::MaybeUninit<T>; N]>::uninit().assume_init() },
            len: 0,
            heap: Vec::new(),
        }
    }

    #[inline]
    fn push(&mut self, val: T) {
        if self.heap.is_empty() {
            if self.len < N {
                self.inline[self.len].write(val);
                self.len += 1;
                return;
            }
            self.heap.reserve(N * 2);
            let slice =
                unsafe { std::slice::from_raw_parts(self.inline.as_ptr() as *const T, N) };
            self.heap.extend_from_slice(slice);
        }
        self.heap.push(val);
    }
}

impl<T: Copy, const N: usize> std::ops::Deref for SmallBuf<T, N> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        if self.heap.is_empty() {
            unsafe { std::slice::from_raw_parts(self.inline.as_ptr() as *const T, self.len) }
        } else {
            &self.heap
        }
    }
}

impl<T: Copy, const N: usize> std::ops::DerefMut for SmallBuf<T, N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        if self.heap.is_empty() {
            unsafe { std::slice::from_raw_parts_mut(self.inline.as_mut_ptr() as *mut T, self.len) }
        } else {
            &mut self.heap
        }
    }
}

fn peel_apply_spine_ast(ast: &FlatAst, mut id: NodeId) -> (NodeId, SmallBuf<NodeId, 8>) {
    let mut args = SmallBuf::<NodeId, 8>::new();
    while let FlatNode::Apply(f, a) = ast.nodes[id as usize] {
        args.push(a);
        id = f;
    }
    args.reverse();
    (id, args)
}

fn count_leading_lams_ast(ast: &FlatAst, mut id: NodeId) -> usize {
    let mut count = 0;
    while let FlatNode::Lam(b) = ast.nodes[id as usize] {
        count += 1;
        id = b;
    }
    count
}

fn peel_builtin_from_spine(ast: &FlatAst, head: NodeId, n_args: usize) -> Option<Builtin> {
    let mut forces = 0u8;
    let mut cur = head;
    while let FlatNode::Force(inner) = ast.nodes[cur as usize] {
        forces = forces.saturating_add(1);
        cur = inner;
    }
    if let FlatNode::Builtin(b) = ast.nodes[cur as usize]
        && forces == b.force_count()
        && n_args <= b.arity() as usize
    {
        Some(b)
    } else {
        None
    }
}

fn peel_builtin_apply_ast(ast: &FlatAst, id: NodeId) -> Option<(Builtin, SmallBuf<NodeId, 8>)> {
    let (head, args) = peel_apply_spine_ast(ast, id);
    peel_builtin_from_spine(ast, head, args.len()).map(|b| (b, args))
}

#[derive(Clone, Copy)]
enum Reg {
    R0,
    R1,
    R2,
    R3,
    Ctx,
    Env,
    Arg2,
}

#[derive(Clone, Copy)]
enum CmpKind {
    Eq,
    Lt,
    Le,
}

#[derive(Clone, Copy)]
struct Label(usize);

// =========================================================================
// AArch64 Native Macro-Assembler
// =========================================================================
#[cfg(target_arch = "aarch64")]
mod backend {
    use super::*;

    #[derive(Clone, Copy)]
    pub(super) struct PatchPoint(usize);

    #[derive(Clone, Copy)]
    enum FixupKind {
        B,
        BCond(u32),
        Cbz(u32),
    }

    struct Fixup {
        offset: usize,
        label: usize,
        kind: FixupKind,
    }

    const X0: u32 = 0;
    const X1: u32 = 1;
    const X2: u32 = 2;
    const X3: u32 = 3;
    const X4: u32 = 4;
    const X5: u32 = 5;
    const X6: u32 = 6;
    const X7: u32 = 7;
    const X9: u32 = 9;
    const X10: u32 = 10;
    const X11: u32 = 11;
    const X12: u32 = 12;
    const X16: u32 = 16;
    const X19: u32 = 19;
    const X20: u32 = 20;
    const X21: u32 = 21;
    const XZR_SP: u32 = 31;

    const COND_EQ: u32 = 0x0;
    const COND_NE: u32 = 0x1;
    const COND_VS: u32 = 0x6;
    const COND_LT: u32 = 0xB;
    const COND_LE: u32 = 0xD;

    #[inline]
    fn hw(r: Reg) -> u32 {
        match r {
            Reg::R0 => X0,
            Reg::R1 => X1,
            Reg::R2 => X2,
            Reg::R3 => X3,
            Reg::Ctx => X19,
            Reg::Env => X20,
            Reg::Arg2 => X2,
        }
    }

    pub(super) struct MacroAsm {
        code: Vec<u8>,
        labels: Vec<Option<usize>>,
        fixups: Vec<Fixup>,
    }

    impl MacroAsm {
        pub(super) fn new() -> Self {
            Self {
                code: Vec::with_capacity(2048),
                labels: Vec::with_capacity(64),
                fixups: Vec::with_capacity(64),
            }
        }

        pub(super) fn clear(&mut self) {
            self.code.clear();
            self.labels.clear();
            self.fixups.clear();
        }

        pub(super) fn len(&self) -> usize {
            self.code.len()
        }

        #[inline]
        fn emit32(&mut self, insn: u32) {
            self.code.extend_from_slice(&insn.to_le_bytes());
        }

        pub(super) fn emit_nop(&mut self) {
            self.emit32(0xD503_201F);
        }

        pub(super) fn new_label(&mut self) -> Label {
            let id = self.labels.len();
            self.labels.push(None);
            Label(id)
        }

        pub(super) fn bind_label(&mut self, lbl: Label) {
            self.labels[lbl.0] = Some(self.code.len());
        }

        pub(super) fn emit_prologue(&mut self) -> PatchPoint {
            // stp x29, x30, [sp, #-32]!
            self.emit32(0xA9BE_7BFD);
            // stp x19, x20, [sp, #16]
            self.emit32(0xA901_53F3);
            // mov x29, sp  (add x29, sp, #0)
            self.emit32(0x9100_03FD);
            let pp = PatchPoint(self.code.len());
            // Reserve 3 instructions for frame sub sp: movz x9, #lo; movk x9, #hi, lsl #16; sub sp, sp, x9
            self.emit_nop();
            self.emit_nop();
            self.emit_nop();
            // mov x19, x0; mov x20, x1
            self.mov_hw(X19, X0);
            self.mov_hw(X20, X1);
            pp
        }

        pub(super) fn patch_prologue(&mut self, pp: PatchPoint, frame_bytes: u32) {
            if frame_bytes == 0 {
                return;
            }
            let off = pp.0;
            if frame_bytes <= 4095 {
                // sub sp, sp, #frame_bytes
                let sub_imm = 0xD100_0000 | ((frame_bytes & 0xFFF) << 10) | (XZR_SP << 5) | XZR_SP;
                self.code[off..off + 4].copy_from_slice(&sub_imm.to_le_bytes());
            } else {
                let lo = frame_bytes & 0xFFFF;
                let hi = (frame_bytes >> 16) & 0xFFFF;
                let insn0 = 0xD280_0000 | (lo << 5) | X9;
                let insn1 = 0xF2A0_0000 | (hi << 5) | X9;
                // sub sp, sp, x9 (extended register LSL #0, UXTX option=011)
                let insn2: u32 = 0xCB29_63FF;
                self.code[off..off + 4].copy_from_slice(&insn0.to_le_bytes());
                self.code[off + 4..off + 8].copy_from_slice(&insn1.to_le_bytes());
                self.code[off + 8..off + 12].copy_from_slice(&insn2.to_le_bytes());
            }
        }

        fn emit_epilogue_only(&mut self) {
            // mov sp, x29 (add sp, x29, #0)
            self.emit32(0x9100_03BF);
            // ldp x19, x20, [sp, #16]
            self.emit32(0xA941_53F3);
            // ldp x29, x30, [sp], #32
            self.emit32(0xA8C2_7BFD);
        }

        pub(super) fn emit_ret(&mut self) {
            self.emit_epilogue_only();
            self.emit32(0xD65F_03C0);
        }

        fn mov_hw(&mut self, dst: u32, src: u32) {
            if dst != src {
                self.emit32(0xAA00_03E0 | (src << 16) | dst);
            }
        }

        pub(super) fn mov(&mut self, dst: Reg, src: Reg) {
            self.mov_hw(hw(dst), hw(src));
        }

        fn mov_imm_hw(&mut self, dst: u32, val: i64) {
            let u = val as u64;
            if val >= -65536 && val < 0 {
                let inv = (!u) & 0xFFFF;
                self.emit32(0x9280_0000 | ((inv as u32) << 5) | dst);
                return;
            }
            if u <= 0xFFFF {
                self.emit32(0xD280_0000 | ((u as u32) << 5) | dst);
                return;
            }
            let mut first = true;
            for hw_shift in 0..4u32 {
                let part = ((u >> (hw_shift * 16)) & 0xFFFF) as u32;
                if part != 0 {
                    if first {
                        self.emit32(0xD280_0000 | (hw_shift << 21) | (part << 5) | dst);
                        first = false;
                    } else {
                        self.emit32(0xF280_0000 | (hw_shift << 21) | (part << 5) | dst);
                    }
                }
            }
        }

        pub(super) fn mov_imm(&mut self, dst: Reg, val: i64) {
            self.mov_imm_hw(hw(dst), val);
        }

        fn ldr_hw(&mut self, dst: u32, base: u32, off: i32) {
            if off >= 0 && (off % 8 == 0) && (off / 8) <= 4095 {
                let imm12 = (off / 8) as u32;
                self.emit32(0xF940_0000 | (imm12 << 10) | (base << 5) | dst);
            } else if (-256..=255).contains(&off) {
                let simm9 = (off as u32) & 0x1FF;
                self.emit32(0xF840_0000 | (simm9 << 12) | (base << 5) | dst);
            } else {
                self.mov_imm_hw(X12, off as i64);
                self.emit32(0xF860_6800 | (X12 << 16) | (base << 5) | dst);
            }
        }

        fn str_hw(&mut self, base: u32, off: i32, src: u32) {
            if off >= 0 && (off % 8 == 0) && (off / 8) <= 4095 {
                let imm12 = (off / 8) as u32;
                self.emit32(0xF900_0000 | (imm12 << 10) | (base << 5) | src);
            } else if (-256..=255).contains(&off) {
                let simm9 = (off as u32) & 0x1FF;
                self.emit32(0xF800_0000 | (simm9 << 12) | (base << 5) | src);
            } else {
                self.mov_imm_hw(X12, off as i64);
                self.emit32(0xF820_6800 | (X12 << 16) | (base << 5) | src);
            }
        }

        pub(super) fn load_slot(&mut self, dst: Reg, slot: u32) {
            self.ldr_hw(hw(dst), XZR_SP, (slot * 8) as i32);
        }

        pub(super) fn store_slot(&mut self, slot: u32, src: Reg) {
            self.str_hw(XZR_SP, (slot * 8) as i32, hw(src));
        }

        pub(super) fn load_mem(&mut self, dst: Reg, base: Reg, off: i32) {
            self.ldr_hw(hw(dst), hw(base), off);
        }

        pub(super) fn store_mem(&mut self, base: Reg, off: i32, src: Reg) {
            self.str_hw(hw(base), off, hw(src));
        }

        pub(super) fn load_mem_scaled8(&mut self, dst: Reg, base: Reg, idx: Reg, disp: i32) {
            self.add_imm_hw(X11, hw(base), disp as i64);
            self.emit32(0xF860_7800 | (hw(idx) << 16) | (X11 << 5) | hw(dst));
        }

        fn add_imm_hw(&mut self, dst: u32, src: u32, imm: i64) {
            if imm == 0 {
                if src == XZR_SP || dst == XZR_SP {
                    self.emit32(0x9100_0000 | (src << 5) | dst);
                } else {
                    self.mov_hw(dst, src);
                }
            } else if imm > 0 && imm <= 4095 {
                self.emit32(0x9100_0000 | ((imm as u32) << 10) | (src << 5) | dst);
            } else if imm < 0 && -imm <= 4095 {
                self.emit32(0xD100_0000 | (((-imm) as u32) << 10) | (src << 5) | dst);
            } else {
                self.mov_imm_hw(X12, imm);
                self.emit32(0x8B00_0000 | (X12 << 16) | (src << 5) | dst);
            }
        }

        pub(super) fn add_imm(&mut self, dst: Reg, src: Reg, imm: i64) {
            self.add_imm_hw(hw(dst), hw(src), imm);
        }

        pub(super) fn sub_imm(&mut self, dst: Reg, src: Reg, imm: i64) {
            self.add_imm_hw(hw(dst), hw(src), -imm);
        }

        fn sub_pos_imm_hw(&mut self, dst: u32, src: u32, imm: i64) {
            if imm <= 0 {
                self.add_imm_hw(dst, src, -imm);
            } else if imm <= 4095 {
                self.emit32(0xD100_0000 | ((imm as u32) << 10) | (src << 5) | dst);
            } else {
                self.mov_imm_hw(X12, imm);
                self.emit32(0xCB00_0000 | (X12 << 16) | (src << 5) | dst);
            }
        }

        pub(super) fn and_imm(&mut self, dst: Reg, src: Reg, imm: u64) {
            match imm {
                1 => self.emit32(0x9240_0000 | (hw(src) << 5) | hw(dst)),
                7 => self.emit32(0x9240_0800 | (hw(src) << 5) | hw(dst)),
                _ => {
                    self.mov_imm_hw(X12, imm as i64);
                    self.emit32(0x8A00_0000 | (X12 << 16) | (hw(src) << 5) | hw(dst));
                }
            }
        }

        pub(super) fn or_reg(&mut self, dst: Reg, a: Reg, b: Reg) {
            self.emit32(0xAA00_0000 | (hw(b) << 16) | (hw(a) << 5) | hw(dst));
        }

        pub(super) fn adds_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            self.emit32(0xAB00_0000 | (hw(b) << 16) | (hw(a) << 5) | hw(dst));
            self.emit_b_cond(COND_VS, slow);
        }

        pub(super) fn subs_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            self.emit32(0xEB00_0000 | (hw(b) << 16) | (hw(a) << 5) | hw(dst));
            self.emit_b_cond(COND_VS, slow);
        }

        pub(super) fn mul_fixnum_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            // x9 = a >> 1 (signed unshifted)
            self.emit32(0x9341_FC00 | (hw(a) << 5) | X9);
            // x10 = smulh(x9, b)
            self.emit32(0x9B40_7C00 | (hw(b) << 16) | (X9 << 5) | X10);
            // dst = mul(x9, b)
            self.emit32(0x9B00_7C00 | (hw(b) << 16) | (X9 << 5) | hw(dst));
            // x11 = dst >> 63
            self.emit32(0x937F_FC00 | (hw(dst) << 5) | X11);
            // cmp x10, x11 -> subs xzr, x10, x11
            self.emit32(0xEB00_001F | (X11 << 16) | (X10 << 5));
            self.emit_b_cond(COND_NE, slow);
        }

        pub(super) fn cmp_fixnum_encode_bool(&mut self, dst: Reg, a: Reg, b: Reg, cc: CmpKind) {
            // subs xzr, a, b
            self.emit32(0xEB00_001F | (hw(b) << 16) | (hw(a) << 5));
            let cond = match cc {
                CmpKind::Eq => COND_EQ,
                CmpKind::Lt => COND_LT,
                CmpKind::Le => COND_LE,
            };
            // cset x9, cond -> csinc x9, xzr, xzr, invert(cond)
            self.emit32(0x9A9F_07E0 | ((cond ^ 1) << 12) | X9);
            // lsl x9, x9, #3 -> ubfm x9, x9, #61, #60
            self.emit32(0xD37D_F000 | (X9 << 5) | X9);
            // add dst, x9, #VAL_FALSE
            self.add_imm_hw(hw(dst), X9, VAL_FALSE as i64);
        }

        fn emit_b_cond(&mut self, cond: u32, lbl: Label) {
            self.fixups.push(Fixup {
                offset: self.code.len(),
                label: lbl.0,
                kind: FixupKind::BCond(cond),
            });
            self.emit32(0x5400_0000 | cond);
        }

        pub(super) fn jmp(&mut self, lbl: Label) {
            self.fixups.push(Fixup {
                offset: self.code.len(),
                label: lbl.0,
                kind: FixupKind::B,
            });
            self.emit32(0x1400_0000);
        }

        fn cmp_imm_hw(&mut self, r: u32, imm: i64) {
            if imm >= 0 && imm <= 4095 {
                self.emit32(0xF100_001F | ((imm as u32) << 10) | (r << 5));
            } else if imm < 0 && -imm <= 4095 {
                self.emit32(0xB100_001F | (((-imm) as u32) << 10) | (r << 5));
            } else {
                self.mov_imm_hw(X12, imm);
                self.emit32(0xEB00_001F | (X12 << 16) | (r << 5));
            }
        }

        pub(super) fn br_eq_imm(&mut self, reg: Reg, imm: i64, lbl: Label) {
            if imm == 0 {
                self.fixups.push(Fixup {
                    offset: self.code.len(),
                    label: lbl.0,
                    kind: FixupKind::Cbz(hw(reg)),
                });
                self.emit32(0xB400_0000 | hw(reg));
            } else {
                self.cmp_imm_hw(hw(reg), imm);
                self.emit_b_cond(COND_EQ, lbl);
            }
        }

        pub(super) fn br_ne_imm(&mut self, reg: Reg, imm: i64, lbl: Label) {
            self.cmp_imm_hw(hw(reg), imm);
            self.emit_b_cond(COND_NE, lbl);
        }

        pub(super) fn br_eq_reg(&mut self, a: Reg, b: Reg, lbl: Label) {
            self.emit32(0xEB00_001F | (hw(b) << 16) | (hw(a) << 5));
            self.emit_b_cond(COND_EQ, lbl);
        }

        pub(super) fn br_if_odd(&mut self, reg: Reg, lbl: Label) {
            // ands xzr, reg, #1 (N=1, immr=0, imms=0 -> 0xF240_001F)
            self.emit32(0xF240_001F | (hw(reg) << 5));
            self.emit_b_cond(COND_NE, lbl);
        }

        pub(super) fn emit_charge_budget(&mut self, cpu: i64, mem: i64, oob: Label) {
            self.ldr_hw(X9, X19, CTX_OFF_CPU_BUDGET);
            self.sub_pos_imm_hw(X9, X9, cpu);
            self.str_hw(X19, CTX_OFF_CPU_BUDGET, X9);

            self.ldr_hw(X10, X19, CTX_OFF_MEM_BUDGET);
            self.sub_pos_imm_hw(X10, X10, mem);
            self.str_hw(X19, CTX_OFF_MEM_BUDGET, X10);

            // orr x11, x9, x10; cmp x11, #0; b.lt oob
            self.emit32(0xAA00_0000 | (X10 << 16) | (X9 << 5) | X11);
            self.cmp_imm_hw(X11, 0);
            self.emit_b_cond(COND_LT, oob);
        }

        pub(super) fn emit_bump_alloc(&mut self, bytes: usize) {
            let aligned = ((bytes + 7) & !7) as i64;
            let slow_lbl = self.new_label();
            let done_lbl = self.new_label();

            self.ldr_hw(X0, X19, CTX_OFF_BUMP_PTR);
            self.ldr_hw(X10, X19, CTX_OFF_BUMP_END);
            self.add_imm_hw(X9, X0, aligned);
            // cmp x9, x10 -> subs xzr, x9, x10; b.hi slow (HI = cond 0x8)
            self.emit32(0xEB00_001F | (X10 << 16) | (X9 << 5));
            self.emit_b_cond(0x8, slow_lbl);
            self.str_hw(X19, CTX_OFF_BUMP_PTR, X9);
            self.jmp(done_lbl);

            self.bind_label(slow_lbl);
            self.emit_call_rt2_imm(RtHelper::AllocSlow as usize, Reg::Ctx, aligned);

            self.bind_label(done_lbl);
        }

        fn call_abs_hw(&mut self, addr: usize) {
            self.mov_imm_hw(X16, addr as i64);
            self.emit32(0xD63F_0200); // blr x16
        }

        #[inline]
        fn call_rt_slot_hw(&mut self, slot: usize) {
            self.ldr_hw(X16, X19, CTX_OFF_RT_HELPERS + (slot as i32) * 8);
            self.emit32(0xD63F_0200); // blr x16
        }

        pub(super) fn emit_call_rt1(&mut self, slot: usize, ctx: Reg) {
            self.mov_hw(X0, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt2_imm(&mut self, slot: usize, ctx: Reg, imm: i64) {
            self.mov_hw(X0, hw(ctx));
            self.mov_imm_hw(X1, imm);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt2_reg(&mut self, slot: usize, ctx: Reg, r1: Reg) {
            self.mov_hw(X1, hw(r1));
            self.mov_hw(X0, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt3_regs(&mut self, slot: usize, ctx: Reg, r1: Reg, r2: Reg) {
            self.mov_hw(X2, hw(r2));
            self.mov_hw(X1, hw(r1));
            self.mov_hw(X0, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt3_reg_imm(&mut self, slot: usize, ctx: Reg, r1: Reg, imm2: i64) {
            self.mov_hw(X1, hw(r1));
            self.mov_hw(X0, hw(ctx));
            self.mov_imm_hw(X2, imm2);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin1_slot(&mut self, slot: usize, bid: i64, s0: u32) {
            self.mov_hw(X0, X19);
            self.mov_imm_hw(X1, bid);
            self.ldr_hw(X2, XZR_SP, (s0 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin2_slots(&mut self, slot: usize, bid: i64, s0: u32, s1: u32) {
            self.mov_hw(X0, X19);
            self.mov_imm_hw(X1, bid);
            self.ldr_hw(X2, XZR_SP, (s0 * 8) as i32);
            self.ldr_hw(X3, XZR_SP, (s1 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin3_slots(
            &mut self,
            slot: usize,
            bid: i64,
            s0: u32,
            s1: u32,
            s2: u32,
        ) {
            self.mov_hw(X0, X19);
            self.mov_imm_hw(X1, bid);
            self.ldr_hw(X2, XZR_SP, (s0 * 8) as i32);
            self.ldr_hw(X3, XZR_SP, (s1 * 8) as i32);
            self.ldr_hw(X4, XZR_SP, (s2 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin4_slots(
            &mut self,
            slot: usize,
            bid: i64,
            s0: u32,
            s1: u32,
            s2: u32,
            s3: u32,
        ) {
            self.mov_hw(X0, X19);
            self.mov_imm_hw(X1, bid);
            self.ldr_hw(X2, XZR_SP, (s0 * 8) as i32);
            self.ldr_hw(X3, XZR_SP, (s1 * 8) as i32);
            self.ldr_hw(X4, XZR_SP, (s2 * 8) as i32);
            self.ldr_hw(X5, XZR_SP, (s3 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin6_slots(&mut self, slot: usize, bid: i64, s: [u32; 6]) {
            self.mov_hw(X0, X19);
            self.mov_imm_hw(X1, bid);
            self.ldr_hw(X2, XZR_SP, (s[0] * 8) as i32);
            self.ldr_hw(X3, XZR_SP, (s[1] * 8) as i32);
            self.ldr_hw(X4, XZR_SP, (s[2] * 8) as i32);
            self.ldr_hw(X5, XZR_SP, (s[3] * 8) as i32);
            self.ldr_hw(X6, XZR_SP, (s[4] * 8) as i32);
            self.ldr_hw(X7, XZR_SP, (s[5] * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_jit_closure(&mut self, code_ptr: Reg, env_ptr: Reg, arg: Reg) {
            self.mov_hw(X16, hw(code_ptr));
            self.mov_hw(X9, hw(env_ptr));
            self.mov_hw(X2, hw(arg));
            self.mov_hw(X1, X9);
            self.mov_hw(X0, X19);
            self.emit32(0xD63F_0200); // blr x16
        }

        pub(super) fn emit_tail_jit_closure(&mut self, code_ptr: Reg, env_ptr: Reg, arg: Reg) {
            self.mov_hw(X16, hw(code_ptr));
            self.mov_hw(X9, hw(env_ptr));
            self.mov_hw(X2, hw(arg));
            self.mov_hw(X1, X9);
            self.mov_hw(X0, X19);
            self.emit_epilogue_only();
            self.emit32(0xD61F_0200); // br x16
        }

        pub(super) fn emit_call_jit_delay(&mut self, code_ptr: Reg, env_ptr: Reg) {
            self.mov_hw(X16, hw(code_ptr));
            self.mov_hw(X1, hw(env_ptr));
            self.mov_hw(X0, X19);
            self.emit32(0xD63F_0200); // blr x16
        }

        pub(super) fn emit_tail_jit_delay(&mut self, code_ptr: Reg, env_ptr: Reg) {
            self.mov_hw(X16, hw(code_ptr));
            self.mov_hw(X1, hw(env_ptr));
            self.mov_hw(X0, X19);
            self.emit_epilogue_only();
            self.emit32(0xD61F_0200); // br x16
        }

        pub(super) fn emit_lazy_stub(&mut self, is_closure: bool) -> usize {
            let start = self.code.len();
            // stp x29, x30, [sp, #-48]!
            self.emit32(0xA9BD_7BFD);
            // mov x29, sp
            self.emit32(0x9100_03FD);
            // stp x19, x20, [sp, #16]
            self.emit32(0xA901_53F3);
            if is_closure {
                // str x21, [sp, #32]
                self.str_hw(XZR_SP, 32, X21);
                self.mov_hw(X21, X2);
            }
            self.mov_hw(X19, X0);
            self.mov_hw(X20, X1);

            // x0 = [ctx + CTX_OFF_LAZY_INNER]
            self.ldr_hw(X0, X19, CTX_OFF_LAZY_INNER);
            // x1 = [env - 8] >> 32 (func node_id)
            self.ldr_hw(X1, X20, -8);
            self.emit32(0xD360_FC00 | (X1 << 5) | X1);
            self.call_abs_hw(rt_baseline_compile as *const () as usize);

            // *(env - 16) = real_fn
            self.str_hw(X20, -16, X0);
            self.mov_hw(X16, X0);
            self.mov_hw(X0, X19);
            self.mov_hw(X1, X20);
            if is_closure {
                self.mov_hw(X2, X21);
                self.ldr_hw(X21, XZR_SP, 32);
            }
            // ldp x19, x20, [sp, #16]
            self.emit32(0xA941_53F3);
            // ldp x29, x30, [sp], #48
            self.emit32(0xA8C3_7BFD);
            // br x16
            self.emit32(0xD61F_0200);
            start
        }

        pub(super) fn finalize_in_place(&mut self) -> &[u8] {
            for fx in &self.fixups {
                let target = self.labels[fx.label].expect("unbound label in arm64 baseline");
                let delta_words = ((target as isize) - (fx.offset as isize)) >> 2;
                let mut insn = u32::from_le_bytes(
                    self.code[fx.offset..fx.offset + 4].try_into().unwrap(),
                );
                match fx.kind {
                    FixupKind::B => {
                        insn = (insn & 0xFC00_0000) | ((delta_words as u32) & 0x03FF_FFFF);
                    }
                    FixupKind::BCond(cond) => {
                        insn = 0x5400_0000 | (((delta_words as u32) & 0x7_FFFF) << 5) | cond;
                    }
                    FixupKind::Cbz(r) => {
                        insn = 0xB400_0000 | (((delta_words as u32) & 0x7_FFFF) << 5) | r;
                    }
                }
                self.code[fx.offset..fx.offset + 4].copy_from_slice(&insn.to_le_bytes());
            }
            &self.code
        }
    }
}

// =========================================================================
// x86_64 Native Macro-Assembler (System V AMD64 ABI)
// =========================================================================
#[cfg(target_arch = "x86_64")]
mod backend {
    use super::*;

    #[derive(Clone, Copy)]
    pub(super) struct PatchPoint(usize);

    struct Fixup {
        offset: usize,
        label: usize,
    }

    const RAX: u8 = 0;
    const RCX: u8 = 1;
    const RDX: u8 = 2;
    const RBX: u8 = 3;
    const RSP: u8 = 4;
    const RBP: u8 = 5;
    const RSI: u8 = 6;
    const RDI: u8 = 7;
    const R8: u8 = 8;
    const R9: u8 = 9;
    const R10: u8 = 10;
    const R11: u8 = 11;
    const R12: u8 = 12;
    const R13: u8 = 13;

    #[inline]
    fn hw(r: Reg) -> u8 {
        match r {
            Reg::R0 => RAX,
            Reg::R1 => RCX,
            Reg::R2 => R8,
            Reg::R3 => R9,
            Reg::Ctx => RBX,
            Reg::Env => R12,
            Reg::Arg2 => RDX,
        }
    }

    pub(super) struct MacroAsm {
        code: Vec<u8>,
        labels: Vec<Option<usize>>,
        fixups: Vec<Fixup>,
    }

    impl MacroAsm {
        pub(super) fn new() -> Self {
            Self {
                code: Vec::with_capacity(2048),
                labels: Vec::with_capacity(64),
                fixups: Vec::with_capacity(64),
            }
        }

        pub(super) fn clear(&mut self) {
            self.code.clear();
            self.labels.clear();
            self.fixups.clear();
        }

        pub(super) fn len(&self) -> usize {
            self.code.len()
        }

        pub(super) fn emit_nop(&mut self) {
            self.code.push(0x90);
        }

        pub(super) fn new_label(&mut self) -> Label {
            let id = self.labels.len();
            self.labels.push(None);
            Label(id)
        }

        pub(super) fn bind_label(&mut self, lbl: Label) {
            self.labels[lbl.0] = Some(self.code.len());
        }

        #[inline]
        fn emit_rex(&mut self, w: bool, reg_field: u8, rm_field: u8) {
            let mut rex = 0x40u8;
            if w {
                rex |= 0x08;
            }
            if reg_field >= 8 {
                rex |= 0x04;
            }
            if rm_field >= 8 {
                rex |= 0x01;
            }
            if rex != 0x40 {
                self.code.push(rex);
            }
        }

        fn emit_modrm_disp(&mut self, reg_field: u8, base: u8, disp: i32) {
            let r = reg_field & 7;
            let b = base & 7;
            let need_sib = b == RSP; // rsp (4) or r12 (12)
            let need_disp = disp != 0 || b == RBP; // rbp (5) or r13 (13)
            let mod_bits = if !need_disp {
                0x00
            } else if (-128..=127).contains(&disp) {
                0x40
            } else {
                0x80
            };
            self.code.push(mod_bits | (r << 3) | b);
            if need_sib {
                self.code.push(0x24);
            }
            if mod_bits == 0x40 {
                self.code.push(disp as i8 as u8);
            } else if mod_bits == 0x80 {
                self.code.extend_from_slice(&disp.to_le_bytes());
            }
        }

        fn push_reg(&mut self, r: u8) {
            if r >= 8 {
                self.code.push(0x41);
            }
            self.code.push(0x50 + (r & 7));
        }

        fn pop_reg(&mut self, r: u8) {
            if r >= 8 {
                self.code.push(0x41);
            }
            self.code.push(0x58 + (r & 7));
        }

        fn mov_hw(&mut self, dst: u8, src: u8) {
            if dst != src {
                self.emit_rex(true, src, dst);
                self.code.push(0x89);
                self.code.push(0xC0 | ((src & 7) << 3) | (dst & 7));
            }
        }

        fn mov_imm_hw(&mut self, dst: u8, val: i64) {
            if val == 0 {
                // xor eax, eax (32-bit zero-extends to 64-bit)
                self.emit_rex(false, dst, dst);
                self.code.push(0x31);
                self.code.push(0xC0 | ((dst & 7) << 3) | (dst & 7));
            } else if (i32::MIN as i64..=i32::MAX as i64).contains(&val) {
                self.emit_rex(true, 0, dst);
                self.code.push(0xC7);
                self.code.push(0xC0 | (dst & 7));
                self.code.extend_from_slice(&(val as i32).to_le_bytes());
            } else {
                self.emit_rex(true, 0, dst);
                self.code.push(0xB8 + (dst & 7));
                self.code.extend_from_slice(&val.to_le_bytes());
            }
        }

        fn ldr_hw(&mut self, dst: u8, base: u8, disp: i32) {
            self.emit_rex(true, dst, base);
            self.code.push(0x8B);
            self.emit_modrm_disp(dst, base, disp);
        }

        fn str_hw(&mut self, base: u8, disp: i32, src: u8) {
            self.emit_rex(true, src, base);
            self.code.push(0x89);
            self.emit_modrm_disp(src, base, disp);
        }

        pub(super) fn emit_prologue(&mut self) -> PatchPoint {
            // Entry rsp % 16 == 8. Push rbp, rbx, r12 (3*8=24) -> rsp % 16 == 0!
            self.push_reg(RBP);
            self.mov_hw(RBP, RSP);
            self.push_reg(RBX);
            self.push_reg(R12);
            // sub rsp, imm32 (must stay 16-byte aligned; frame_bytes is 16-byte aligned!)
            self.code.extend_from_slice(&[0x48, 0x81, 0xEC]);
            let pp = PatchPoint(self.code.len());
            self.code.extend_from_slice(&0u32.to_le_bytes());
            self.mov_hw(RBX, RDI);
            self.mov_hw(R12, RSI);
            pp
        }

        pub(super) fn patch_prologue(&mut self, pp: PatchPoint, frame_bytes: u32) {
            self.code[pp.0..pp.0 + 4].copy_from_slice(&frame_bytes.to_le_bytes());
        }

        fn emit_epilogue_only(&mut self) {
            // lea rsp, [rbp - 16]
            self.emit_rex(true, RSP, RBP);
            self.code.push(0x8D);
            self.emit_modrm_disp(RSP, RBP, -16);
            self.pop_reg(R12);
            self.pop_reg(RBX);
            self.pop_reg(RBP);
        }

        pub(super) fn emit_ret(&mut self) {
            self.emit_epilogue_only();
            self.code.push(0xC3);
        }

        pub(super) fn mov(&mut self, dst: Reg, src: Reg) {
            self.mov_hw(hw(dst), hw(src));
        }

        pub(super) fn mov_imm(&mut self, dst: Reg, val: i64) {
            self.mov_imm_hw(hw(dst), val);
        }

        pub(super) fn load_slot(&mut self, dst: Reg, slot: u32) {
            self.ldr_hw(hw(dst), RSP, (slot * 8) as i32);
        }

        pub(super) fn store_slot(&mut self, slot: u32, src: Reg) {
            self.str_hw(RSP, (slot * 8) as i32, hw(src));
        }

        pub(super) fn load_mem(&mut self, dst: Reg, base: Reg, off: i32) {
            self.ldr_hw(hw(dst), hw(base), off);
        }

        pub(super) fn store_mem(&mut self, base: Reg, off: i32, src: Reg) {
            self.str_hw(hw(base), off, hw(src));
        }

        pub(super) fn load_mem_scaled8(&mut self, dst: Reg, base: Reg, idx: Reg, disp: i32) {
            // mov r11, idx; shl r11, 3; add r11, base; mov dst, [r11 + disp]
            self.mov_hw(R11, hw(idx));
            self.emit_rex(true, 0, R11);
            self.code.extend_from_slice(&[0xC1, 0xE3, 3]);
            self.emit_rex(true, hw(base), R11);
            self.code.push(0x01);
            self.code.push(0xC0 | ((hw(base) & 7) << 3) | (R11 & 7));
            self.ldr_hw(hw(dst), R11, disp);
        }

        fn add_imm_hw(&mut self, dst: u8, src: u8, imm: i64) {
            self.mov_hw(dst, src);
            if imm == 0 {
                return;
            }
            if (i32::MIN as i64..=i32::MAX as i64).contains(&imm) {
                self.emit_rex(true, 0, dst);
                if (-128..=127).contains(&imm) {
                    self.code.push(0x83);
                    self.code.push(0xC0 | (dst & 7));
                    self.code.push(imm as i8 as u8);
                } else {
                    self.code.push(0x81);
                    self.code.push(0xC0 | (dst & 7));
                    self.code.extend_from_slice(&(imm as i32).to_le_bytes());
                }
            } else {
                self.mov_imm_hw(R10, imm);
                self.emit_rex(true, R10, dst);
                self.code.push(0x01);
                self.code.push(0xC0 | ((R10 & 7) << 3) | (dst & 7));
            }
        }

        pub(super) fn add_imm(&mut self, dst: Reg, src: Reg, imm: i64) {
            self.add_imm_hw(hw(dst), hw(src), imm);
        }

        pub(super) fn sub_imm(&mut self, dst: Reg, src: Reg, imm: i64) {
            self.add_imm_hw(hw(dst), hw(src), -imm);
        }

        pub(super) fn and_imm(&mut self, dst: Reg, src: Reg, imm: u64) {
            self.mov_hw(hw(dst), hw(src));
            self.emit_rex(true, 0, hw(dst));
            self.code.push(0x81);
            self.code.push(0xE0 | (hw(dst) & 7));
            self.code.extend_from_slice(&(imm as i32).to_le_bytes());
        }

        pub(super) fn or_reg(&mut self, dst: Reg, a: Reg, b: Reg) {
            self.mov_hw(hw(dst), hw(a));
            self.emit_rex(true, hw(b), hw(dst));
            self.code.push(0x09);
            self.code.push(0xC0 | ((hw(b) & 7) << 3) | (hw(dst) & 7));
        }

        pub(super) fn adds_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            self.mov_hw(R11, hw(a));
            self.emit_rex(true, hw(b), R11);
            self.code.push(0x01);
            self.code.push(0xC0 | ((hw(b) & 7) << 3) | (R11 & 7));
            self.emit_jcc(0x80, slow); // jo
            self.mov_hw(hw(dst), R11);
        }

        pub(super) fn subs_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            self.mov_hw(R11, hw(a));
            self.emit_rex(true, hw(b), R11);
            self.code.push(0x29);
            self.code.push(0xC0 | ((hw(b) & 7) << 3) | (R11 & 7));
            self.emit_jcc(0x80, slow); // jo
            self.mov_hw(hw(dst), R11);
        }

        pub(super) fn mul_fixnum_or_br_ovf(&mut self, dst: Reg, a: Reg, b: Reg, slow: Label) {
            // r11 = a >> 1; imul r11, b; jo slow; dst = r11
            self.mov_hw(R11, hw(a));
            self.emit_rex(true, 0, R11);
            self.code.extend_from_slice(&[0xD1, 0xFB]); // sar r11, 1
            self.emit_rex(true, R11, hw(b));
            self.code.extend_from_slice(&[0x0F, 0xAF]);
            self.code.push(0xC0 | ((R11 & 7) << 3) | (hw(b) & 7));
            self.emit_jcc(0x80, slow); // jo
            self.mov_hw(hw(dst), R11);
        }

        pub(super) fn cmp_fixnum_encode_bool(&mut self, dst: Reg, a: Reg, b: Reg, cc: CmpKind) {
            // cmp a, b
            self.emit_rex(true, hw(b), hw(a));
            self.code.push(0x39);
            self.code.push(0xC0 | ((hw(b) & 7) << 3) | (hw(a) & 7));
            // xor r11d, r11d
            self.emit_rex(false, R11, R11);
            self.code.push(0x31);
            self.code.push(0xC0 | ((R11 & 7) << 3) | (R11 & 7));
            let setcc_op = match cc {
                CmpKind::Eq => 0x94,
                CmpKind::Lt => 0x9C,
                CmpKind::Le => 0x9E,
            };
            // setcc r11b
            self.code.extend_from_slice(&[0x41, 0x0F, setcc_op, 0xC3]);
            // lea dst, [r11 * 8 + VAL_FALSE]
            self.emit_rex(true, hw(dst), R11);
            self.code.push(0x8D);
            self.code.push(0x04 | ((hw(dst) & 7) << 3)); // mod=00, rm=100 (SIB), reg=dst
            self.code.push(0xC0 | ((R11 & 7) << 3) | 5); // scale=8, index=r11, base=disp32
            self.code.extend_from_slice(&(VAL_FALSE as i32).to_le_bytes());
        }

        fn emit_jcc(&mut self, op2: u8, lbl: Label) {
            self.code.push(0x0F);
            self.code.push(op2);
            self.fixups.push(Fixup {
                offset: self.code.len(),
                label: lbl.0,
            });
            self.code.extend_from_slice(&0i32.to_le_bytes());
        }

        pub(super) fn jmp(&mut self, lbl: Label) {
            self.code.push(0xE9);
            self.fixups.push(Fixup {
                offset: self.code.len(),
                label: lbl.0,
            });
            self.code.extend_from_slice(&0i32.to_le_bytes());
        }

        fn cmp_imm_hw(&mut self, r: u8, imm: i64) {
            if (i32::MIN as i64..=i32::MAX as i64).contains(&imm) {
                self.emit_rex(true, 0, r);
                if (-128..=127).contains(&imm) {
                    self.code.push(0x83);
                    self.code.push(0xF8 | (r & 7));
                    self.code.push(imm as i8 as u8);
                } else {
                    self.code.push(0x81);
                    self.code.push(0xF8 | (r & 7));
                    self.code.extend_from_slice(&(imm as i32).to_le_bytes());
                }
            } else {
                self.mov_imm_hw(R11, imm);
                self.emit_rex(true, R11, r);
                self.code.push(0x39);
                self.code.push(0xC0 | ((R11 & 7) << 3) | (r & 7));
            }
        }

        pub(super) fn br_eq_imm(&mut self, reg: Reg, imm: i64, lbl: Label) {
            self.cmp_imm_hw(hw(reg), imm);
            self.emit_jcc(0x84, lbl); // je
        }

        pub(super) fn br_ne_imm(&mut self, reg: Reg, imm: i64, lbl: Label) {
            self.cmp_imm_hw(hw(reg), imm);
            self.emit_jcc(0x85, lbl); // jne
        }

        pub(super) fn br_eq_reg(&mut self, a: Reg, b: Reg, lbl: Label) {
            self.emit_rex(true, hw(b), hw(a));
            self.code.push(0x39);
            self.code.push(0xC0 | ((hw(b) & 7) << 3) | (hw(a) & 7));
            self.emit_jcc(0x84, lbl);
        }

        pub(super) fn br_if_odd(&mut self, reg: Reg, lbl: Label) {
            // test r8, 1 (using test r64, imm32 or test al/cl/r8b, 1)
            self.emit_rex(true, 0, hw(reg));
            self.code.push(0xF7);
            self.code.push(0xC0 | (hw(reg) & 7));
            self.code.extend_from_slice(&1u32.to_le_bytes());
            self.emit_jcc(0x85, lbl); // jne
        }

        pub(super) fn emit_charge_budget(&mut self, cpu: i64, mem: i64, oob: Label) {
            // R11 = cpu_rem - cpu; store
            self.ldr_hw(R11, RBX, CTX_OFF_CPU_BUDGET);
            self.add_imm_hw(R11, R11, -cpu);
            self.str_hw(RBX, CTX_OFF_CPU_BUDGET, R11);

            // R10 = mem_rem - mem; store (note R10 is R4/scratch, not in Reg enum)
            // Wait: use RDX/RSI? Let's save RAX if live? Careful: RAX IS R0! Use RSI/RDI (free C-arg regs!).
            self.ldr_hw(RSI, RBX, CTX_OFF_MEM_BUDGET);
            self.add_imm_hw(RSI, RSI, -mem);
            self.str_hw(RBX, CTX_OFF_MEM_BUDGET, RSI);

            // or r11, rsi; test r11, r11; js oob
            self.emit_rex(true, RSI, R11);
            self.code.push(0x09);
            self.code.push(0xC0 | ((RSI & 7) << 3) | (R11 & 7));
            self.emit_jcc(0x88, oob); // js
        }

        pub(super) fn emit_bump_alloc(&mut self, bytes: usize) {
            let aligned = ((bytes + 7) & !7) as i64;
            let slow_lbl = self.new_label();
            let done_lbl = self.new_label();

            self.ldr_hw(RAX, RBX, CTX_OFF_BUMP_PTR);
            self.ldr_hw(RSI, RBX, CTX_OFF_BUMP_END);
            self.add_imm_hw(R11, RAX, aligned);
            // cmp r11, rsi; ja slow
            self.emit_rex(true, RSI, R11);
            self.code.push(0x39);
            self.code.push(0xC0 | ((RSI & 7) << 3) | (R11 & 7));
            self.emit_jcc(0x87, slow_lbl); // ja
            self.str_hw(RBX, CTX_OFF_BUMP_PTR, R11);
            self.jmp(done_lbl);

            self.bind_label(slow_lbl);
            self.emit_call_rt2_imm(RtHelper::AllocSlow as usize, Reg::Ctx, aligned);

            self.bind_label(done_lbl);
        }

        fn call_abs_hw(&mut self, addr: usize) {
            self.mov_imm_hw(R11, addr as i64);
            // call r11 (41 FF D3)
            self.code.extend_from_slice(&[0x41, 0xFF, 0xD3]);
        }

        #[inline]
        fn call_rt_slot_hw(&mut self, slot: usize) {
            // call qword ptr [rbx + CTX_OFF_RT_HELPERS + slot * 8]
            self.code.push(0xFF);
            self.emit_modrm_disp(2, RBX, CTX_OFF_RT_HELPERS + (slot as i32) * 8);
        }

        pub(super) fn emit_call_rt1(&mut self, slot: usize, ctx: Reg) {
            self.mov_hw(RDI, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt2_imm(&mut self, slot: usize, ctx: Reg, imm: i64) {
            self.mov_hw(RDI, hw(ctx));
            self.mov_imm_hw(RSI, imm);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt2_reg(&mut self, slot: usize, ctx: Reg, r1: Reg) {
            self.mov_hw(RSI, hw(r1));
            self.mov_hw(RDI, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt3_regs(&mut self, slot: usize, ctx: Reg, r1: Reg, r2: Reg) {
            self.mov_hw(RDX, hw(r2));
            self.mov_hw(RSI, hw(r1));
            self.mov_hw(RDI, hw(ctx));
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_rt3_reg_imm(&mut self, slot: usize, ctx: Reg, r1: Reg, imm2: i64) {
            self.mov_hw(RSI, hw(r1));
            self.mov_hw(RDI, hw(ctx));
            self.mov_imm_hw(RDX, imm2);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin1_slot(&mut self, slot: usize, bid: i64, s0: u32) {
            self.mov_hw(RDI, RBX);
            self.mov_imm_hw(RSI, bid);
            self.ldr_hw(RDX, RSP, (s0 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin2_slots(&mut self, slot: usize, bid: i64, s0: u32, s1: u32) {
            self.mov_hw(RDI, RBX);
            self.mov_imm_hw(RSI, bid);
            self.ldr_hw(RDX, RSP, (s0 * 8) as i32);
            self.ldr_hw(RCX, RSP, (s1 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin3_slots(
            &mut self,
            slot: usize,
            bid: i64,
            s0: u32,
            s1: u32,
            s2: u32,
        ) {
            self.mov_hw(RDI, RBX);
            self.mov_imm_hw(RSI, bid);
            self.ldr_hw(RDX, RSP, (s0 * 8) as i32);
            self.ldr_hw(RCX, RSP, (s1 * 8) as i32);
            self.ldr_hw(R8, RSP, (s2 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin4_slots(
            &mut self,
            slot: usize,
            bid: i64,
            s0: u32,
            s1: u32,
            s2: u32,
            s3: u32,
        ) {
            self.mov_hw(RDI, RBX);
            self.mov_imm_hw(RSI, bid);
            self.ldr_hw(RDX, RSP, (s0 * 8) as i32);
            self.ldr_hw(RCX, RSP, (s1 * 8) as i32);
            self.ldr_hw(R8, RSP, (s2 * 8) as i32);
            self.ldr_hw(R9, RSP, (s3 * 8) as i32);
            self.call_rt_slot_hw(slot);
        }

        pub(super) fn emit_call_builtin6_slots(&mut self, slot: usize, bid: i64, s: [u32; 6]) {
            // sub rsp, 16 (maintains 16-byte stack alignment; a4 -> [rsp+0], a5 -> [rsp+8])
            self.code.extend_from_slice(&[0x48, 0x83, 0xEC, 16]);
            self.ldr_hw(RAX, RSP, (16 + s[4] * 8) as i32);
            self.str_hw(RSP, 0, RAX);
            self.ldr_hw(RAX, RSP, (16 + s[5] * 8) as i32);
            self.str_hw(RSP, 8, RAX);
            self.mov_hw(RDI, RBX);
            self.mov_imm_hw(RSI, bid);
            self.ldr_hw(RDX, RSP, (16 + s[0] * 8) as i32);
            self.ldr_hw(RCX, RSP, (16 + s[1] * 8) as i32);
            self.ldr_hw(R8, RSP, (16 + s[2] * 8) as i32);
            self.ldr_hw(R9, RSP, (16 + s[3] * 8) as i32);
            self.call_rt_slot_hw(slot);
            self.code.extend_from_slice(&[0x48, 0x83, 0xC4, 16]);
        }

        pub(super) fn emit_call_jit_closure(&mut self, code_ptr: Reg, env_ptr: Reg, arg: Reg) {
            self.mov_hw(R11, hw(code_ptr));
            self.mov_hw(RDX, hw(arg));
            self.mov_hw(RSI, hw(env_ptr));
            self.mov_hw(RDI, RBX);
            self.code.extend_from_slice(&[0x41, 0xFF, 0xD3]); // call r11
        }

        pub(super) fn emit_tail_jit_closure(&mut self, code_ptr: Reg, env_ptr: Reg, arg: Reg) {
            self.mov_hw(R11, hw(code_ptr));
            self.mov_hw(RDX, hw(arg));
            self.mov_hw(RSI, hw(env_ptr));
            self.mov_hw(RDI, RBX);
            self.emit_epilogue_only();
            self.code.extend_from_slice(&[0x41, 0xFF, 0xE3]); // jmp r11
        }

        pub(super) fn emit_call_jit_delay(&mut self, code_ptr: Reg, env_ptr: Reg) {
            self.mov_hw(R11, hw(code_ptr));
            self.mov_hw(RSI, hw(env_ptr));
            self.mov_hw(RDI, RBX);
            self.code.extend_from_slice(&[0x41, 0xFF, 0xD3]); // call r11
        }

        pub(super) fn emit_tail_jit_delay(&mut self, code_ptr: Reg, env_ptr: Reg) {
            self.mov_hw(R11, hw(code_ptr));
            self.mov_hw(RSI, hw(env_ptr));
            self.mov_hw(RDI, RBX);
            self.emit_epilogue_only();
            self.code.extend_from_slice(&[0x41, 0xFF, 0xE3]); // jmp r11
        }

        pub(super) fn emit_lazy_stub(&mut self, is_closure: bool) -> usize {
            let start = self.code.len();
            // Entry rsp % 16 == 8. Push 3 callee-saved regs (24 bytes) -> rsp % 16 == 0.
            self.push_reg(RBX);
            self.push_reg(R12);
            self.push_reg(R13);
            self.mov_hw(RBX, RDI);
            self.mov_hw(R12, RSI);
            if is_closure {
                self.mov_hw(R13, RDX);
            }

            self.ldr_hw(RDI, RBX, CTX_OFF_LAZY_INNER);
            self.ldr_hw(RSI, R12, -8);
            // shr rsi, 32
            self.code.extend_from_slice(&[0x48, 0xC1, 0xEE, 32]);
            self.call_abs_hw(rt_baseline_compile as *const () as usize);

            // [r12 - 16] = real_fn
            self.str_hw(R12, -16, RAX);
            self.mov_hw(R11, RAX);
            self.mov_hw(RDI, RBX);
            self.mov_hw(RSI, R12);
            if is_closure {
                self.mov_hw(RDX, R13);
            }
            self.pop_reg(R13);
            self.pop_reg(R12);
            self.pop_reg(RBX);
            self.code.extend_from_slice(&[0x41, 0xFF, 0xE3]); // jmp r11
            start
        }

        pub(super) fn finalize_in_place(&mut self) -> &[u8] {
            for fx in &self.fixups {
                let target = self.labels[fx.label].expect("unbound label in x86_64 baseline");
                let rel = (target as isize) - ((fx.offset + 4) as isize);
                self.code[fx.offset..fx.offset + 4].copy_from_slice(&(rel as i32).to_le_bytes());
            }
            &self.code
        }
    }
}

use backend::MacroAsm;
