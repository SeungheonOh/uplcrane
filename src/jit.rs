use cranelift_codegen::binemit::Reloc;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::entity::EntityRef;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types;
use cranelift_codegen::ir::{
    AbiParam, BlockArg, ExtFuncData, ExternalName, FuncRef, InstBuilder, MemFlags, SigRef,
    Signature, UserExternalName,
};
use cranelift_codegen::isa::{CallConv, TargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::{Context, FinalizedMachReloc, FinalizedRelocTarget};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use std::collections::HashMap;
use std::fmt;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::ast::{Builtin, Constant, EvalError, EvalResult, ExBudget, Name, Program, Term, cost};
use crate::baseline_jit::{
    BaselineCompiledProgram, BaselineStats, BaselineStubs, compile_baseline_with_pools,
};
use crate::flat_ast::FlatAst;
use crate::ir::{
    FuncId, FuncKind, IrExpr, IrFunc, IrModule, ReadbackInfo, VarRef, lower_program,
};
use crate::runtime::{
    CLOSURE_HEADER_SIZE, CONSTR_HEADER_SIZE, CTX_OFF_BUMP_END, CTX_OFF_BUMP_PTR,
    CTX_OFF_CPU_BUDGET, CTX_OFF_LAZY_INNER, CTX_OFF_LINEAR_MEM_BASE, CTX_OFF_LINEAR_MEM_LEN,
    CTX_OFF_MEM_BUDGET, ClosureObj, DELAY_HEADER_SIZE,
    HEAP_ARRAY, HEAP_BYTESTRING, HEAP_CONSTR, HEAP_LIST, ListObj, RuntimeCtx, SLICE_OFF_DATA_PTR,
    SLICE_OFF_LEN, TAG_CLOSURE, TAG_DELAY, TAG_HEAP, TAG_MASK, VAL_ERR, VAL_FALSE, VAL_TRUE,
    VAL_UNIT, Val, rt_alloc_slow, rt_apply_slow, rt_builtin_1, rt_builtin_2, rt_builtin_3,
    rt_builtin_4, rt_builtin_6, rt_case_coerce, rt_const, rt_error, rt_force_slow, rt_make_builtin,
    rt_out_of_budget, rt_type_error,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptLevel {
    None,
    Speed,
}

#[derive(Debug, Clone, Copy)]
pub struct JitConfig {
    pub track_budget: bool,
    pub capture_clif: bool,
    pub opt_level: OptLevel,
}

impl Default for JitConfig {
    fn default() -> Self {
        Self {
            track_budget: true,
            capture_clif: false,
            opt_level: OptLevel::Speed,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompileTimings {
    pub codegen: Duration,
    pub link: Duration,
    pub code_bytes: usize,
    pub func_count: usize,
}

#[derive(Debug, Clone)]
pub struct JitCompileError {
    pub message: String,
}

impl JitCompileError {
    pub(crate) fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for JitCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JIT compile error: {}", self.message)
    }
}

impl std::error::Error for JitCompileError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub(crate) enum RtHelper {
    AllocSlow = 0,
    Const = 1,
    MakeBuiltin = 2,
    ApplySlow = 3,
    ForceSlow = 4,
    Builtin1 = 5,
    Builtin2 = 6,
    Builtin3 = 7,
    Builtin4 = 8,
    Builtin6 = 9,
    Error = 10,
    TypeError = 11,
    OutOfBudget = 12,
    CaseCoerce = 13,
    LazyCompile = 14,
}

impl RtHelper {
    pub(crate) fn addr(index: u32) -> Result<usize, JitCompileError> {
        Ok(match index {
            0 => rt_alloc_slow as *const () as usize,
            1 => rt_const as *const () as usize,
            2 => rt_make_builtin as *const () as usize,
            3 => rt_apply_slow as *const () as usize,
            4 => rt_force_slow as *const () as usize,
            5 => rt_builtin_1 as *const () as usize,
            6 => rt_builtin_2 as *const () as usize,
            7 => rt_builtin_3 as *const () as usize,
            8 => rt_builtin_4 as *const () as usize,
            9 => rt_builtin_6 as *const () as usize,
            10 => rt_error as *const () as usize,
            11 => rt_type_error as *const () as usize,
            12 => rt_out_of_budget as *const () as usize,
            13 => rt_case_coerce as *const () as usize,
            14 => rt_lazy_compile as *const () as usize,
            _ => return Err(JitCompileError::new(format!("unknown rt helper {index}"))),
        })
    }
}

pub(crate) struct JitMemory {
    pub(crate) base: *mut u8,
    pub(crate) size: usize,
}

// Machine code bytes inside `JitMemory` are immutable and thread-safe once finalized.
unsafe impl Send for JitMemory {}
unsafe impl Sync for JitMemory {}

impl Drop for JitMemory {
    fn drop(&mut self) {
        if !self.base.is_null() && self.size > 0 {
            unsafe {
                libc::munmap(self.base as *mut libc::c_void, self.size);
            }
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
unsafe extern "C" {
    pub(crate) fn pthread_jit_write_protect_np(enabled: libc::c_int);
    pub(crate) fn sys_icache_invalidate(start: *mut libc::c_void, len: usize);
}

pub(crate) struct CompiledObj {
    code: Vec<u8>,
    relocs: Vec<FinalizedMachReloc>,
    user_funcs: Vec<UserExternalName>,
}

fn patch_obj_relocs<F>(
    obj: &CompiledObj,
    base_addr: usize,
    fn_offset: usize,
    resolve_local_func: F,
) -> Result<(), JitCompileError>
where
    F: Fn(u32) -> Result<usize, JitCompileError>,
{
    for reloc in &obj.relocs {
        let patch_addr = base_addr + fn_offset + (reloc.offset as usize);
        let target_addr: usize = match &reloc.target {
            FinalizedRelocTarget::Func(local_off) => base_addr + fn_offset + (*local_off as usize),
            FinalizedRelocTarget::ExternalName(ExternalName::User(uref)) => {
                let uname = obj
                    .user_funcs
                    .get(uref.index())
                    .ok_or_else(|| JitCompileError::new("invalid user func ref"))?;
                match uname.namespace {
                    0 => resolve_local_func(uname.index)?,
                    1 => RtHelper::addr(uname.index)?,
                    ns => {
                        return Err(JitCompileError::new(format!(
                            "unknown user namespace {ns}"
                        )));
                    }
                }
            }
            other => {
                return Err(JitCompileError::new(format!(
                    "unsupported relocation target: {other:?}"
                )));
            }
        };

        unsafe {
            match reloc.kind {
                Reloc::Abs8 => {
                    let val = (target_addr as i64).wrapping_add(reloc.addend) as u64;
                    ptr::write_unaligned(patch_addr as *mut u64, val);
                }
                Reloc::Abs4 => {
                    let val = (target_addr as i64).wrapping_add(reloc.addend) as u32;
                    ptr::write_unaligned(patch_addr as *mut u32, val);
                }
                Reloc::Arm64Call => {
                    let delta = (target_addr as isize)
                        .wrapping_add(reloc.addend as isize)
                        .wrapping_sub(patch_addr as isize);
                    if (delta & 3) != 0 || !(-(1 << 27)..(1 << 27)).contains(&delta) {
                        return Err(JitCompileError::new(format!(
                            "Arm64Call out of range: delta={delta}"
                        )));
                    }
                    let mut insn = ptr::read_unaligned(patch_addr as *const u32);
                    insn = (insn & 0xFC00_0000) | (((delta >> 2) as u32) & 0x03FF_FFFF);
                    ptr::write_unaligned(patch_addr as *mut u32, insn);
                }
                Reloc::X86CallPCRel4 | Reloc::X86PCRel4 => {
                    let delta = (target_addr as i64)
                        .wrapping_add(reloc.addend)
                        .wrapping_sub(patch_addr as i64);
                    if !(i32::MIN as i64..=i32::MAX as i64).contains(&delta) {
                        return Err(JitCompileError::new(format!(
                            "X86PCRel4 out of range: delta={delta}"
                        )));
                    }
                    ptr::write_unaligned(patch_addr as *mut i32, delta as i32);
                }
                other => {
                    return Err(JitCompileError::new(format!(
                        "unsupported relocation kind: {other:?}"
                    )));
                }
            }
        }
    }
    Ok(())
}

impl JitMemory {
    fn link(
        objs: Vec<CompiledObj>,
        entry_idx: usize,
        apply_idx: usize,
    ) -> Result<(Self, usize, usize), JitCompileError> {
        let mut func_offsets = Vec::with_capacity(objs.len());
        let mut total_size = 0usize;
        for obj in &objs {
            total_size = (total_size + 15) & !15;
            func_offsets.push(total_size);
            total_size += obj.code.len().max(4);
        }
        let page_size = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize).max(4096);
        let alloc_size = ((total_size + page_size - 1) / page_size) * page_size;
        let alloc_size = alloc_size.max(page_size);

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
            return Err(JitCompileError::new("mmap failed for JIT memory"));
        }
        let base_u8 = base as *mut u8;
        let mem = Self {
            base: base_u8,
            size: alloc_size,
        };

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(0);
        }

        let base_addr = base_u8 as usize;
        for (fn_idx, obj) in objs.iter().enumerate() {
            let fn_offset = func_offsets[fn_idx];
            unsafe {
                ptr::copy_nonoverlapping(obj.code.as_ptr(), base_u8.add(fn_offset), obj.code.len());
            }
        }

        for (fn_idx, obj) in objs.iter().enumerate() {
            let fn_offset = func_offsets[fn_idx];
            patch_obj_relocs(obj, base_addr, fn_offset, |idx| {
                Ok(base_addr + func_offsets[idx as usize])
            })?;
        }

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(base, alloc_size);
        }

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        unsafe {
            if libc::mprotect(base, alloc_size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                return Err(JitCompileError::new("mprotect RX failed"));
            }
        }

        let entry_addr = base_addr + func_offsets[entry_idx];
        let apply_tramp_addr = base_addr + func_offsets[apply_idx];
        Ok((mem, entry_addr, apply_tramp_addr))
    }
}

pub(crate) const STANDARD_SLAB_BYTES: usize = 512 * 1024;

pub(crate) struct SlabPool {
    free: Mutex<Vec<JitMemory>>,
    pub(crate) page_size: usize,
    pub(crate) rwx_allowed: AtomicBool,
}

impl SlabPool {
    pub(crate) fn new() -> Self {
        let page_size = (unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize).max(4096);
        Self {
            free: Mutex::new(Vec::new()),
            page_size,
            rwx_allowed: AtomicBool::new(true),
        }
    }

    pub(crate) fn standard_slab_size(&self) -> usize {
        ((STANDARD_SLAB_BYTES + self.page_size - 1) / self.page_size) * self.page_size
    }

    pub(crate) fn acquire(&self, min_size: usize) -> Result<Option<JitMemory>, JitCompileError> {
        let std_size = self.standard_slab_size();
        if min_size <= std_size {
            if let Some(slab) = self.free.lock().expect("slab pool lock").pop() {
                return Ok(Some(slab));
            }
        }
        let alloc_size = ((min_size.max(STANDARD_SLAB_BYTES) + self.page_size - 1) / self.page_size)
            * self.page_size;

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
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };

        if base == libc::MAP_FAILED {
            #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
            {
                self.rwx_allowed.store(false, Ordering::Relaxed);
                return Ok(None);
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            return Err(JitCompileError::new("mmap MAP_JIT failed for slab pool"));
        }

        Ok(Some(JitMemory {
            base: base as *mut u8,
            size: alloc_size,
        }))
    }

    pub(crate) fn release(&self, mem: JitMemory) {
        if mem.size == self.standard_slab_size() {
            let mut guard = self.free.lock().expect("slab pool lock");
            if guard.len() < 64 {
                guard.push(mem);
            }
        }
    }
}

pub(crate) struct LazySlab {
    mem: JitMemory,
    cursor: usize,
    recyclable: bool,
}

pub(crate) struct LazyCodePool {
    slabs: Vec<LazySlab>,
    page_size: usize,
    slab_pool: Option<Arc<SlabPool>>,
    rwx_allowed: bool,
}

impl Drop for LazyCodePool {
    fn drop(&mut self) {
        if let Some(pool) = &self.slab_pool {
            for s in self.slabs.drain(..) {
                if s.recyclable {
                    pool.release(s.mem);
                }
            }
        }
    }
}

impl LazyCodePool {
    pub(crate) fn new_with_pool(slab_pool: Arc<SlabPool>) -> Self {
        Self {
            slabs: Vec::new(),
            page_size: slab_pool.page_size,
            rwx_allowed: slab_pool.rwx_allowed.load(Ordering::Relaxed),
            slab_pool: Some(slab_pool),
        }
    }

    fn ensure_slab(&mut self, need: usize) -> Result<Option<(usize, bool)>, JitCompileError> {
        let need_new_slab = match self.slabs.last() {
            Some(s) => ((s.cursor + 15) & !15) + need > s.mem.size,
            None => true,
        };
        if !need_new_slab {
            return Ok(Some((self.slabs.len() - 1, false)));
        }
        if let Some(pool) = &self.slab_pool {
            match pool.acquire(need)? {
                Some(mem) => {
                    self.slabs.push(LazySlab {
                        mem,
                        cursor: 0,
                        recyclable: true,
                    });
                    return Ok(Some((self.slabs.len() - 1, true)));
                }
                None => {
                    self.rwx_allowed = false;
                    return Ok(None);
                }
            }
        }
        let raw_size = STANDARD_SLAB_BYTES.max(need);
        let alloc_size = ((raw_size + self.page_size - 1) / self.page_size) * self.page_size;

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
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            )
        };

        if base == libc::MAP_FAILED {
            #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
            {
                self.rwx_allowed = false;
                return Ok(None);
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            return Err(JitCompileError::new("mmap MAP_JIT failed for lazy pool"));
        }
        self.slabs.push(LazySlab {
            mem: JitMemory {
                base: base as *mut u8,
                size: alloc_size,
            },
            cursor: 0,
            recyclable: false,
        });
        Ok(Some((self.slabs.len() - 1, false)))
    }

    pub(crate) fn emit_bytes(&mut self, bytes: &[u8]) -> Result<usize, JitCompileError> {
        let code_len = bytes.len().max(4);
        let need = (code_len + 15) & !15;

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        if !self.rwx_allowed {
            return self.emit_isolated_bytes(bytes);
        }

        let Some((slab_idx, _)) = self.ensure_slab(need)? else {
            #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
            return self.emit_isolated_bytes(bytes);
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            unreachable!();
        };

        let slab = &mut self.slabs[slab_idx];
        let fn_offset = (slab.cursor + 15) & !15;
        let base_u8 = slab.mem.base;
        let base_addr = base_u8 as usize;

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(0);
        }

        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), base_u8.add(fn_offset), bytes.len());
        }

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(base_u8.add(fn_offset) as *mut libc::c_void, code_len);
        }

        slab.cursor = fn_offset + need;
        Ok(base_addr + fn_offset)
    }

    pub(crate) fn emit(&mut self, obj: &CompiledObj) -> Result<usize, JitCompileError> {
        let code_len = obj.code.len().max(4);
        let need = (code_len + 15) & !15;

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        if !self.rwx_allowed {
            return self.emit_isolated_page(obj);
        }

        let Some((slab_idx, _)) = self.ensure_slab(need)? else {
            #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
            return self.emit_isolated_page(obj);
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            unreachable!();
        };

        let slab = &mut self.slabs[slab_idx];
        let fn_offset = (slab.cursor + 15) & !15;
        let base_u8 = slab.mem.base;
        let base_addr = base_u8 as usize;

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(0);
        }

        let write_res = (|| -> Result<(), JitCompileError> {
            unsafe {
                ptr::copy_nonoverlapping(obj.code.as_ptr(), base_u8.add(fn_offset), obj.code.len());
            }
            patch_obj_relocs(obj, base_addr, fn_offset, |idx| {
                Err(JitCompileError::new(format!(
                    "unexpected direct inter-func reloc fn{idx} in lazy JIT"
                )))
            })
        })();

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        unsafe {
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(base_u8.add(fn_offset) as *mut libc::c_void, code_len);
        }

        write_res?;
        slab.cursor = fn_offset + need;
        Ok(base_addr + fn_offset)
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    fn emit_isolated_bytes(&mut self, bytes: &[u8]) -> Result<usize, JitCompileError> {
        let code_len = bytes.len().max(4);
        let alloc_size = ((code_len + self.page_size - 1) / self.page_size) * self.page_size;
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
            return Err(JitCompileError::new("mmap failed for baseline isolated page"));
        }
        let base_u8 = base as *mut u8;
        let mem = JitMemory {
            base: base_u8,
            size: alloc_size,
        };
        let base_addr = base_u8 as usize;
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), base_u8, bytes.len());
            if libc::mprotect(base, alloc_size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                return Err(JitCompileError::new("mprotect RX failed in baseline JIT"));
            }
        }
        self.slabs.push(LazySlab {
            mem,
            cursor: alloc_size,
            recyclable: false,
        });
        Ok(base_addr)
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    fn emit_isolated_page(&mut self, obj: &CompiledObj) -> Result<usize, JitCompileError> {
        let code_len = obj.code.len().max(4);
        let alloc_size = ((code_len + self.page_size - 1) / self.page_size) * self.page_size;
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
            return Err(JitCompileError::new("mmap failed for lazy isolated page"));
        }
        let base_u8 = base as *mut u8;
        let mem = JitMemory {
            base: base_u8,
            size: alloc_size,
        };
        let base_addr = base_u8 as usize;
        unsafe {
            ptr::copy_nonoverlapping(obj.code.as_ptr(), base_u8, obj.code.len());
        }
        patch_obj_relocs(obj, base_addr, 0, |idx| {
            Err(JitCompileError::new(format!(
                "unexpected direct inter-func reloc fn{idx} in lazy JIT"
            )))
        })?;
        unsafe {
            if libc::mprotect(base, alloc_size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                return Err(JitCompileError::new("mprotect RX failed in lazy JIT"));
            }
        }
        self.slabs.push(LazySlab {
            mem,
            cursor: alloc_size,
            recyclable: false,
        });
        Ok(base_addr)
    }
}

pub struct CompiledProgram {
    _memory: JitMemory,
    entry_addr: usize,
    apply_tramp_addr: usize,
    constants: Vec<Constant>,
    track_budget: bool,
    readback_table: Vec<Option<(bool, ReadbackInfo)>>,
    pub clif_ir: Option<String>,
    pub timings: CompileTimings,
}

impl CompiledProgram {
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
        RuntimeCtx::new(budget, self.track_budget, &self.constants)
    }

    pub fn execute_in_ctx(&self, ctx: &mut RuntimeCtx, budget: ExBudget) -> EvalResult {
        ctx.reset(budget, self.track_budget);
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        let val = entry_fn(ctx as *mut RuntimeCtx, ptr::null());
        let result = ctx.val_to_output(val);
        let budget_spent = if self.track_budget {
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
        ctx.reset(budget, self.track_budget);
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        entry_fn(ctx as *mut RuntimeCtx, ptr::null())
    }

    #[inline]
    pub fn call_closure_in_ctx(&self, ctx: &mut RuntimeCtx, func: Val, arg: Val) -> Val {
        if (func & TAG_MASK) == TAG_CLOSURE {
            let base = (func - TAG_CLOSURE) as *const u8;
            let obj = unsafe { &*(base as *const ClosureObj) };
            let env_ptr = unsafe { base.add(CLOSURE_HEADER_SIZE) as *const Val };
            let tramp: extern "C" fn(*mut RuntimeCtx, usize, *const Val, Val) -> Val =
                unsafe { std::mem::transmute(self.apply_tramp_addr) };
            return tramp(ctx as *mut RuntimeCtx, obj.code_ptr, env_ptr, arg);
        }
        unsafe { rt_apply_slow(ctx as *mut RuntimeCtx, func, arg) }
    }

    pub fn execute_term(&self, budget: ExBudget) -> Result<Term, EvalError> {
        let mut ctx = self.new_ctx(budget);
        let entry_fn: extern "C" fn(*mut RuntimeCtx, *const Val) -> Val =
            unsafe { std::mem::transmute(self.entry_addr) };
        let val = entry_fn(&mut ctx as *mut RuntimeCtx, ptr::null());
        discharge_jit_val(&ctx, val, &self.readback_table)
    }
}

fn discharge_jit_val(
    ctx: &RuntimeCtx,
    v: Val,
    table: &[Option<(bool, ReadbackInfo)>],
) -> Result<Term, EvalError> {
    ctx.val_to_term_with(v, &|c, val| {
        let tag = val & TAG_MASK;
        if tag == TAG_CLOSURE || tag == TAG_DELAY {
            let obj_ptr = (val - tag) as *const u8;
            let meta = unsafe { *(obj_ptr.add(8) as *const u64) };
            let func_id = (meta >> 32) as usize;
            let env_len = (meta & 0xffff_ffff) as usize;
            let header_size = if tag == TAG_CLOSURE {
                CLOSURE_HEADER_SIZE
            } else {
                DELAY_HEADER_SIZE
            };
            let env_ptr = unsafe { obj_ptr.add(header_size) as *const Val };
            let env_slice = unsafe { std::slice::from_raw_parts(env_ptr, env_len) };
            if let Some(Some((is_closure, rb))) = table.get(func_id) {
                let init_depth = if *is_closure { 1 } else { 0 };
                return Some(
                    discharge_jit_ast(c, &rb.ast_body, init_depth, rb, env_slice, table).map(
                        |body| {
                            if *is_closure {
                                Term::Lam {
                                    param: "v".into(),
                                    body: Box::new(body),
                                }
                            } else {
                                Term::Delay(Box::new(body))
                            }
                        },
                    ),
                );
            }
            return Some(Err(EvalError::TypeError(
                "readback metadata missing for JIT closure/delay".into(),
            )));
        }
        None
    })
}

pub(crate) fn discharge_jit_ast(
    ctx: &RuntimeCtx,
    term: &Term,
    depth: usize,
    rb: &ReadbackInfo,
    env_slice: &[Val],
    table: &[Option<(bool, ReadbackInfo)>],
) -> Result<Term, EvalError> {
    match term {
        Term::Var(name) => {
            if name.index == 0 {
                return Ok(Term::Var(name.clone()));
            }
            if name.index <= depth {
                Ok(Term::Var(Name {
                    text: name.text.clone(),
                    index: name.index,
                }))
            } else {
                let rel = name.index - depth;
                let slot = rb
                    .capture_rel_indices
                    .iter()
                    .position(|&r| r == rel)
                    .ok_or_else(|| EvalError::UnboundVariable(name.text.clone()))?;
                discharge_jit_val(ctx, env_slice[slot], table)
            }
        }
        Term::Lam { param, body } => Ok(Term::Lam {
            param: param.clone(),
            body: Box::new(discharge_jit_ast(ctx, body, depth + 1, rb, env_slice, table)?),
        }),
        Term::Delay(inner) => Ok(Term::Delay(Box::new(discharge_jit_ast(
            ctx, inner, depth, rb, env_slice, table,
        )?))),
        Term::Force(inner) => Ok(Term::Force(Box::new(discharge_jit_ast(
            ctx, inner, depth, rb, env_slice, table,
        )?))),
        Term::Apply(f, a) => Ok(Term::Apply(
            Box::new(discharge_jit_ast(ctx, f, depth, rb, env_slice, table)?),
            Box::new(discharge_jit_ast(ctx, a, depth, rb, env_slice, table)?),
        )),
        Term::Constant(c) => Ok(Term::Constant(c.clone())),
        Term::Error => Ok(Term::Error),
        Term::Builtin(b) => Ok(Term::Builtin(*b)),
        Term::Constr { tag, fields } => {
            let mut out = Vec::with_capacity(fields.len());
            for f in fields {
                out.push(discharge_jit_ast(ctx, f, depth, rb, env_slice, table)?);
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
                out.push(discharge_jit_ast(ctx, br, depth, rb, env_slice, table)?);
            }
            Ok(Term::Case {
                scrutinee: Box::new(discharge_jit_ast(
                    ctx, scrutinee, depth, rb, env_slice, table,
                )?),
                branches: out,
            })
        }
    }
}

struct LazySharedTramps {
    _pool: LazyCodePool,
    clo_tramp_addr: usize,
    del_tramp_addr: usize,
    c_entry_thunk_addr: usize,
    apply_tramp_addr: usize,
}

impl LazySharedTramps {
    fn new(isa: &dyn TargetIsa, slab_pool: Arc<SlabPool>) -> Result<Self, JitCompileError> {
        let mut pool = LazyCodePool::new_with_pool(slab_pool);
        let mut clif_ctx = Context::new();
        let mut fb_ctx = FunctionBuilderContext::new();
        let mut ctrl_plane = ControlPlane::default();

        let clo_obj = compile_lazy_dispatch_trampoline(
            true,
            isa,
            &mut clif_ctx,
            &mut fb_ctx,
            &mut ctrl_plane,
        )?;
        let del_obj = compile_lazy_dispatch_trampoline(
            false,
            isa,
            &mut clif_ctx,
            &mut fb_ctx,
            &mut ctrl_plane,
        )?;
        let entry_obj = compile_lazy_c_entry_trampoline(
            isa,
            &mut clif_ctx,
            &mut fb_ctx,
            &mut ctrl_plane,
        )?;
        let apply_obj = compile_apply_trampoline(
            isa,
            &mut clif_ctx,
            &mut fb_ctx,
            &mut ctrl_plane,
        )?;

        let clo_tramp_addr = pool.emit(&clo_obj)?;
        let del_tramp_addr = pool.emit(&del_obj)?;
        let c_entry_thunk_addr = pool.emit(&entry_obj)?;
        let apply_tramp_addr = pool.emit(&apply_obj)?;

        Ok(Self {
            _pool: pool,
            clo_tramp_addr,
            del_tramp_addr,
            c_entry_thunk_addr,
            apply_tramp_addr,
        })
    }
}

pub struct JitEngine {
    isa_none: Arc<dyn TargetIsa>,
    isa_speed: Arc<dyn TargetIsa>,
    slab_pool: Arc<SlabPool>,
    baseline_stubs: Arc<BaselineStubs>,
    lazy_tramps: Arc<LazySharedTramps>,
}

#[derive(Debug, Clone, Copy)]
pub struct LazyStats {
    pub total_funcs: usize,
    pub compiled_funcs: usize,
    pub init_codegen: Duration,
    pub init_link: Duration,
    pub lazy_compile: Duration,
    pub code_bytes: usize,
}

struct LazyCompiler {
    ir: Arc<IrModule>,
    isa: Arc<dyn TargetIsa>,
    config: JitConfig,
    code_table_ptr: usize,
    inner_ptr: usize,
    clif_ctx: Context,
    fb_ctx: FunctionBuilderContext,
    ctrl_plane: ControlPlane,
    pool: LazyCodePool,
    compiled_addrs: Vec<usize>,
    compiled_count: usize,
    code_bytes: usize,
    lazy_compile_ns: u64,
}

struct LazyInner {
    code_table: Box<[AtomicUsize]>,
    constants: Vec<Constant>,
    track_budget: bool,
    readback_table: Vec<Option<(bool, ReadbackInfo)>>,
    compiler: Mutex<LazyCompiler>,
}

// `LazyCompiler` contains raw/opaque Cranelift state only touched under `compiler` Mutex.
unsafe impl Send for LazyCompiler {}
unsafe impl Send for LazyInner {}
unsafe impl Sync for LazyInner {}

pub struct LazyCompiledProgram {
    inner: Box<LazyInner>,
    entry_addr: usize,
    c_entry_thunk_addr: usize,
    apply_tramp_addr: usize,
    _lazy_tramps: Arc<LazySharedTramps>,
    init_codegen: Duration,
    init_link: Duration,
    total_funcs: usize,
}

impl LazyCompiledProgram {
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
        RuntimeCtx::new(budget, self.inner.track_budget, &self.inner.constants)
    }

    pub fn execute_in_ctx(&self, ctx: &mut RuntimeCtx, budget: ExBudget) -> EvalResult {
        ctx.reset(budget, self.inner.track_budget);
        ctx.lazy_inner = (&*self.inner as *const LazyInner) as usize;
        let thunk: extern "C" fn(*mut RuntimeCtx, *const Val, usize) -> Val =
            unsafe { std::mem::transmute(self.c_entry_thunk_addr) };
        let val = thunk(ctx as *mut RuntimeCtx, ptr::null(), self.entry_addr);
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

    pub fn execute_term(&self, budget: ExBudget) -> Result<Term, EvalError> {
        let mut ctx = self.new_ctx(budget);
        ctx.lazy_inner = (&*self.inner as *const LazyInner) as usize;
        let thunk: extern "C" fn(*mut RuntimeCtx, *const Val, usize) -> Val =
            unsafe { std::mem::transmute(self.c_entry_thunk_addr) };
        let val = thunk(&mut ctx as *mut RuntimeCtx, ptr::null(), self.entry_addr);
        discharge_jit_val(&ctx, val, &self.inner.readback_table)
    }

    fn prepare_stepping(&self, ctx: &mut RuntimeCtx) {
        ctx.lazy_inner = (&*self.inner as *const LazyInner) as usize;
        ctx.cpu_budget = ctx.initial_budget.cpu;
        ctx.mem_budget = ctx.initial_budget.mem;
        ctx.error = None;
    }

    fn val_or_err(&self, ctx: &RuntimeCtx, val: Val) -> Result<Val, EvalError> {
        if val == VAL_ERR {
            return Err(ctx
                .error
                .clone()
                .unwrap_or(EvalError::ExplicitError));
        }
        Ok(val)
    }

    /// Execute the entry term in a host-owned context without resetting it.
    ///
    /// Unlike [`Self::execute_in_ctx`], this does *not* rewind `ctx` to its
    /// constant baseline: the host owns the arena/pool lifecycle (see
    /// `RuntimeCtx::save_watermark` / `reset_to_watermark`), which is what
    /// interactive stepping needs. Budgets are restored from
    /// `ctx.initial_budget` and any sticky error is cleared first.
    pub fn execute_val_in_ctx(
        &mut self,
        ctx: &mut RuntimeCtx,
    ) -> Result<Val, EvalError> {
        self.prepare_stepping(ctx);
        let thunk: extern "C" fn(*mut RuntimeCtx, *const Val, usize) -> Val =
            unsafe { std::mem::transmute(self.c_entry_thunk_addr) };
        let val = thunk(ctx as *mut RuntimeCtx, ptr::null(), self.entry_addr);
        self.val_or_err(ctx, val)
    }

    /// Call a closure `Val` in a host-owned context without resetting it.
    ///
    /// Lazy closures dispatch through the shared lazy trampoline on first
    /// call (compiling the underlying Tier-2 function on demand). Budgets
    /// are restored from `ctx.initial_budget` and any sticky error is
    /// cleared first; arena/pool rewinding is the host's job via
    /// `RuntimeCtx::save_watermark` / `reset_to_watermark`.
    pub fn call_closure_in_ctx(
        &mut self,
        closure: Val,
        arg: Val,
        ctx: &mut RuntimeCtx,
    ) -> Result<Val, EvalError> {
        self.prepare_stepping(ctx);
        let val = if (closure & TAG_MASK) == TAG_CLOSURE {
            let base = (closure - TAG_CLOSURE) as *const u8;
            let obj = unsafe { &*(base as *const ClosureObj) };
            let env_ptr = unsafe { base.add(CLOSURE_HEADER_SIZE) as *const Val };
            let tramp: extern "C" fn(*mut RuntimeCtx, usize, *const Val, Val) -> Val =
                unsafe { std::mem::transmute(self.apply_tramp_addr) };
            tramp(ctx as *mut RuntimeCtx, obj.code_ptr, env_ptr, arg)
        } else {
            unsafe { rt_apply_slow(ctx as *mut RuntimeCtx, closure, arg) }
        };
        self.val_or_err(ctx, val)
    }

    pub fn stats(&self) -> LazyStats {
        let comp = self.inner.compiler.lock().expect("lazy compiler lock");
        LazyStats {
            total_funcs: self.total_funcs,
            compiled_funcs: comp.compiled_count,
            init_codegen: self.init_codegen,
            init_link: self.init_link,
            lazy_compile: Duration::from_nanos(comp.lazy_compile_ns),
            code_bytes: comp.code_bytes,
        }
    }
}

unsafe extern "C" fn rt_lazy_compile(inner_ptr: usize, func_id: u64) -> usize {
    let inner = unsafe { &*(inner_ptr as *const LazyInner) };
    let mut comp = inner.compiler.lock().expect("lazy compiler lock");
    let idx = func_id as usize;
    if comp.compiled_addrs[idx] != 0 {
        return comp.compiled_addrs[idx];
    }
    let t0 = Instant::now();
    let ir_arc = comp.ir.clone();
    let isa_arc = comp.isa.clone();
    let track_budget = comp.config.track_budget;
    let lazy_ctx = Some((comp.code_table_ptr, comp.inner_ptr));
    let func_ir = &ir_arc.functions[idx];
    let LazyCompiler {
        ref mut clif_ctx,
        ref mut fb_ctx,
        ref mut ctrl_plane,
        ref mut pool,
        ..
    } = *comp;
    let obj = compile_ir_func(
        func_ir,
        &*isa_arc,
        clif_ctx,
        fb_ctx,
        ctrl_plane,
        track_budget,
        lazy_ctx,
        None,
    )
    .expect("lazy function compilation failed");
    let code_len = obj.code.len();
    let addr = pool.emit(&obj).expect("lazy pool emit failed");
    let dt = t0.elapsed().as_nanos() as u64;
    comp.compiled_addrs[idx] = addr;
    comp.compiled_count += 1;
    comp.code_bytes += code_len;
    comp.lazy_compile_ns += dt;
    inner.code_table[idx].store(addr, Ordering::Release);
    addr
}

pub struct TieredProgram {
    ast_for_promotion: FlatAst,
    baseline: BaselineCompiledProgram,
    isa: Arc<dyn TargetIsa>,
    slab_pool: Arc<SlabPool>,
    lazy_tramps: Arc<LazySharedTramps>,
    config: JitConfig,
    promote_after: u32,
    calls: AtomicU32,
    tier2: OnceLock<Arc<LazyCompiledProgram>>,
}

impl TieredProgram {
    fn maybe_tier2(&self) -> Option<&Arc<LazyCompiledProgram>> {
        if let Some(t2) = self.tier2.get() {
            return Some(t2);
        }
        let prev = self.calls.fetch_add(1, Ordering::Relaxed);
        if prev >= self.promote_after {
            let t2 = self.tier2.get_or_init(|| {
                let prog = Program {
                    version: self.ast_for_promotion.version,
                    term: self.ast_for_promotion.to_term(0),
                };
                let ir = lower_program(&prog).expect("tier2 lower failed");
                let lazy = compile_lazy_with_isa(
                    ir,
                    self.config,
                    self.isa.clone(),
                    self.slab_pool.clone(),
                    self.lazy_tramps.clone(),
                )
                .expect("tier2 compile failed");
                Arc::new(lazy)
            });
            Some(t2)
        } else {
            None
        }
    }

    pub fn is_promoted(&self) -> bool {
        self.tier2.get().is_some()
    }

    pub fn baseline_stats(&self) -> BaselineStats {
        self.baseline.stats()
    }

    pub fn new_ctx(&self, budget: ExBudget) -> RuntimeCtx {
        self.baseline.new_ctx(budget)
    }

    pub fn execute(&self, budget: ExBudget) -> EvalResult {
        self.execute_with_stats(budget).0
    }

    pub fn execute_with_stats(&self, budget: ExBudget) -> (EvalResult, usize) {
        if let Some(t2) = self.maybe_tier2() {
            t2.execute_with_stats(budget)
        } else {
            self.baseline.execute_with_stats(budget)
        }
    }

    pub fn execute_in_ctx(&self, ctx: &mut RuntimeCtx, budget: ExBudget) -> EvalResult {
        if let Some(t2) = self.maybe_tier2() {
            t2.execute_in_ctx(ctx, budget)
        } else {
            self.baseline.execute_in_ctx(ctx, budget)
        }
    }

    pub fn execute_term(&self, budget: ExBudget) -> Result<Term, EvalError> {
        self.baseline.execute_term(budget)
    }
}

impl JitEngine {
    pub fn new() -> Result<Self, JitCompileError> {
        let isa_none = build_isa("none")?;
        let isa_speed = build_isa("speed")?;
        let slab_pool = Arc::new(SlabPool::new());
        let baseline_stubs = Arc::new(BaselineStubs::new()?);
        let lazy_tramps = Arc::new(LazySharedTramps::new(&*isa_none, slab_pool.clone())?);
        Ok(Self {
            isa_none,
            isa_speed,
            slab_pool,
            baseline_stubs,
            lazy_tramps,
        })
    }

    pub fn compile(
        &self,
        ir: &IrModule,
        config: JitConfig,
    ) -> Result<CompiledProgram, JitCompileError> {
        let isa: &dyn TargetIsa = match config.opt_level {
            OptLevel::None => &*self.isa_none,
            OptLevel::Speed => &*self.isa_speed,
        };
        compile_with_isa(ir, config, isa)
    }

    pub fn compile_lazy(
        &self,
        ir: IrModule,
        config: JitConfig,
    ) -> Result<LazyCompiledProgram, JitCompileError> {
        let isa: Arc<dyn TargetIsa> = match config.opt_level {
            OptLevel::None => self.isa_none.clone(),
            OptLevel::Speed => self.isa_speed.clone(),
        };
        compile_lazy_with_isa(
            ir,
            config,
            isa,
            self.slab_pool.clone(),
            self.lazy_tramps.clone(),
        )
    }

    pub fn compile_baseline(
        &self,
        ast: FlatAst,
        config: JitConfig,
    ) -> Result<BaselineCompiledProgram, JitCompileError> {
        compile_baseline_with_pools(
            ast,
            config,
            self.slab_pool.clone(),
            self.baseline_stubs.clone(),
        )
    }

    pub fn compile_tiered(
        &self,
        ast: FlatAst,
        config: JitConfig,
        promote_after: u32,
    ) -> Result<TieredProgram, JitCompileError> {
        let ast_clone = ast.clone();
        let baseline = self.compile_baseline(ast, config)?;
        let isa: Arc<dyn TargetIsa> = match config.opt_level {
            OptLevel::None => self.isa_none.clone(),
            OptLevel::Speed => self.isa_speed.clone(),
        };
        Ok(TieredProgram {
            ast_for_promotion: ast_clone,
            baseline,
            isa,
            slab_pool: self.slab_pool.clone(),
            lazy_tramps: self.lazy_tramps.clone(),
            config,
            promote_after,
            calls: AtomicU32::new(0),
            tier2: OnceLock::new(),
        })
    }
}

fn build_isa(opt_level: &str) -> Result<Arc<dyn TargetIsa>, JitCompileError> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("opt_level", opt_level)
        .map_err(|e| JitCompileError::new(e.to_string()))?;
    #[cfg(not(debug_assertions))]
    flag_builder
        .set("enable_verifier", "false")
        .map_err(|e| JitCompileError::new(e.to_string()))?;
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| JitCompileError::new(e.to_string()))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| JitCompileError::new(e.to_string()))?;
    flag_builder
        .set("preserve_frame_pointers", "true")
        .map_err(|e| JitCompileError::new(e.to_string()))?;

    let isa_builder = cranelift_native::builder()
        .map_err(|e| JitCompileError::new(format!("native ISA unavailable: {e}")))?;
    isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| JitCompileError::new(e.to_string()))
}

pub fn compile_jit(ir: &IrModule, config: JitConfig) -> Result<CompiledProgram, JitCompileError> {
    let opt = match config.opt_level {
        OptLevel::None => "none",
        OptLevel::Speed => "speed",
    };
    let isa = build_isa(opt)?;
    compile_with_isa(ir, config, &*isa)
}

fn compile_with_isa(
    ir: &IrModule,
    config: JitConfig,
    isa: &dyn TargetIsa,
) -> Result<CompiledProgram, JitCompileError> {
    let t_cg = Instant::now();
    let mut clif_ctx = Context::new();
    let mut fb_ctx = FunctionBuilderContext::new();
    let mut ctrl_plane = ControlPlane::default();
    let mut objs = Vec::with_capacity(ir.functions.len() + 1);
    let mut clif_dump = if config.capture_clif {
        Some(String::new())
    } else {
        None
    };

    for func_ir in &ir.functions {
        let obj = compile_ir_func(
            func_ir,
            isa,
            &mut clif_ctx,
            &mut fb_ctx,
            &mut ctrl_plane,
            config.track_budget,
            None,
            clif_dump.as_mut(),
        )?;
        objs.push(obj);
    }

    let trampoline_idx = objs.len();
    let trampoline = compile_trampoline(
        ir.entry,
        isa,
        &mut clif_ctx,
        &mut fb_ctx,
        &mut ctrl_plane,
        clif_dump.as_mut(),
    )?;
    objs.push(trampoline);
    let apply_tramp_idx = objs.len();
    let apply_tramp = compile_apply_trampoline(isa, &mut clif_ctx, &mut fb_ctx, &mut ctrl_plane)?;
    objs.push(apply_tramp);
    let codegen = t_cg.elapsed();

    let code_bytes: usize = objs.iter().map(|o| o.code.len()).sum();
    let func_count = objs.len();

    let t_link = Instant::now();
    let (memory, entry_addr, apply_tramp_addr) =
        JitMemory::link(objs, trampoline_idx, apply_tramp_idx)?;
    let link = t_link.elapsed();

    let readback_table = ir
        .functions
        .iter()
        .map(|f| {
            f.readback
                .as_ref()
                .map(|rb| (matches!(f.kind, FuncKind::Closure), rb.clone()))
        })
        .collect();

    Ok(CompiledProgram {
        _memory: memory,
        entry_addr,
        apply_tramp_addr,
        constants: ir.constants.clone(),
        track_budget: config.track_budget,
        readback_table,
        clif_ir: clif_dump,
        timings: CompileTimings {
            codegen,
            link,
            code_bytes,
            func_count,
        },
    })
}

fn compile_lazy_with_isa(
    ir: IrModule,
    config: JitConfig,
    isa: Arc<dyn TargetIsa>,
    slab_pool: Arc<SlabPool>,
    lazy_tramps: Arc<LazySharedTramps>,
) -> Result<LazyCompiledProgram, JitCompileError> {
    let t_cg = Instant::now();
    let total_funcs = ir.functions.len();
    let entry_id = ir.entry;
    let constants = ir.constants.clone();
    let readback_table = ir
        .functions
        .iter()
        .map(|f| {
            f.readback
                .as_ref()
                .map(|rb| (matches!(f.kind, FuncKind::Closure), rb.clone()))
        })
        .collect();

    let mut table_vec = Vec::with_capacity(total_funcs);
    for _ in 0..total_funcs {
        table_vec.push(AtomicUsize::new(0));
    }
    let code_table = table_vec.into_boxed_slice();
    let code_table_ptr = code_table.as_ptr() as usize;

    let inner = Box::new(LazyInner {
        code_table,
        constants,
        track_budget: config.track_budget,
        readback_table,
        compiler: Mutex::new(LazyCompiler {
            ir: Arc::new(ir),
            isa: isa.clone(),
            config,
            code_table_ptr,
            inner_ptr: 0,
            clif_ctx: Context::new(),
            fb_ctx: FunctionBuilderContext::new(),
            ctrl_plane: ControlPlane::default(),
            pool: LazyCodePool::new_with_pool(slab_pool),
            compiled_addrs: vec![0; total_funcs],
            compiled_count: 0,
            code_bytes: 0,
            lazy_compile_ns: 0,
        }),
    });
    let inner_ptr = (&*inner as *const LazyInner) as usize;

    let (init_codegen, init_link, entry_addr) = {
        let mut comp = inner.compiler.lock().expect("lazy compiler lock");
        comp.inner_ptr = inner_ptr;
        let LazyCompiler {
            ref ir,
            ref mut clif_ctx,
            ref mut fb_ctx,
            ref mut ctrl_plane,
            ref mut pool,
            ref mut compiled_addrs,
            ref mut compiled_count,
            ref mut code_bytes,
            ..
        } = *comp;

        let entry_obj = compile_ir_func(
            &ir.functions[entry_id as usize],
            &*isa,
            clif_ctx,
            fb_ctx,
            ctrl_plane,
            config.track_budget,
            Some((code_table_ptr, inner_ptr)),
            None,
        )?;
        let cg = t_cg.elapsed();

        let t_link = Instant::now();
        let clo_tramp_addr = lazy_tramps.clo_tramp_addr;
        let del_tramp_addr = lazy_tramps.del_tramp_addr;
        let entry_fn_addr = pool.emit(&entry_obj)?;

        for f in &ir.functions {
            let init_slot = match f.kind {
                FuncKind::Closure => clo_tramp_addr,
                FuncKind::Delay => del_tramp_addr,
                _ => 0,
            };
            inner.code_table[f.id as usize].store(init_slot, Ordering::Relaxed);
        }
        inner.code_table[entry_id as usize].store(entry_fn_addr, Ordering::Release);
        compiled_addrs[entry_id as usize] = entry_fn_addr;
        *compiled_count = 1;
        *code_bytes = entry_obj.code.len();
        let lk = t_link.elapsed();
        (cg, lk, entry_fn_addr)
    };

    Ok(LazyCompiledProgram {
        inner,
        entry_addr,
        c_entry_thunk_addr: lazy_tramps.c_entry_thunk_addr,
        apply_tramp_addr: lazy_tramps.apply_tramp_addr,
        _lazy_tramps: lazy_tramps,
        init_codegen,
        init_link,
        total_funcs,
    })
}

fn make_tail_sig(has_arg: bool) -> Signature {
    let mut sig = Signature::new(CallConv::Tail);
    sig.params.push(AbiParam::new(types::I64)); // ctx
    sig.params.push(AbiParam::new(types::I64)); // env
    if has_arg {
        sig.params.push(AbiParam::new(types::I64)); // arg
    }
    sig.returns.push(AbiParam::new(types::I64));
    sig
}

fn make_loop_sig(arity: usize) -> Signature {
    let mut sig = Signature::new(CallConv::Tail);
    sig.params.push(AbiParam::new(types::I64)); // ctx
    sig.params.push(AbiParam::new(types::I64)); // env
    for _ in 0..arity {
        sig.params.push(AbiParam::new(types::I64));
    }
    sig.returns.push(AbiParam::new(types::I64));
    sig
}

fn make_c_sig(isa: &dyn TargetIsa, nparams: usize, has_ret: bool) -> Signature {
    let mut sig = Signature::new(isa.default_call_conv());
    for _ in 0..nparams {
        sig.params.push(AbiParam::new(types::I64));
    }
    if has_ret {
        sig.returns.push(AbiParam::new(types::I64));
    }
    sig
}

fn compile_trampoline(
    entry_id: FuncId,
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    ctrl_plane: &mut ControlPlane,
    clif_dump: Option<&mut String>,
) -> Result<CompiledObj, JitCompileError> {
    ctx.clear();
    ctx.func.signature = make_c_sig(isa, 2, true);
    let entry_uref = ctx.func.declare_imported_user_function(UserExternalName {
        namespace: 0,
        index: entry_id,
    });
    let entry_sig = ctx.func.import_signature(make_tail_sig(false));
    let entry_ref = ctx.func.import_function(ExtFuncData {
        name: ExternalName::user(entry_uref),
        signature: entry_sig,
        colocated: false,
    });

    {
        let mut b = FunctionBuilder::new(&mut ctx.func, fb_ctx);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        b.seal_block(block);
        let ctx_p = b.block_params(block)[0];
        let env_p = b.block_params(block)[1];
        let call = b.ins().call(entry_ref, &[ctx_p, env_p]);
        let res = b.inst_results(call)[0];
        b.ins().return_(&[res]);
        b.finalize();
    }

    if let Some(buf) = clif_dump {
        use std::fmt::Write as _;
        let _ = writeln!(buf, ";; __uplc_entry\n{}", ctx.func.display());
    }

    let compiled = ctx
        .compile(isa, ctrl_plane)
        .map_err(|e| JitCompileError::new(format!("trampoline compile failed: {}", e.inner)))?;
    let code = compiled.code_buffer().to_vec();
    let relocs = compiled.buffer.relocs().to_vec();
    let user_funcs = ctx
        .func
        .params
        .user_named_funcs()
        .values()
        .cloned()
        .collect();
    Ok(CompiledObj {
        code,
        relocs,
        user_funcs,
    })
}

fn compile_apply_trampoline(
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    ctrl_plane: &mut ControlPlane,
) -> Result<CompiledObj, JitCompileError> {
    ctx.clear();
    ctx.func.signature = make_c_sig(isa, 4, true); // (ctx, code_ptr, env_ptr, arg) -> Val
    let callee_sig = ctx.func.import_signature(make_tail_sig(true));

    {
        let mut b = FunctionBuilder::new(&mut ctx.func, fb_ctx);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        b.seal_block(block);
        let ctx_p = b.block_params(block)[0];
        let code_p = b.block_params(block)[1];
        let env_p = b.block_params(block)[2];
        let arg_p = b.block_params(block)[3];
        let call = b
            .ins()
            .call_indirect(callee_sig, code_p, &[ctx_p, env_p, arg_p]);
        let res = b.inst_results(call)[0];
        b.ins().return_(&[res]);
        b.finalize();
    }

    let compiled = ctx.compile(isa, ctrl_plane).map_err(|e| {
        JitCompileError::new(format!("apply trampoline compile failed: {}", e.inner))
    })?;
    Ok(CompiledObj {
        code: compiled.code_buffer().to_vec(),
        relocs: compiled.buffer.relocs().to_vec(),
        user_funcs: Vec::new(),
    })
}

fn compile_lazy_dispatch_trampoline(
    is_closure: bool,
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    ctrl_plane: &mut ControlPlane,
) -> Result<CompiledObj, JitCompileError> {
    ctx.clear();
    ctx.func.signature = make_tail_sig(is_closure);

    let lazy_uref = ctx.func.declare_imported_user_function(UserExternalName {
        namespace: 1,
        index: RtHelper::LazyCompile as u32,
    });
    let lazy_sig = ctx.func.import_signature(make_c_sig(isa, 2, true));
    let lazy_ref = ctx.func.import_function(ExtFuncData {
        name: ExternalName::user(lazy_uref),
        signature: lazy_sig,
        colocated: false,
    });
    let target_sig = ctx.func.import_signature(make_tail_sig(is_closure));

    {
        let mut b = FunctionBuilder::new(&mut ctx.func, fb_ctx);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        b.seal_block(block);

        let ctx_p = b.block_params(block)[0];
        let env_p = b.block_params(block)[1];
        let arg_p = if is_closure {
            Some(b.block_params(block)[2])
        } else {
            None
        };

        let flags = MemFlags::trusted();
        let meta = b.ins().load(types::I64, flags, env_p, -8);
        let func_id = b.ins().ushr_imm(meta, 32);
        let inner_v = b.ins().load(types::I64, flags, ctx_p, CTX_OFF_LAZY_INNER);
        let call = b.ins().call(lazy_ref, &[inner_v, func_id]);
        let real_fn = b.inst_results(call)[0];
        b.ins().store(flags, real_fn, env_p, -16);

        if let Some(arg) = arg_p {
            b.ins()
                .return_call_indirect(target_sig, real_fn, &[ctx_p, env_p, arg]);
        } else {
            b.ins()
                .return_call_indirect(target_sig, real_fn, &[ctx_p, env_p]);
        }
        b.finalize();
    }

    let (code, relocs) = {
        let compiled = ctx
            .compile(isa, ctrl_plane)
            .map_err(|e| JitCompileError::new(format!("lazy trampoline failed: {}", e.inner)))?;
        (
            compiled.code_buffer().to_vec(),
            compiled.buffer.relocs().to_vec(),
        )
    };
    let user_funcs = ctx
        .func
        .params
        .user_named_funcs()
        .values()
        .cloned()
        .collect();
    Ok(CompiledObj {
        code,
        relocs,
        user_funcs,
    })
}

fn compile_lazy_c_entry_trampoline(
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    ctrl_plane: &mut ControlPlane,
) -> Result<CompiledObj, JitCompileError> {
    ctx.clear();
    ctx.func.signature = make_c_sig(isa, 3, true);
    let entry_sig = ctx.func.import_signature(make_tail_sig(false));

    {
        let mut b = FunctionBuilder::new(&mut ctx.func, fb_ctx);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        b.seal_block(block);
        let ctx_p = b.block_params(block)[0];
        let env_p = b.block_params(block)[1];
        let fn_addr = b.block_params(block)[2];
        let call = b.ins().call_indirect(entry_sig, fn_addr, &[ctx_p, env_p]);
        let res = b.inst_results(call)[0];
        b.ins().return_(&[res]);
        b.finalize();
    }

    let compiled = ctx
        .compile(isa, ctrl_plane)
        .map_err(|e| JitCompileError::new(format!("lazy c entry failed: {}", e.inner)))?;
    Ok(CompiledObj {
        code: compiled.code_buffer().to_vec(),
        relocs: compiled.buffer.relocs().to_vec(),
        user_funcs: Vec::new(),
    })
}

fn compile_ir_func(
    ir_func: &IrFunc,
    isa: &dyn TargetIsa,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    ctrl_plane: &mut ControlPlane,
    track_budget: bool,
    lazy_ctx: Option<(usize, usize)>,
    clif_dump: Option<&mut String>,
) -> Result<CompiledObj, JitCompileError> {
    ctx.clear();
    match ir_func.kind {
        FuncKind::Loop(arity) => {
            ctx.func.signature = make_loop_sig(arity);
        }
        FuncKind::Closure | FuncKind::CaseTarget(_) => {
            ctx.func.signature = make_tail_sig(true);
        }
        FuncKind::Entry | FuncKind::Delay => {
            ctx.func.signature = make_tail_sig(false);
        }
    }

    let closure_sig_ref = ctx.func.import_signature(make_tail_sig(true));
    let delay_sig_ref = ctx.func.import_signature(make_tail_sig(false));

    let mut builder = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry_block = builder.create_block();
    builder.append_block_params_for_function_params(entry_block);
    builder.switch_to_block(entry_block);
    builder.seal_block(entry_block);

    let ctx_val = builder.block_params(entry_block)[0];
    let env_val = builder.block_params(entry_block)[1];

    let mut locals = Vec::with_capacity(ir_func.num_locals as usize);
    for _ in 0..ir_func.num_locals {
        locals.push(builder.declare_var(types::I64));
    }
    let loop_header = match ir_func.kind {
        FuncKind::Closure => {
            let arg = builder.block_params(entry_block)[2];
            if let Some(param_id) = ir_func.param {
                builder.def_var(locals[param_id as usize], arg);
            }
            None
        }
        FuncKind::CaseTarget(arity) => {
            let fields_ptr = builder.block_params(entry_block)[2];
            let flags = MemFlags::trusted();
            for j in 0..arity {
                let f = builder.ins().load(types::I64, flags, fields_ptr, (j * 8) as i32);
                builder.def_var(locals[j], f);
            }
            None
        }
        FuncKind::Loop(arity) => {
            let init_vals: Vec<BlockArg> = (0..arity)
                .map(|j| BlockArg::Value(builder.block_params(entry_block)[2 + j]))
                .collect();
            let lh = builder.create_block();
            for _ in 0..arity {
                builder.append_block_param(lh, types::I64);
            }
            builder.ins().jump(lh, &init_vals);
            builder.switch_to_block(lh);
            for j in 0..arity {
                let p = builder.block_params(lh)[j];
                builder.def_var(locals[j], p);
            }
            Some(lh)
        }
        FuncKind::Entry | FuncKind::Delay => None,
    };

    let mut fc = FnCompiler {
        b: builder,
        isa,
        current_func_id: ir_func.id,
        ctx_val,
        env_val,
        locals,
        track_budget,
        pending_steps: 0,
        lazy_ctx,
        loop_header,
        closure_sig_ref,
        delay_sig_ref,
        loop_sig_refs: HashMap::new(),
        internal_refs: HashMap::new(),
        internal_loop_refs: HashMap::new(),
        rt_refs: HashMap::new(),
        err_block: None,
        oob_block: None,
    };

    if let Some(res) = fc.emit_expr(&ir_func.body, true) {
        fc.flush_steps();
        fc.b.ins().return_(&[res]);
    }
    if let Some(lh) = fc.loop_header {
        fc.b.seal_block(lh);
    }

    fc.finish();

    if let Some(buf) = clif_dump {
        use std::fmt::Write as _;
        let _ = writeln!(buf, ";; fn{} ({:?})\n{}", ir_func.id, ir_func.kind, ctx.func.display());
    }

    let compiled = ctx
        .compile(isa, ctrl_plane)
        .map_err(|e| JitCompileError::new(format!("fn{} compile failed: {}", ir_func.id, e.inner)))?;
    let code = compiled.code_buffer().to_vec();
    let relocs = compiled.buffer.relocs().to_vec();

    let user_funcs = ctx
        .func
        .params
        .user_named_funcs()
        .values()
        .cloned()
        .collect();

    Ok(CompiledObj {
        code,
        relocs,
        user_funcs,
    })
}

struct FnCompiler<'a> {
    b: FunctionBuilder<'a>,
    isa: &'a dyn TargetIsa,
    current_func_id: FuncId,
    ctx_val: cranelift_codegen::ir::Value,
    env_val: cranelift_codegen::ir::Value,
    locals: Vec<Variable>,
    track_budget: bool,
    pending_steps: i64,
    lazy_ctx: Option<(usize, usize)>,
    loop_header: Option<cranelift_codegen::ir::Block>,
    closure_sig_ref: SigRef,
    delay_sig_ref: SigRef,
    loop_sig_refs: HashMap<usize, SigRef>,
    internal_refs: HashMap<FuncId, FuncRef>,
    internal_loop_refs: HashMap<FuncId, FuncRef>,
    rt_refs: HashMap<RtHelper, FuncRef>,
    err_block: Option<cranelift_codegen::ir::Block>,
    oob_block: Option<cranelift_codegen::ir::Block>,
}

impl<'a> FnCompiler<'a> {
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
    fn finish(mut self) {
        if let Some(blk) = self.err_block {
            self.b.switch_to_block(blk);
            self.b.seal_block(blk);
            let err_val = self.b.ins().iconst(types::I64, VAL_ERR as i64);
            self.b.ins().return_(&[err_val]);
        }
        if let Some(blk) = self.oob_block {
            self.b.switch_to_block(blk);
            self.b.seal_block(blk);
            let fref = self.rt_ref(RtHelper::OutOfBudget, 1, true);
            let call = self.b.ins().call(fref, &[self.ctx_val]);
            let res = self.b.inst_results(call)[0];
            self.b.ins().return_(&[res]);
        }
        self.b.finalize();
    }

    fn err_ret_block(&mut self) -> cranelift_codegen::ir::Block {
        if let Some(blk) = self.err_block {
            blk
        } else {
            let blk = self.b.create_block();
            self.err_block = Some(blk);
            blk
        }
    }

    fn out_of_budget_block(&mut self) -> cranelift_codegen::ir::Block {
        if let Some(blk) = self.oob_block {
            blk
        } else {
            let blk = self.b.create_block();
            self.oob_block = Some(blk);
            blk
        }
    }

    fn loop_sig_ref(&mut self, arity: usize) -> SigRef {
        if let Some(&s) = self.loop_sig_refs.get(&arity) {
            return s;
        }
        let s = self.b.func.import_signature(make_loop_sig(arity));
        self.loop_sig_refs.insert(arity, s);
        s
    }

    fn internal_loop_ref(&mut self, func_id: FuncId, arity: usize) -> FuncRef {
        if let Some(&fref) = self.internal_loop_refs.get(&func_id) {
            return fref;
        }
        let uref = self.b.func.declare_imported_user_function(UserExternalName {
            namespace: 0,
            index: func_id,
        });
        let sig = self.loop_sig_ref(arity);
        let fref = self.b.func.import_function(ExtFuncData {
            name: ExternalName::user(uref),
            signature: sig,
            colocated: false,
        });
        self.internal_loop_refs.insert(func_id, fref);
        fref
    }

    fn emit_closure_code_ptr(&mut self, func_id: FuncId, is_closure: bool) -> cranelift_codegen::ir::Value {
        if let Some((code_table_ptr, _)) = self.lazy_ctx {
            let slot_addr = code_table_ptr + (func_id as usize) * std::mem::size_of::<usize>();
            let slot_ptr = self.b.ins().iconst(types::I64, slot_addr as i64);
            self.b.ins().load(types::I64, MemFlags::trusted(), slot_ptr, 0)
        } else {
            let fref = self.internal_func_ref(func_id, is_closure);
            self.b.ins().func_addr(types::I64, fref)
        }
    }

    fn emit_env_alloc(&mut self, captures: &[VarRef]) -> cranelift_codegen::ir::Value {
        if captures.is_empty() {
            return self.b.ins().iconst(types::I64, 0);
        }
        let cap_vals: Vec<_> = captures.iter().map(|c| self.emit_var_ref(*c)).collect();
        let ep = self.emit_bump_alloc(cap_vals.len() * 8);
        let flags = MemFlags::trusted();
        for (idx, cv) in cap_vals.into_iter().enumerate() {
            self.b.ins().store(flags, cv, ep, (idx * 8) as i32);
        }
        ep
    }

    fn emit_call_func(
        &mut self,
        func_id: FuncId,
        sig_ref: SigRef,
        is_closure_3arg: Option<bool>,
        loop_arity: Option<usize>,
        args: &[cranelift_codegen::ir::Value],
        in_tail: bool,
        guaranteed_compiled: bool,
    ) -> Option<cranelift_codegen::ir::Value> {
        if let Some((code_table_ptr, inner_ptr)) = self.lazy_ctx {
            let slot_addr = code_table_ptr + (func_id as usize) * std::mem::size_of::<usize>();
            let slot_ptr = self.b.ins().iconst(types::I64, slot_addr as i64);
            let loaded_fn = self.b.ins().load(types::I64, MemFlags::trusted(), slot_ptr, 0);
            let fn_ptr = if guaranteed_compiled {
                loaded_fn
            } else {
                let is_null = self.b.ins().icmp_imm(IntCC::Equal, loaded_fn, 0);
                let compile_blk = self.b.create_block();
                let ready_blk = self.b.create_block();
                self.b.append_block_param(ready_blk, types::I64);
                self.b
                    .ins()
                    .brif(is_null, compile_blk, &[], ready_blk, &[BlockArg::Value(loaded_fn)]);

                self.b.switch_to_block(compile_blk);
                self.b.seal_block(compile_blk);
                let lazy_ref = self.rt_ref(RtHelper::LazyCompile, 2, true);
                let inner_v = self.b.ins().iconst(types::I64, inner_ptr as i64);
                let fid_v = self.b.ins().iconst(types::I64, func_id as i64);
                let c = self.b.ins().call(lazy_ref, &[inner_v, fid_v]);
                let compiled_fn = self.b.inst_results(c)[0];
                self.b
                    .ins()
                    .jump(ready_blk, &[BlockArg::Value(compiled_fn)]);

                self.b.switch_to_block(ready_blk);
                self.b.seal_block(ready_blk);
                self.b.block_params(ready_blk)[0]
            };
            if in_tail {
                self.b.ins().return_call_indirect(sig_ref, fn_ptr, args);
                None
            } else {
                let call = self.b.ins().call_indirect(sig_ref, fn_ptr, args);
                let res = self.b.inst_results(call)[0];
                self.emit_err_check(res);
                Some(res)
            }
        } else {
            let fref = if let Some(arity) = loop_arity {
                self.internal_loop_ref(func_id, arity)
            } else {
                self.internal_func_ref(func_id, is_closure_3arg.unwrap_or(true))
            };
            if in_tail {
                self.b.ins().return_call(fref, args);
                None
            } else {
                let call = self.b.ins().call(fref, args);
                let res = self.b.inst_results(call)[0];
                self.emit_err_check(res);
                Some(res)
            }
        }
    }

    fn internal_func_ref(&mut self, func_id: FuncId, is_closure: bool) -> FuncRef {
        if let Some(&fref) = self.internal_refs.get(&func_id) {
            return fref;
        }
        let uref = self.b.func.declare_imported_user_function(UserExternalName {
            namespace: 0,
            index: func_id,
        });
        let sig = if is_closure {
            self.closure_sig_ref
        } else {
            self.delay_sig_ref
        };
        let fref = self.b.func.import_function(ExtFuncData {
            name: ExternalName::user(uref),
            signature: sig,
            colocated: false,
        });
        self.internal_refs.insert(func_id, fref);
        fref
    }

    fn rt_ref(&mut self, helper: RtHelper, nparams: usize, has_ret: bool) -> FuncRef {
        if let Some(&fref) = self.rt_refs.get(&helper) {
            return fref;
        }
        let uref = self.b.func.declare_imported_user_function(UserExternalName {
            namespace: 1,
            index: helper as u32,
        });
        let sig = self.b.func.import_signature(make_c_sig(self.isa, nparams, has_ret));
        let fref = self.b.func.import_function(ExtFuncData {
            name: ExternalName::user(uref),
            signature: sig,
            colocated: false,
        });
        self.rt_refs.insert(helper, fref);
        fref
    }

    fn emit_err_check(&mut self, val: cranelift_codegen::ir::Value) {
        let is_err = self.b.ins().icmp_imm(IntCC::Equal, val, VAL_ERR as i64);
        let err_blk = self.err_ret_block();
        let ok_blk = self.b.create_block();
        self.b.ins().brif(is_err, err_blk, &[], ok_blk, &[]);
        self.b.switch_to_block(ok_blk);
        self.b.seal_block(ok_blk);
    }

    fn emit_charge_budget(&mut self, cpu: i64, mem: i64) {
        if !self.track_budget || (cpu == 0 && mem == 0) {
            return;
        }
        let flags = MemFlags::trusted();
        let cpu_rem = self.b.ins().load(types::I64, flags, self.ctx_val, CTX_OFF_CPU_BUDGET);
        let new_cpu = self.b.ins().iadd_imm(cpu_rem, -cpu);
        self.b.ins().store(flags, new_cpu, self.ctx_val, CTX_OFF_CPU_BUDGET);

        let mem_rem = self.b.ins().load(types::I64, flags, self.ctx_val, CTX_OFF_MEM_BUDGET);
        let new_mem = self.b.ins().iadd_imm(mem_rem, -mem);
        self.b.ins().store(flags, new_mem, self.ctx_val, CTX_OFF_MEM_BUDGET);

        let cpu_neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, new_cpu, 0);
        let mem_neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, new_mem, 0);
        let oob = self.b.ins().bor(cpu_neg, mem_neg);
        let oob_blk = self.out_of_budget_block();
        let ok_blk = self.b.create_block();
        self.b.ins().brif(oob, oob_blk, &[], ok_blk, &[]);
        self.b.switch_to_block(ok_blk);
        self.b.seal_block(ok_blk);
    }

    fn emit_bump_alloc(&mut self, bytes: usize) -> cranelift_codegen::ir::Value {
        let aligned = ((bytes + 7) & !7) as i64;
        let flags = MemFlags::trusted();
        let ptr = self.b.ins().load(types::I64, flags, self.ctx_val, CTX_OFF_BUMP_PTR);
        let end = self.b.ins().load(types::I64, flags, self.ctx_val, CTX_OFF_BUMP_END);
        let next = self.b.ins().iadd_imm(ptr, aligned);
        let fits = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, next, end);

        let fast_blk = self.b.create_block();
        let slow_blk = self.b.create_block();
        let merge_blk = self.b.create_block();
        self.b.append_block_param(merge_blk, types::I64);

        self.b.ins().brif(fits, fast_blk, &[], slow_blk, &[]);

        self.b.switch_to_block(fast_blk);
        self.b.seal_block(fast_blk);
        self.b.ins().store(flags, next, self.ctx_val, CTX_OFF_BUMP_PTR);
        self.b.ins().jump(merge_blk, &[BlockArg::Value(ptr)]);

        self.b.switch_to_block(slow_blk);
        self.b.seal_block(slow_blk);
        let alloc_ref = self.rt_ref(RtHelper::AllocSlow, 2, true);
        let bytes_val = self.b.ins().iconst(types::I64, aligned);
        let call = self.b.ins().call(alloc_ref, &[self.ctx_val, bytes_val]);
        let slow_ptr = self.b.inst_results(call)[0];
        self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_ptr)]);

        self.b.switch_to_block(merge_blk);
        self.b.seal_block(merge_blk);
        self.b.block_params(merge_blk)[0]
    }

    fn emit_var_ref(&mut self, v: VarRef) -> cranelift_codegen::ir::Value {
        match v {
            VarRef::Local(id) => self.b.use_var(self.locals[id as usize]),
            VarRef::Env(slot) => {
                let flags = MemFlags::trusted();
                self.b.ins().load(types::I64, flags, self.env_val, (slot * 8) as i32)
            }
        }
    }

    fn emit_type_error(&mut self, code: i64) -> Option<cranelift_codegen::ir::Value> {
        let fref = self.rt_ref(RtHelper::TypeError, 2, true);
        let code_v = self.b.ins().iconst(types::I64, code);
        let call = self.b.ins().call(fref, &[self.ctx_val, code_v]);
        let res = self.b.inst_results(call)[0];
        self.b.ins().return_(&[res]);
        None
    }

    fn emit_expr(&mut self, expr: &IrExpr, in_tail: bool) -> Option<cranelift_codegen::ir::Value> {
        match expr {
            IrExpr::Var(v) => {
                self.add_steps(1);
                Some(self.emit_var_ref(*v))
            }
            IrExpr::Fixnum(n) => {
                self.add_steps(1);
                Some(self.b.ins().iconst(types::I64, (*n << 1) as i64))
            }
            IrExpr::Bool(b_val) => {
                self.add_steps(1);
                let raw = if *b_val { VAL_TRUE } else { VAL_FALSE };
                Some(self.b.ins().iconst(types::I64, raw as i64))
            }
            IrExpr::Unit => {
                self.add_steps(1);
                Some(self.b.ins().iconst(types::I64, VAL_UNIT as i64))
            }
            IrExpr::Const(id) => {
                self.add_steps(1);
                let fref = self.rt_ref(RtHelper::Const, 2, true);
                let idx_v = self.b.ins().iconst(types::I64, *id as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, idx_v]);
                Some(self.b.inst_results(call)[0])
            }
            IrExpr::Error => {
                self.add_steps(1);
                self.flush_steps();
                let fref = self.rt_ref(RtHelper::Error, 1, true);
                let call = self.b.ins().call(fref, &[self.ctx_val]);
                let res = self.b.inst_results(call)[0];
                self.b.ins().return_(&[res]);
                None
            }
            IrExpr::UnboundVar(_) => {
                self.add_steps(1);
                self.flush_steps();
                self.emit_type_error(7)
            }
            IrExpr::BuiltinVal(b_kind) => {
                self.add_steps(1);
                let fref = self.rt_ref(RtHelper::MakeBuiltin, 2, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid]);
                Some(self.b.inst_results(call)[0])
            }
            IrExpr::MakeClosure { func_id, captures } => {
                let cap_vals: Vec<_> = captures.iter().map(|c| self.emit_var_ref(*c)).collect();
                let bytes = CLOSURE_HEADER_SIZE + cap_vals.len() * 8;
                let ptr = self.emit_bump_alloc(bytes);
                let code_ptr = self.emit_closure_code_ptr(*func_id, true);
                let flags = MemFlags::trusted();
                self.b.ins().store(flags, code_ptr, ptr, 0);
                let meta = ((*func_id as u64) << 32) | (cap_vals.len() as u64);
                let len_v = self.b.ins().iconst(types::I64, meta as i64);
                self.b.ins().store(flags, len_v, ptr, 8);
                for (i, cv) in cap_vals.into_iter().enumerate() {
                    self.b.ins().store(flags, cv, ptr, (CLOSURE_HEADER_SIZE + i * 8) as i32);
                }
                self.add_steps(1);
                Some(self.b.ins().bor_imm(ptr, TAG_CLOSURE as i64))
            }
            IrExpr::MakeDelay { func_id, captures } => {
                let cap_vals: Vec<_> = captures.iter().map(|c| self.emit_var_ref(*c)).collect();
                let bytes = DELAY_HEADER_SIZE + cap_vals.len() * 8;
                let ptr = self.emit_bump_alloc(bytes);
                let code_ptr = self.emit_closure_code_ptr(*func_id, false);
                let flags = MemFlags::trusted();
                self.b.ins().store(flags, code_ptr, ptr, 0);
                let meta = ((*func_id as u64) << 32) | (cap_vals.len() as u64);
                let len_v = self.b.ins().iconst(types::I64, meta as i64);
                self.b.ins().store(flags, len_v, ptr, 8);
                for (i, cv) in cap_vals.into_iter().enumerate() {
                    self.b.ins().store(flags, cv, ptr, (DELAY_HEADER_SIZE + i * 8) as i32);
                }
                self.add_steps(1);
                Some(self.b.ins().bor_imm(ptr, TAG_DELAY as i64))
            }
            IrExpr::Let {
                local,
                rhs,
                body,
                steps,
            } => {
                let rhs_val = self.emit_expr(rhs, false)?;
                self.add_steps(*steps as i64);
                self.b.def_var(self.locals[*local as usize], rhs_val);
                self.emit_expr(body, in_tail)
            }
            IrExpr::AddSteps { steps, inner } => {
                self.add_steps(*steps as i64);
                self.emit_expr(inner, in_tail)
            }
            IrExpr::Apply { func, arg } => {
                let f_val = self.emit_expr(func, false)?;
                let a_val = self.emit_expr(arg, false)?;
                self.add_steps(2);
                self.flush_steps();
                self.emit_apply_vals(f_val, a_val, in_tail)
            }
            IrExpr::Force { expr } => {
                let d_val = self.emit_expr(expr, false)?;
                self.add_steps(2);
                self.flush_steps();
                self.emit_force_val(d_val, in_tail)
            }
            IrExpr::SaturatedBuiltin {
                builtin,
                args,
                steps,
            } => {
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.emit_expr(a, false)?);
                }
                let (b_cpu, b_mem) = cost::builtin_cost(*builtin);
                let total_steps = self.take_steps() + (*steps as i64);
                if self.track_budget {
                    self.emit_charge_budget(
                        total_steps * cost::STEP_CPU + b_cpu,
                        total_steps * cost::STEP_MEM + b_mem,
                    );
                }
                Some(self.emit_saturated_builtin(*builtin, &arg_vals))
            }
            IrExpr::IfThenElse {
                cond,
                then_branch,
                else_branch,
                steps,
            } => {
                let c_val = self.emit_expr(cond, false)?;
                let (b_cpu, b_mem) = cost::builtin_cost(Builtin::IfThenElse);
                let total_steps = self.take_steps() + (*steps as i64);
                if self.track_budget {
                    self.emit_charge_budget(
                        total_steps * cost::STEP_CPU + b_cpu,
                        total_steps * cost::STEP_MEM + b_mem,
                    );
                }
                let is_true = self.b.ins().icmp_imm(IntCC::Equal, c_val, VAL_TRUE as i64);
                let then_blk = self.b.create_block();
                let check_false_blk = self.b.create_block();
                let else_blk = self.b.create_block();
                let err_blk = self.b.create_block();
                let merge_blk = if !in_tail {
                    let blk = self.b.create_block();
                    self.b.append_block_param(blk, types::I64);
                    Some(blk)
                } else {
                    None
                };

                self.b.ins().brif(is_true, then_blk, &[], check_false_blk, &[]);

                self.b.switch_to_block(check_false_blk);
                self.b.seal_block(check_false_blk);
                let is_false = self.b.ins().icmp_imm(IntCC::Equal, c_val, VAL_FALSE as i64);
                self.b.ins().brif(is_false, else_blk, &[], err_blk, &[]);

                self.b.switch_to_block(err_blk);
                self.b.seal_block(err_blk);
                self.emit_type_error(1);

                self.b.switch_to_block(then_blk);
                self.b.seal_block(then_blk);
                let then_res = self.emit_expr(then_branch, in_tail);
                let mut merged = false;
                if let Some(v) = then_res {
                    self.flush_steps();
                    if let Some(mb) = merge_blk {
                        self.b.ins().jump(mb, &[BlockArg::Value(v)]);
                        merged = true;
                    } else {
                        self.b.ins().return_(&[v]);
                    }
                }

                self.b.switch_to_block(else_blk);
                self.b.seal_block(else_blk);
                let else_res = self.emit_expr(else_branch, in_tail);
                if let Some(v) = else_res {
                    self.flush_steps();
                    if let Some(mb) = merge_blk {
                        self.b.ins().jump(mb, &[BlockArg::Value(v)]);
                        merged = true;
                    } else {
                        self.b.ins().return_(&[v]);
                    }
                }

                if let (Some(mb), true) = (merge_blk, merged) {
                    self.b.switch_to_block(mb);
                    self.b.seal_block(mb);
                    Some(self.b.block_params(mb)[0])
                } else {
                    None
                }
            }
            IrExpr::ChooseList {
                list,
                nil_branch,
                cons_branch,
                steps,
            } => {
                let l_val = self.emit_expr(list, false)?;
                let (b_cpu, b_mem) = cost::builtin_cost(Builtin::ChooseList);
                let total_steps = self.take_steps() + (*steps as i64);
                if self.track_budget {
                    self.emit_charge_budget(
                        total_steps * cost::STEP_CPU + b_cpu,
                        total_steps * cost::STEP_MEM + b_mem,
                    );
                }

                let tag = self.b.ins().band_imm(l_val, TAG_MASK as i64);
                let is_heap = self.b.ins().icmp_imm(IntCC::Equal, tag, TAG_HEAP as i64);
                let check_hdr_blk = self.b.create_block();
                let check_head_blk = self.b.create_block();
                let nil_blk = self.b.create_block();
                let cons_blk = self.b.create_block();
                let err_blk = self.b.create_block();
                let merge_blk = if !in_tail {
                    let blk = self.b.create_block();
                    self.b.append_block_param(blk, types::I64);
                    Some(blk)
                } else {
                    None
                };

                self.b.ins().brif(is_heap, check_hdr_blk, &[], err_blk, &[]);

                self.b.switch_to_block(check_hdr_blk);
                self.b.seal_block(check_hdr_blk);
                let obj_ptr = self.b.ins().iadd_imm(l_val, -(TAG_HEAP as i64));
                let flags = MemFlags::trusted();
                let hdr = self.b.ins().load(types::I64, flags, obj_ptr, 0);
                let is_list = self.b.ins().icmp_imm(IntCC::Equal, hdr, HEAP_LIST as i64);
                self.b.ins().brif(is_list, check_head_blk, &[], err_blk, &[]);

                self.b.switch_to_block(check_head_blk);
                self.b.seal_block(check_head_blk);
                let head_off = std::mem::offset_of!(ListObj, head) as i32;
                let head_ptr = self.b.ins().load(types::I64, flags, obj_ptr, head_off);
                let is_nil = self.b.ins().icmp_imm(IntCC::Equal, head_ptr, 0);
                self.b.ins().brif(is_nil, nil_blk, &[], cons_blk, &[]);

                self.b.switch_to_block(err_blk);
                self.b.seal_block(err_blk);
                self.emit_type_error(2);

                let mut merged = false;
                self.b.switch_to_block(nil_blk);
                self.b.seal_block(nil_blk);
                if let Some(v) = self.emit_expr(nil_branch, in_tail) {
                    self.flush_steps();
                    if let Some(mb) = merge_blk {
                        self.b.ins().jump(mb, &[BlockArg::Value(v)]);
                        merged = true;
                    } else {
                        self.b.ins().return_(&[v]);
                    }
                }

                self.b.switch_to_block(cons_blk);
                self.b.seal_block(cons_blk);
                if let Some(v) = self.emit_expr(cons_branch, in_tail) {
                    self.flush_steps();
                    if let Some(mb) = merge_blk {
                        self.b.ins().jump(mb, &[BlockArg::Value(v)]);
                        merged = true;
                    } else {
                        self.b.ins().return_(&[v]);
                    }
                }

                if let (Some(mb), true) = (merge_blk, merged) {
                    self.b.switch_to_block(mb);
                    self.b.seal_block(mb);
                    Some(self.b.block_params(mb)[0])
                } else {
                    None
                }
            }
            IrExpr::Constr { tag, fields } => {
                let mut field_vals = Vec::with_capacity(fields.len());
                for f in fields {
                    field_vals.push(self.emit_expr(f, false)?);
                }
                self.add_steps(1);
                let bytes = CONSTR_HEADER_SIZE + field_vals.len() * 8;
                let ptr = self.emit_bump_alloc(bytes);
                let flags = MemFlags::trusted();
                let hdr = self.b.ins().iconst(types::I64, HEAP_CONSTR as i64);
                let tag_v = self.b.ins().iconst(types::I64, *tag as i64);
                let len_v = self.b.ins().iconst(types::I64, field_vals.len() as i64);
                self.b.ins().store(flags, hdr, ptr, 0);
                self.b.ins().store(flags, tag_v, ptr, 8);
                self.b.ins().store(flags, len_v, ptr, 16);
                for (i, fv) in field_vals.into_iter().enumerate() {
                    self.b.ins().store(flags, fv, ptr, (CONSTR_HEADER_SIZE + i * 8) as i32);
                }
                Some(self.b.ins().bor_imm(ptr, TAG_HEAP as i64))
            }
            IrExpr::Case {
                scrutinee,
                branches,
            } => {
                let (obj_ptr, fields_len, merge_blk, branch_blks) =
                    self.emit_case_prologue(scrutinee, branches.len(), in_tail)?;
                let mut any_merged = false;
                for (branch, bblk) in branches.iter().zip(branch_blks.into_iter()) {
                    self.b.switch_to_block(bblk);
                    self.b.seal_block(bblk);

                    if let Some(direct) = &branch.direct {
                        let k = direct.arity as i64;
                        let eq_k = self.b.ins().icmp_imm(IntCC::Equal, fields_len, k);
                        let direct_blk = self.b.create_block();
                        let fallback_blk = self.b.create_block();
                        self.b.ins().brif(eq_k, direct_blk, &[], fallback_blk, &[]);

                        self.b.switch_to_block(direct_blk);
                        self.b.seal_block(direct_blk);
                        self.add_steps(2 * k);
                        self.flush_steps();

                        let env_ptr = self.emit_env_alloc(&direct.captures);
                        let fields_ptr = self.b.ins().iadd_imm(obj_ptr, CONSTR_HEADER_SIZE as i64);
                        if let Some(res) = self.emit_call_func(
                            direct.func_id,
                            self.closure_sig_ref,
                            Some(true),
                            None,
                            &[self.ctx_val, env_ptr, fields_ptr],
                            in_tail,
                            false,
                        ) {
                            let mb = merge_blk.unwrap();
                            self.b.ins().jump(mb, &[BlockArg::Value(res)]);
                            any_merged = true;
                        }

                        self.b.switch_to_block(fallback_blk);
                        self.b.seal_block(fallback_blk);
                        if self.emit_case_fallback(&branch.fallback, obj_ptr, fields_len, in_tail, merge_blk) {
                            any_merged = true;
                        }
                    } else if self.emit_case_fallback(&branch.fallback, obj_ptr, fields_len, in_tail, merge_blk) {
                        any_merged = true;
                    }
                }

                if let (Some(mb), true) = (merge_blk, any_merged) {
                    self.b.switch_to_block(mb);
                    self.b.seal_block(mb);
                    Some(self.b.block_params(mb)[0])
                } else {
                    None
                }
            }
            IrExpr::InlineCase {
                scrutinee,
                branches,
            } => {
                let (obj_ptr, fields_len, merge_blk, branch_blks) =
                    self.emit_case_prologue(scrutinee, branches.len(), in_tail)?;
                let flags = MemFlags::trusted();
                let mut any_merged = false;
                for (branch, bblk) in branches.iter().zip(branch_blks.into_iter()) {
                    self.b.switch_to_block(bblk);
                    self.b.seal_block(bblk);

                    let k = branch.field_locals.len() as i64;
                    let eq_k = self.b.ins().icmp_imm(IntCC::Equal, fields_len, k);
                    let direct_blk = self.b.create_block();
                    let fallback_blk = self.b.create_block();
                    self.b.ins().brif(eq_k, direct_blk, &[], fallback_blk, &[]);

                    self.b.switch_to_block(direct_blk);
                    self.b.seal_block(direct_blk);
                    if k > 0 {
                        self.add_steps(2 * k);
                        for (j, &loc) in branch.field_locals.iter().enumerate() {
                            let fv = self.b.ins().load(
                                types::I64,
                                flags,
                                obj_ptr,
                                (CONSTR_HEADER_SIZE + j * 8) as i32,
                            );
                            self.b.def_var(self.locals[loc as usize], fv);
                        }
                    }
                    if let Some(v) = self.emit_expr(&branch.body, in_tail) {
                        self.flush_steps();
                        if let Some(mb) = merge_blk {
                            self.b.ins().jump(mb, &[BlockArg::Value(v)]);
                            any_merged = true;
                        } else {
                            self.b.ins().return_(&[v]);
                        }
                    }

                    self.b.switch_to_block(fallback_blk);
                    self.b.seal_block(fallback_blk);
                    if let Some(fb) = &branch.fallback {
                        if self.emit_case_fallback(fb, obj_ptr, fields_len, in_tail, merge_blk) {
                            any_merged = true;
                        }
                    } else {
                        self.emit_type_error(4);
                    }
                }

                if let (Some(mb), true) = (merge_blk, any_merged) {
                    self.b.switch_to_block(mb);
                    self.b.seal_block(mb);
                    Some(self.b.block_params(mb)[0])
                } else {
                    None
                }
            }
            IrExpr::CallCaseTarget {
                func_id,
                env_captures,
                arg_vars,
            } => {
                self.flush_steps();
                let flags = MemFlags::trusted();
                let env_ptr = self.emit_env_alloc(env_captures);
                let arg_vals: Vec<_> = arg_vars.iter().map(|v| self.emit_var_ref(*v)).collect();
                let fields_ptr = self.emit_bump_alloc(arg_vals.len() * 8);
                for (idx, av) in arg_vals.into_iter().enumerate() {
                    self.b.ins().store(flags, av, fields_ptr, (idx * 8) as i32);
                }
                self.emit_call_func(
                    *func_id,
                    self.closure_sig_ref,
                    Some(true),
                    None,
                    &[self.ctx_val, env_ptr, fields_ptr],
                    in_tail,
                    false,
                )
            }
            IrExpr::LoopContinue { args, steps } => {
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.emit_expr(a, false)?);
                }
                self.add_steps(*steps as i64);
                self.flush_steps();
                let lh = self.loop_header.expect("LoopContinue outside Loop");
                let bargs: Vec<BlockArg> = arg_vals.into_iter().map(BlockArg::Value).collect();
                self.b.ins().jump(lh, &bargs);
                None
            }
            IrExpr::CallLoop {
                func_id,
                env_captures,
                self_call,
                args,
                steps,
            } => {
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.emit_expr(a, false)?);
                }
                self.add_steps(*steps as i64);
                self.flush_steps();
                let env_ptr = if *self_call {
                    self.env_val
                } else {
                    self.emit_env_alloc(env_captures)
                };
                let arity = arg_vals.len();
                let sig_ref = self.loop_sig_ref(arity);
                let mut call_args = Vec::with_capacity(2 + arity);
                call_args.push(self.ctx_val);
                call_args.push(env_ptr);
                call_args.extend(arg_vals);
                self.emit_call_func(
                    *func_id,
                    sig_ref,
                    None,
                    Some(arity),
                    &call_args,
                    in_tail,
                    *func_id == self.current_func_id,
                )
            }
        }
    }

    fn emit_case_prologue(
        &mut self,
        scrutinee: &IrExpr,
        n_branches: usize,
        in_tail: bool,
    ) -> Option<(
        cranelift_codegen::ir::Value,
        cranelift_codegen::ir::Value,
        Option<cranelift_codegen::ir::Block>,
        Vec<cranelift_codegen::ir::Block>,
    )> {
        let s_val = self.emit_expr(scrutinee, false)?;
        self.add_steps(1);
        self.flush_steps();

        let tag = self.b.ins().band_imm(s_val, TAG_MASK as i64);
        let is_heap = self.b.ins().icmp_imm(IntCC::Equal, tag, TAG_HEAP as i64);
        let check_hdr_blk = self.b.create_block();
        let coerce_blk = self.b.create_block();
        let dispatch_blk = self.b.create_block();
        self.b.append_block_param(dispatch_blk, types::I64);
        let err_oob = self.b.create_block();

        self.b.ins().brif(is_heap, check_hdr_blk, &[], coerce_blk, &[]);

        self.b.switch_to_block(check_hdr_blk);
        self.b.seal_block(check_hdr_blk);
        let fast_ptr = self.b.ins().iadd_imm(s_val, -(TAG_HEAP as i64));
        let flags = MemFlags::trusted();
        let hdr = self.b.ins().load(types::I64, flags, fast_ptr, 0);
        let is_constr = self.b.ins().icmp_imm(IntCC::Equal, hdr, HEAP_CONSTR as i64);
        self.b.ins().brif(
            is_constr,
            dispatch_blk,
            &[BlockArg::Value(fast_ptr)],
            coerce_blk,
            &[],
        );

        self.b.switch_to_block(coerce_blk);
        self.b.seal_block(coerce_blk);
        let coerce_ref = self.rt_ref(RtHelper::CaseCoerce, 3, true);
        let n_branches_v = self.b.ins().iconst(types::I64, n_branches as i64);
        let call = self.b.ins().call(coerce_ref, &[self.ctx_val, s_val, n_branches_v]);
        let coerced_val = self.b.inst_results(call)[0];
        self.emit_err_check(coerced_val);
        let coerced_ptr = self.b.ins().iadd_imm(coerced_val, -(TAG_HEAP as i64));
        self.b.ins().jump(dispatch_blk, &[BlockArg::Value(coerced_ptr)]);

        self.b.switch_to_block(dispatch_blk);
        self.b.seal_block(dispatch_blk);
        let obj_ptr = self.b.block_params(dispatch_blk)[0];

        if n_branches == 0 {
            self.emit_type_error(4);
            return None;
        }

        let ctor_tag = self.b.ins().load(types::I64, flags, obj_ptr, 8);
        let fields_len = self.b.ins().load(types::I64, flags, obj_ptr, 16);

        let merge_blk = if !in_tail {
            let blk = self.b.create_block();
            self.b.append_block_param(blk, types::I64);
            Some(blk)
        } else {
            None
        };

        let mut branch_blks = Vec::with_capacity(n_branches);
        for _ in 0..n_branches {
            branch_blks.push(self.b.create_block());
        }

        for (i, bblk) in branch_blks.iter().enumerate() {
            let is_i = self.b.ins().icmp_imm(IntCC::Equal, ctor_tag, i as i64);
            let next_chk = if i + 1 < n_branches {
                self.b.create_block()
            } else {
                err_oob
            };
            self.b.ins().brif(is_i, *bblk, &[], next_chk, &[]);
            if i + 1 < n_branches {
                self.b.switch_to_block(next_chk);
                self.b.seal_block(next_chk);
            }
        }

        self.b.switch_to_block(err_oob);
        self.b.seal_block(err_oob);
        self.emit_type_error(4);

        Some((obj_ptr, fields_len, merge_blk, branch_blks))
    }

    fn emit_case_fallback(
        &mut self,
        fallback_expr: &IrExpr,
        obj_ptr: cranelift_codegen::ir::Value,
        fields_len: cranelift_codegen::ir::Value,
        in_tail: bool,
        merge_blk: Option<cranelift_codegen::ir::Block>,
    ) -> bool {
        let Some(b_val) = self.emit_expr(fallback_expr, false) else {
            return false;
        };
        self.flush_steps();
        let is_zero = self.b.ins().icmp_imm(IntCC::Equal, fields_len, 0);
        let zero_blk = self.b.create_block();
        let loop_head = self.b.create_block();
        self.b.append_block_param(loop_head, types::I64); // idx
        self.b.append_block_param(loop_head, types::I64); // cur_fn

        let zero_idx = self.b.ins().iconst(types::I64, 0);
        self.b.ins().brif(
            is_zero,
            zero_blk,
            &[],
            loop_head,
            &[BlockArg::Value(zero_idx), BlockArg::Value(b_val)],
        );

        let mut merged = false;
        self.b.switch_to_block(zero_blk);
        self.b.seal_block(zero_blk);
        if in_tail {
            self.b.ins().return_(&[b_val]);
        } else if let Some(mb) = merge_blk {
            self.b.ins().jump(mb, &[BlockArg::Value(b_val)]);
            merged = true;
        }

        // Loop body
        self.b.switch_to_block(loop_head);
        let idx_v = self.b.block_params(loop_head)[0];
        let cur_fn = self.b.block_params(loop_head)[1];
        let fields_base = self.b.ins().iadd_imm(obj_ptr, CONSTR_HEADER_SIZE as i64);
        let off = self.b.ins().imul_imm(idx_v, 8);
        let field_addr = self.b.ins().iadd(fields_base, off);
        let arg_val = self.b.ins().load(types::I64, MemFlags::trusted(), field_addr, 0);
        if self.track_budget {
            self.emit_charge_budget(cost::STEP_CPU, cost::STEP_MEM);
        }
        let next_idx = self.b.ins().iadd_imm(idx_v, 1);
        let is_last = self.b.ins().icmp(IntCC::Equal, next_idx, fields_len);

        if in_tail {
            let tail_blk = self.b.create_block();
            let step_blk = self.b.create_block();
            self.b.ins().brif(is_last, tail_blk, &[], step_blk, &[]);

            self.b.switch_to_block(tail_blk);
            self.b.seal_block(tail_blk);
            self.emit_apply_vals(cur_fn, arg_val, true);

            self.b.switch_to_block(step_blk);
            self.b.seal_block(step_blk);
            if let Some(next_fn) = self.emit_apply_vals(cur_fn, arg_val, false) {
                self.b.ins().jump(
                    loop_head,
                    &[BlockArg::Value(next_idx), BlockArg::Value(next_fn)],
                );
            }
        } else {
            if let Some(next_fn) = self.emit_apply_vals(cur_fn, arg_val, false) {
                let mb = merge_blk.unwrap();
                self.b.ins().brif(
                    is_last,
                    mb,
                    &[BlockArg::Value(next_fn)],
                    loop_head,
                    &[BlockArg::Value(next_idx), BlockArg::Value(next_fn)],
                );
                merged = true;
            }
        }

        self.b.seal_block(loop_head);
        merged
    }

    fn emit_apply_vals(
        &mut self,
        f_val: cranelift_codegen::ir::Value,
        a_val: cranelift_codegen::ir::Value,
        in_tail: bool,
    ) -> Option<cranelift_codegen::ir::Value> {
        let tag = self.b.ins().band_imm(f_val, TAG_MASK as i64);
        let is_closure = self.b.ins().icmp_imm(IntCC::Equal, tag, TAG_CLOSURE as i64);

        let fast_blk = self.b.create_block();
        let slow_blk = self.b.create_block();
        let merge_blk = if !in_tail {
            let blk = self.b.create_block();
            self.b.append_block_param(blk, types::I64);
            Some(blk)
        } else {
            None
        };

        self.b.ins().brif(is_closure, fast_blk, &[], slow_blk, &[]);

        self.b.switch_to_block(fast_blk);
        self.b.seal_block(fast_blk);
        let obj_ptr = self.b.ins().iadd_imm(f_val, -(TAG_CLOSURE as i64));
        let flags = MemFlags::trusted();
        let code_ptr = self.b.ins().load(types::I64, flags, obj_ptr, 0);
        let env_ptr = self.b.ins().iadd_imm(obj_ptr, CLOSURE_HEADER_SIZE as i64);
        if in_tail {
            self.b.ins().return_call_indirect(
                self.closure_sig_ref,
                code_ptr,
                &[self.ctx_val, env_ptr, a_val],
            );
        } else {
            let call = self.b.ins().call_indirect(
                self.closure_sig_ref,
                code_ptr,
                &[self.ctx_val, env_ptr, a_val],
            );
            let res = self.b.inst_results(call)[0];
            self.b.ins().jump(merge_blk.unwrap(), &[BlockArg::Value(res)]);
        }

        self.b.switch_to_block(slow_blk);
        self.b.seal_block(slow_blk);
        let slow_ref = self.rt_ref(RtHelper::ApplySlow, 3, true);
        let call = self.b.ins().call(slow_ref, &[self.ctx_val, f_val, a_val]);
        let slow_res = self.b.inst_results(call)[0];
        if in_tail {
            self.b.ins().return_(&[slow_res]);
            None
        } else {
            let mb = merge_blk.unwrap();
            self.b.ins().jump(mb, &[BlockArg::Value(slow_res)]);
            self.b.switch_to_block(mb);
            self.b.seal_block(mb);
            let res = self.b.block_params(mb)[0];
            self.emit_err_check(res);
            Some(res)
        }
    }

    fn emit_force_val(
        &mut self,
        d_val: cranelift_codegen::ir::Value,
        in_tail: bool,
    ) -> Option<cranelift_codegen::ir::Value> {
        let tag = self.b.ins().band_imm(d_val, TAG_MASK as i64);
        let is_delay = self.b.ins().icmp_imm(IntCC::Equal, tag, TAG_DELAY as i64);

        let fast_blk = self.b.create_block();
        let slow_blk = self.b.create_block();
        let merge_blk = if !in_tail {
            let blk = self.b.create_block();
            self.b.append_block_param(blk, types::I64);
            Some(blk)
        } else {
            None
        };

        self.b.ins().brif(is_delay, fast_blk, &[], slow_blk, &[]);

        self.b.switch_to_block(fast_blk);
        self.b.seal_block(fast_blk);
        let obj_ptr = self.b.ins().iadd_imm(d_val, -(TAG_DELAY as i64));
        let flags = MemFlags::trusted();
        let code_ptr = self.b.ins().load(types::I64, flags, obj_ptr, 0);
        let env_ptr = self.b.ins().iadd_imm(obj_ptr, DELAY_HEADER_SIZE as i64);
        if in_tail {
            self.b.ins().return_call_indirect(
                self.delay_sig_ref,
                code_ptr,
                &[self.ctx_val, env_ptr],
            );
        } else {
            let call = self.b.ins().call_indirect(
                self.delay_sig_ref,
                code_ptr,
                &[self.ctx_val, env_ptr],
            );
            let res = self.b.inst_results(call)[0];
            self.b.ins().jump(merge_blk.unwrap(), &[BlockArg::Value(res)]);
        }

        self.b.switch_to_block(slow_blk);
        self.b.seal_block(slow_blk);
        let slow_ref = self.rt_ref(RtHelper::ForceSlow, 2, true);
        let call = self.b.ins().call(slow_ref, &[self.ctx_val, d_val]);
        let slow_res = self.b.inst_results(call)[0];
        if in_tail {
            self.b.ins().return_(&[slow_res]);
            None
        } else {
            let mb = merge_blk.unwrap();
            self.b.ins().jump(mb, &[BlockArg::Value(slow_res)]);
            self.b.switch_to_block(mb);
            self.b.seal_block(mb);
            let res = self.b.block_params(mb)[0];
            self.emit_err_check(res);
            Some(res)
        }
    }

    fn emit_saturated_builtin(
        &mut self,
        b_kind: Builtin,
        args: &[cranelift_codegen::ir::Value],
    ) -> cranelift_codegen::ir::Value {
        match b_kind {
            Builtin::AddInteger | Builtin::SubtractInteger | Builtin::MultiplyInteger => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let (val, ovf) = match b_kind {
                    Builtin::AddInteger => self.b.ins().sadd_overflow(a, b),
                    Builtin::SubtractInteger => self.b.ins().ssub_overflow(a, b),
                    Builtin::MultiplyInteger => {
                        let a_unshifted = self.b.ins().sshr_imm(a, 1);
                        self.b.ins().smul_overflow(a_unshifted, b)
                    }
                    _ => unreachable!(),
                };
                self.b.ins().brif(ovf, slow_blk, &[], merge_blk, &[BlockArg::Value(val)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::QuotientInteger | Builtin::RemainderInteger => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let b_pos = self.b.ins().icmp_imm(IntCC::SignedGreaterThan, b, 0);
                let fast_ok = self.b.ins().band(is_fix, b_pos);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a_raw = self.b.ins().sshr_imm(a, 1);
                let b_raw = self.b.ins().sshr_imm(b, 1);
                let raw_res = match b_kind {
                    Builtin::QuotientInteger => self.b.ins().sdiv(a_raw, b_raw),
                    Builtin::RemainderInteger => self.b.ins().srem(a_raw, b_raw),
                    _ => unreachable!(),
                };
                let encoded = self.b.ins().ishl_imm(raw_res, 1);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::EqualsInteger | Builtin::LessThanInteger | Builtin::LessThanEqualsInteger => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let cc = match b_kind {
                    Builtin::EqualsInteger => IntCC::Equal,
                    Builtin::LessThanInteger => IntCC::SignedLessThan,
                    Builtin::LessThanEqualsInteger => IntCC::SignedLessThanOrEqual,
                    _ => unreachable!(),
                };
                let cmp = self.b.ins().icmp(cc, a, b);
                let ext = self.b.ins().uextend(types::I64, cmp);
                let scaled = self.b.ins().imul_imm(ext, 8);
                let encoded = self.b.ins().iadd_imm(scaled, VAL_FALSE as i64);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiLoad32 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let byte_off = self.b.ins().ishl_imm(raw_idx, 2);
                let addr = self.b.ins().iadd(raw_ptr, byte_off);
                let val32 = self.b.ins().load(types::I32, MemFlags::new(), addr, 0);
                let val64 = self.b.ins().sextend(types::I64, val32);
                let encoded = self.b.ins().ishl_imm(val64, 1);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiStore32 => {
                let a = args[0];
                let b = args[1];
                let c = args[2];
                let ab_or = self.b.ins().bor(a, b);
                let abc_or = self.b.ins().bor(ab_or, c);
                let all_fix = self.b.ins().band_imm(abc_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, all_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let raw_val = self.b.ins().sshr_imm(c, 1);
                let byte_off = self.b.ins().ishl_imm(raw_idx, 2);
                let addr = self.b.ins().iadd(raw_ptr, byte_off);
                let val32 = self.b.ins().ireduce(types::I32, raw_val);
                self.b.ins().store(MemFlags::new(), val32, addr, 0);
                let unit = self.b.ins().iconst(types::I64, VAL_UNIT as i64);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(unit)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin3, 5, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b, c]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiLoadI8 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);

                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let addr = self.b.ins().iadd(raw_ptr, raw_idx);
                let val8 = self.b.ins().load(types::I8, MemFlags::new(), addr, 0);
                let val64 = self.b.ins().sextend(types::I64, val8);
                let encoded = self.b.ins().ishl_imm(val64, 1);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiStore8 | Builtin::FfiStore16 | Builtin::FfiStore64 => {
                let a = args[0];
                let b = args[1];
                let c = args[2];
                let ab_or = self.b.ins().bor(a, b);
                let abc_or = self.b.ins().bor(ab_or, c);
                let all_fix = self.b.ins().band_imm(abc_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, all_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let raw_val = self.b.ins().sshr_imm(c, 1);
                let (byte_off, val_ty) = match b_kind {
                    Builtin::FfiStore8 => (raw_idx, types::I8),
                    Builtin::FfiStore16 => (self.b.ins().ishl_imm(raw_idx, 1), types::I16),
                    _ => (self.b.ins().ishl_imm(raw_idx, 3), types::I64),
                };
                let addr = self.b.ins().iadd(raw_ptr, byte_off);
                if val_ty == types::I64 {
                    self.b.ins().store(MemFlags::new(), raw_val, addr, 0);
                } else {
                    let v = self.b.ins().ireduce(val_ty, raw_val);
                    self.b.ins().store(MemFlags::new(), v, addr, 0);
                }
                let unit = self.b.ins().iconst(types::I64, VAL_UNIT as i64);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(unit)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin3, 5, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b, c]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiLoadU8 | Builtin::FfiLoad16 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let byte_off = if b_kind == Builtin::FfiLoad16 {
                    self.b.ins().ishl_imm(raw_idx, 1)
                } else {
                    raw_idx
                };
                let addr = self.b.ins().iadd(raw_ptr, byte_off);
                let encoded = if b_kind == Builtin::FfiLoadU8 {
                    let v8 = self.b.ins().load(types::I8, MemFlags::new(), addr, 0);
                    let v64 = self.b.ins().uextend(types::I64, v8);
                    self.b.ins().ishl_imm(v64, 1)
                } else if b_kind == Builtin::FfiLoad16 {
                    let v16 = self.b.ins().load(types::I16, MemFlags::new(), addr, 0);
                    let v64 = self.b.ins().sextend(types::I64, v16);
                    self.b.ins().ishl_imm(v64, 1)
                } else {
                    let v8 = self.b.ins().load(types::I8, MemFlags::new(), addr, 0);
                    let v64 = self.b.ins().sextend(types::I64, v8);
                    self.b.ins().ishl_imm(v64, 1)
                };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FfiLoad64 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let ptr_nz = self.b.ins().icmp_imm(IntCC::NotEqual, a, 0);
                let idx_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_fix, ptr_nz);
                let fast_ok = self.b.ins().band(ok1, idx_nn);
                let fast_blk = self.b.create_block();
                let ok_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let raw_ptr = self.b.ins().sshr_imm(a, 1);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let byte_off = self.b.ins().ishl_imm(raw_idx, 3);
                let addr = self.b.ins().iadd(raw_ptr, byte_off);
                let raw = self.b.ins().load(types::I64, MemFlags::new(), addr, 0);
                let shifted = self.b.ins().ishl_imm(raw, 1);
                let back = self.b.ins().sshr_imm(shifted, 1);
                let fits = self.b.ins().icmp(IntCC::Equal, back, raw);
                self.b.ins().brif(fits, ok_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(ok_blk);
                self.b.seal_block(ok_blk);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(shifted)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::F32Add | Builtin::F32Sub | Builtin::F32Mul | Builtin::F32Div | Builtin::F32Lt => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let a_raw = self.b.ins().sshr_imm(a, 1);
                let b_raw = self.b.ins().sshr_imm(b, 1);
                let a_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, a_raw, 0);
                let b_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b_raw, 0);
                let a_lt = self.b.ins().icmp_imm(IntCC::SignedLessThan, a_raw, 4294967296);
                let b_lt = self.b.ins().icmp_imm(IntCC::SignedLessThan, b_raw, 4294967296);
                let ok1 = self.b.ins().band(is_fix, a_nn);
                let ok2 = self.b.ins().band(ok1, b_nn);
                let ok3 = self.b.ins().band(ok2, a_lt);
                let fast_ok = self.b.ins().band(ok3, b_lt);
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a32 = self.b.ins().ireduce(types::I32, a_raw);
                let b32 = self.b.ins().ireduce(types::I32, b_raw);
                let fa = self.b.ins().bitcast(types::F32, MemFlags::new(), a32);
                let fb = self.b.ins().bitcast(types::F32, MemFlags::new(), b32);
                let encoded = if b_kind == Builtin::F32Lt {
                    let cmp = self.b.ins().fcmp(FloatCC::LessThan, fa, fb);
                    let ext = self.b.ins().uextend(types::I64, cmp);
                    let scaled = self.b.ins().imul_imm(ext, 8);
                    self.b.ins().iadd_imm(scaled, VAL_FALSE as i64)
                } else {
                    let fr = match b_kind {
                        Builtin::F32Add => self.b.ins().fadd(fa, fb),
                        Builtin::F32Sub => self.b.ins().fsub(fa, fb),
                        Builtin::F32Mul => self.b.ins().fmul(fa, fb),
                        _ => self.b.ins().fdiv(fa, fb),
                    };
                    let r32 = self.b.ins().bitcast(types::I32, MemFlags::new(), fr);
                    let r64 = self.b.ins().uextend(types::I64, r32);
                    self.b.ins().ishl_imm(r64, 1)
                };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::F64Add | Builtin::F64Sub | Builtin::F64Mul | Builtin::F64Div => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let fast_blk = self.b.create_block();
                let ok_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a_raw = self.b.ins().sshr_imm(a, 1);
                let b_raw = self.b.ins().sshr_imm(b, 1);
                let fa = self.b.ins().bitcast(types::F64, MemFlags::new(), a_raw);
                let fb = self.b.ins().bitcast(types::F64, MemFlags::new(), b_raw);
                let fr = match b_kind {
                    Builtin::F64Add => self.b.ins().fadd(fa, fb),
                    Builtin::F64Sub => self.b.ins().fsub(fa, fb),
                    Builtin::F64Mul => self.b.ins().fmul(fa, fb),
                    _ => self.b.ins().fdiv(fa, fb),
                };
                let raw = self.b.ins().bitcast(types::I64, MemFlags::new(), fr);
                let shifted = self.b.ins().ishl_imm(raw, 1);
                let back = self.b.ins().sshr_imm(shifted, 1);
                let fits = self.b.ins().icmp(IntCC::Equal, back, raw);
                self.b.ins().brif(fits, ok_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(ok_blk);
                self.b.seal_block(ok_blk);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(shifted)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::F64Lt => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let both_fix = self.b.ins().band_imm(ab_or, 1);
                let is_fix = self.b.ins().icmp_imm(IntCC::Equal, both_fix, 0);
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a_raw = self.b.ins().sshr_imm(a, 1);
                let b_raw = self.b.ins().sshr_imm(b, 1);
                let fa = self.b.ins().bitcast(types::F64, MemFlags::new(), a_raw);
                let fb = self.b.ins().bitcast(types::F64, MemFlags::new(), b_raw);
                let cmp = self.b.ins().fcmp(FloatCC::LessThan, fa, fb);
                let ext = self.b.ins().uextend(types::I64, cmp);
                let scaled = self.b.ins().imul_imm(ext, 8);
                let encoded = self.b.ins().iadd_imm(scaled, VAL_FALSE as i64);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::IndexByteString | Builtin::IndexArray => {
                // Note: IndexArray has force_count 1; args here are [arr, idx], IndexByteString has [bs, idx].
                let a = args[0];
                let b = args[1];
                let tag_a = self.b.ins().band_imm(a, TAG_MASK as i64);
                let is_heap = self.b.ins().icmp_imm(IntCC::Equal, tag_a, TAG_HEAP as i64);
                let b_bit = self.b.ins().band_imm(b, 1);
                let b_fix = self.b.ins().icmp_imm(IntCC::Equal, b_bit, 0);
                let b_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, b, 0);
                let ok1 = self.b.ins().band(is_heap, b_fix);
                let pre_ok = self.b.ins().band(ok1, b_nn);

                let hdr_blk = self.b.create_block();
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);

                self.b.ins().brif(pre_ok, hdr_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(hdr_blk);
                self.b.seal_block(hdr_blk);
                let obj_ptr = self.b.ins().iadd_imm(a, -(TAG_HEAP as i64));
                let hdr = self.b.ins().load(types::I64, MemFlags::new(), obj_ptr, 0);
                let expected_hdr = if b_kind == Builtin::IndexByteString {
                    HEAP_BYTESTRING as i64
                } else {
                    HEAP_ARRAY as i64
                };
                let is_kind = self.b.ins().icmp_imm(IntCC::Equal, hdr, expected_hdr);
                let slice_len = self.b.ins().load(types::I64, MemFlags::new(), obj_ptr, SLICE_OFF_LEN);
                let raw_idx = self.b.ins().sshr_imm(b, 1);
                let in_bounds = self.b.ins().icmp(IntCC::UnsignedLessThan, raw_idx, slice_len);
                let fast_ok = self.b.ins().band(is_kind, in_bounds);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);

                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let data_ptr = self.b.ins().load(types::I64, MemFlags::new(), obj_ptr, SLICE_OFF_DATA_PTR);
                let res_val = if b_kind == Builtin::IndexByteString {
                    let elem_ptr = self.b.ins().iadd(data_ptr, raw_idx);
                    let byte8 = self.b.ins().load(types::I8, MemFlags::new(), elem_ptr, 0);
                    let byte64 = self.b.ins().uextend(types::I64, byte8);
                    self.b.ins().ishl_imm(byte64, 1)
                } else {
                    let byte_off = self.b.ins().ishl_imm(raw_idx, 3);
                    let elem_ptr = self.b.ins().iadd(data_ptr, byte_off);
                    self.b.ins().load(types::I64, MemFlags::new(), elem_ptr, 0)
                };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(res_val)]);

                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);

                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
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
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let is_fix = { let m = self.b.ins().band_imm(ab_or, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a32 = { let r = self.b.ins().sshr_imm(a, 1); self.b.ins().ireduce(types::I32, r) };
                let b32 = { let r = self.b.ins().sshr_imm(b, 1); self.b.ins().ireduce(types::I32, r) };
                let r32 = match b_kind {
                    Builtin::I32Add => self.b.ins().iadd(a32, b32),
                    Builtin::I32Sub => self.b.ins().isub(a32, b32),
                    Builtin::I32Mul => self.b.ins().imul(a32, b32),
                    Builtin::I32And => self.b.ins().band(a32, b32),
                    Builtin::I32Or => self.b.ins().bor(a32, b32),
                    Builtin::I32Xor => self.b.ins().bxor(a32, b32),
                    Builtin::I32Shl => {
                        let sh = self.b.ins().band_imm(b32, 31);
                        self.b.ins().ishl(a32, sh)
                    }
                    Builtin::I32ShrU => {
                        let sh = self.b.ins().band_imm(b32, 31);
                        self.b.ins().ushr(a32, sh)
                    }
                    _ => {
                        let sh = self.b.ins().band_imm(b32, 31);
                        self.b.ins().sshr(a32, sh)
                    }
                };
                let encoded = { let e = self.b.ins().sextend(types::I64, r32); self.b.ins().ishl_imm(e, 1) };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::I32DivS | Builtin::I32DivU | Builtin::I32RemS | Builtin::I32RemU => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let is_fix = { let m = self.b.ins().band_imm(ab_or, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let a32 = { let r = self.b.ins().sshr_imm(a, 1); self.b.ins().ireduce(types::I32, r) };
                let b32 = { let r = self.b.ins().sshr_imm(b, 1); self.b.ins().ireduce(types::I32, r) };
                let b_nz = self.b.ins().icmp_imm(IntCC::NotEqual, b32, 0);
                let ok0 = self.b.ins().band(is_fix, b_nz);
                // Exclude MIN/-1 from fast path (slow path traps DivS, yields 0 RemS);
                // hardware div would fault on that input.
                let fast_ok = if b_kind == Builtin::I32DivS || b_kind == Builtin::I32RemS {
                    let is_min = self.b.ins().icmp_imm(IntCC::Equal, a32, i32::MIN as i64);
                    let is_m1 = self.b.ins().icmp_imm(IntCC::Equal, b32, -1);
                    let bad = self.b.ins().band(is_min, is_m1);
                    let not_bad = self.b.ins().bnot(bad);
                    self.b.ins().band(ok0, not_bad)
                } else {
                    ok0
                };
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let r32 = match b_kind {
                    Builtin::I32DivS => self.b.ins().sdiv(a32, b32),
                    Builtin::I32DivU => self.b.ins().udiv(a32, b32),
                    Builtin::I32RemS => self.b.ins().srem(a32, b32),
                    _ => self.b.ins().urem(a32, b32),
                };
                let encoded = { let e = self.b.ins().sextend(types::I64, r32); self.b.ins().ishl_imm(e, 1) };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FixedMul16 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let is_fix = { let m = self.b.ins().band_imm(ab_or, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a32 = { let r = self.b.ins().sshr_imm(a, 1); self.b.ins().ireduce(types::I32, r) };
                let b32 = { let r = self.b.ins().sshr_imm(b, 1); self.b.ins().ireduce(types::I32, r) };
                let a64 = self.b.ins().sextend(types::I64, a32);
                let b64 = self.b.ins().sextend(types::I64, b32);
                let prod = self.b.ins().imul(a64, b64);
                let shifted = self.b.ins().sshr_imm(prod, 16);
                let r32 = self.b.ins().ireduce(types::I32, shifted);
                let encoded = { let e = self.b.ins().sextend(types::I64, r32); self.b.ins().ishl_imm(e, 1) };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::FixedDiv16 => {
                let a = args[0];
                let b = args[1];
                let ab_or = self.b.ins().bor(a, b);
                let is_fix = { let m = self.b.ins().band_imm(ab_or, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let fast_blk = self.b.create_block();
                let sat_blk = self.b.create_block();
                let norm_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let a32 = { let r = self.b.ins().sshr_imm(a, 1); self.b.ins().ireduce(types::I32, r) };
                let b32 = { let r = self.b.ins().sshr_imm(b, 1); self.b.ins().ireduce(types::I32, r) };
                let a64 = self.b.ins().sextend(types::I64, a32);
                let b64 = self.b.ins().sextend(types::I64, b32);
                let a_neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, a64, 0);
                let a_abs = { let n = self.b.ins().ineg(a64); self.b.ins().select(a_neg, n, a64) };
                let b_neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, b64, 0);
                let b_abs = { let n = self.b.ins().ineg(b64); self.b.ins().select(b_neg, n, b64) };
                let lhs = self.b.ins().ushr_imm(a_abs, 14);
                let cond_sat = self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, lhs, b_abs);
                self.b.ins().brif(cond_sat, sat_blk, &[], norm_blk, &[]);
                self.b.switch_to_block(sat_blk);
                self.b.seal_block(sat_blk);
                let xor64 = { let x = self.b.ins().bxor(a32, b32); self.b.ins().sextend(types::I64, x) };
                let sign_neg = self.b.ins().icmp_imm(IntCC::SignedLessThan, xor64, 0);
                let sat_min = self.b.ins().iconst(types::I64, i32::MIN as i64);
                let sat_max = self.b.ins().iconst(types::I64, i32::MAX as i64);
                let sat_val = self.b.ins().select(sign_neg, sat_min, sat_max);
                let sat_enc = self.b.ins().ishl_imm(sat_val, 1);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(sat_enc)]);
                self.b.switch_to_block(norm_blk);
                self.b.seal_block(norm_blk);
                let shifted = self.b.ins().ishl_imm(a64, 16);
                let q = self.b.ins().sdiv(shifted, b64);
                let r32 = self.b.ins().ireduce(types::I32, q);
                let norm_enc = { let e = self.b.ins().sextend(types::I64, r32); self.b.ins().ishl_imm(e, 1) };
                self.b.ins().jump(merge_blk, &[BlockArg::Value(norm_enc)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::MemLoadI8
            | Builtin::MemLoadU8
            | Builtin::MemLoadI16
            | Builtin::MemLoadU16
            | Builtin::MemLoadI32
            | Builtin::MemLoadU32
            | Builtin::MemLoadI64 => {
                let a = args[0];
                let width: i64 = match b_kind {
                    Builtin::MemLoadI8 | Builtin::MemLoadU8 => 1,
                    Builtin::MemLoadI16 | Builtin::MemLoadU16 => 2,
                    Builtin::MemLoadI32 | Builtin::MemLoadU32 => 4,
                    _ => 8,
                };
                let trusted = MemFlags::trusted();
                let raw = self.b.ins().sshr_imm(a, 1);
                let mem_len = self.b.ins().load(types::I64, trusted, self.ctx_val, CTX_OFF_LINEAR_MEM_LEN);
                let raw_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, raw, 0);
                let end = self.b.ins().iadd_imm(raw, width);
                let in_bounds = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, end, mem_len);
                let ok1 = self.b.ins().band(raw_nn, in_bounds);
                let is_fix = { let m = self.b.ins().band_imm(a, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let fast_ok = self.b.ins().band(is_fix, ok1);
                let fast_blk = self.b.create_block();
                let ok_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let base = self.b.ins().load(types::I64, trusted, self.ctx_val, CTX_OFF_LINEAR_MEM_BASE);
                let addr = self.b.ins().iadd(base, raw);
                let flags = MemFlags::new();
                let encoded = match b_kind {
                    Builtin::MemLoadI8 => {
                        let v = self.b.ins().load(types::I8, flags, addr, 0);
                        { let e = self.b.ins().sextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    Builtin::MemLoadU8 => {
                        let v = self.b.ins().load(types::I8, flags, addr, 0);
                        { let e = self.b.ins().uextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    Builtin::MemLoadI16 => {
                        let v = self.b.ins().load(types::I16, flags, addr, 0);
                        { let e = self.b.ins().sextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    Builtin::MemLoadU16 => {
                        let v = self.b.ins().load(types::I16, flags, addr, 0);
                        { let e = self.b.ins().uextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    Builtin::MemLoadI32 => {
                        let v = self.b.ins().load(types::I32, flags, addr, 0);
                        { let e = self.b.ins().sextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    Builtin::MemLoadU32 => {
                        let v = self.b.ins().load(types::I32, flags, addr, 0);
                        { let e = self.b.ins().uextend(types::I64, v); self.b.ins().ishl_imm(e, 1) }
                    }
                    _ => {
                        let v = self.b.ins().load(types::I64, flags, addr, 0);
                        let shifted = self.b.ins().ishl_imm(v, 1);
                        let back = self.b.ins().sshr_imm(shifted, 1);
                        let fits = self.b.ins().icmp(IntCC::Equal, back, v);
                        self.b.ins().brif(fits, ok_blk, &[], slow_blk, &[]);
                        self.b.switch_to_block(ok_blk);
                        self.b.seal_block(ok_blk);
                        self.b.ins().jump(merge_blk, &[BlockArg::Value(shifted)]);
                        // Fall through value unused on the fits path; slow path
                        // below overwrites merge via its own jump. Emit shifted.
                        shifted
                    }
                };
                if b_kind == Builtin::MemLoadI64 {
                    // ok_blk already jumped to merge; slow_blk still needs sealing
                    // and its jump. The fast_blk fallthrough terminator was the
                    // brif above, so switch to slow here.
                    self.b.switch_to_block(slow_blk);
                    self.b.seal_block(slow_blk);
                    let fref = self.rt_ref(RtHelper::Builtin1, 3, true);
                    let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                    let call = self.b.ins().call(fref, &[self.ctx_val, bid, a]);
                    let slow_res = self.b.inst_results(call)[0];
                    self.emit_err_check(slow_res);
                    self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                } else {
                    let _ = encoded;
                    self.b.seal_block(ok_blk);
                    self.b.ins().jump(merge_blk, &[BlockArg::Value(encoded)]);
                    self.b.switch_to_block(slow_blk);
                    self.b.seal_block(slow_blk);
                    let fref = self.rt_ref(RtHelper::Builtin1, 3, true);
                    let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                    let call = self.b.ins().call(fref, &[self.ctx_val, bid, a]);
                    let slow_res = self.b.inst_results(call)[0];
                    self.emit_err_check(slow_res);
                    self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                }
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            Builtin::MemStore8 | Builtin::MemStore16 | Builtin::MemStore32 | Builtin::MemStore64 => {
                let a = args[0];
                let b = args[1];
                let width: i64 = match b_kind {
                    Builtin::MemStore8 => 1,
                    Builtin::MemStore16 => 2,
                    Builtin::MemStore32 => 4,
                    _ => 8,
                };
                let trusted = MemFlags::trusted();
                let or_ab = self.b.ins().bor(a, b);
                let is_fix = { let m = self.b.ins().band_imm(or_ab, 1); self.b.ins().icmp_imm(IntCC::Equal, m, 0) };
                let raw = self.b.ins().sshr_imm(a, 1);
                let mem_len = self.b.ins().load(types::I64, trusted, self.ctx_val, CTX_OFF_LINEAR_MEM_LEN);
                let raw_nn = self.b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, raw, 0);
                let end = self.b.ins().iadd_imm(raw, width);
                let in_bounds = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, end, mem_len);
                let ok1 = self.b.ins().band(raw_nn, in_bounds);
                let fast_ok = self.b.ins().band(is_fix, ok1);
                let fast_blk = self.b.create_block();
                let slow_blk = self.b.create_block();
                let merge_blk = self.b.create_block();
                self.b.append_block_param(merge_blk, types::I64);
                self.b.ins().brif(fast_ok, fast_blk, &[], slow_blk, &[]);
                self.b.switch_to_block(fast_blk);
                self.b.seal_block(fast_blk);
                let base = self.b.ins().load(types::I64, trusted, self.ctx_val, CTX_OFF_LINEAR_MEM_BASE);
                let addr = self.b.ins().iadd(base, raw);
                let raw_val = self.b.ins().sshr_imm(b, 1);
                let flags = MemFlags::new();
                match b_kind {
                    Builtin::MemStore8 => {
                        let v = self.b.ins().ireduce(types::I8, raw_val);
                        self.b.ins().store(flags, v, addr, 0);
                    }
                    Builtin::MemStore16 => {
                        let v = self.b.ins().ireduce(types::I16, raw_val);
                        self.b.ins().store(flags, v, addr, 0);
                    }
                    Builtin::MemStore32 => {
                        let v = self.b.ins().ireduce(types::I32, raw_val);
                        self.b.ins().store(flags, v, addr, 0);
                    }
                    _ => {
                        self.b.ins().store(flags, raw_val, addr, 0);
                    }
                }
                let unit = self.b.ins().iconst(types::I64, VAL_UNIT as i64);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(unit)]);
                self.b.switch_to_block(slow_blk);
                self.b.seal_block(slow_blk);
                let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let call = self.b.ins().call(fref, &[self.ctx_val, bid, a, b]);
                let slow_res = self.b.inst_results(call)[0];
                self.emit_err_check(slow_res);
                self.b.ins().jump(merge_blk, &[BlockArg::Value(slow_res)]);
                self.b.switch_to_block(merge_blk);
                self.b.seal_block(merge_blk);
                self.b.block_params(merge_blk)[0]
            }
            _ => {
                let bid = self.b.ins().iconst(types::I64, b_kind.builtin_id() as i64);
                let res = match args.len() {
                    1 => {
                        let fref = self.rt_ref(RtHelper::Builtin1, 3, true);
                        let call = self.b.ins().call(fref, &[self.ctx_val, bid, args[0]]);
                        self.b.inst_results(call)[0]
                    }
                    2 => {
                        let fref = self.rt_ref(RtHelper::Builtin2, 4, true);
                        let call = self.b.ins().call(fref, &[self.ctx_val, bid, args[0], args[1]]);
                        self.b.inst_results(call)[0]
                    }
                    3 => {
                        let fref = self.rt_ref(RtHelper::Builtin3, 5, true);
                        let call = self.b.ins().call(fref, &[self.ctx_val, bid, args[0], args[1], args[2]]);
                        self.b.inst_results(call)[0]
                    }
                    4 => {
                        let fref = self.rt_ref(RtHelper::Builtin4, 6, true);
                        let call = self.b.ins().call(
                            fref,
                            &[self.ctx_val, bid, args[0], args[1], args[2], args[3]],
                        );
                        self.b.inst_results(call)[0]
                    }
                    6 => {
                        let fref = self.rt_ref(RtHelper::Builtin6, 8, true);
                        let call = self.b.ins().call(
                            fref,
                            &[
                                self.ctx_val,
                                bid,
                                args[0],
                                args[1],
                                args[2],
                                args[3],
                                args[4],
                                args[5],
                            ],
                        );
                        self.b.inst_results(call)[0]
                    }
                    n => unreachable!("unexpected builtin arity {n}"),
                };
                self.emit_err_check(res);
                res
            }
        }
    }
}
