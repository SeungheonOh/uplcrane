use num_bigint::BigInt;
use num_traits::ToPrimitive;
use std::collections::HashMap;
use std::mem::offset_of;
use std::ptr;

use crate::ast::{
    BlsG1, BlsG2, BlsMlResult, Builtin, Constant, EvalError, ExBudget, OutputValue, PlutusData,
    PlutusValue, Term, Type, cost,
};
use crate::builtins;
use crate::ffi;

pub type Val = u64;

pub const MIN_FIXNUM: i64 = -(1i64 << 62);
pub const MAX_FIXNUM: i64 = (1i64 << 62) - 1;

pub const TAG_MASK: u64 = 7;
pub const TAG_CLOSURE: u64 = 3;
pub const TAG_DELAY: u64 = 5;
pub const TAG_HEAP: u64 = 7;

pub const VAL_UNIT: Val = 0x01;
pub const VAL_FALSE: Val = 0x09;
pub const VAL_TRUE: Val = 0x11;
pub const VAL_ERR: Val = 0x19;

pub const HEAP_CONSTR: u64 = 1;
pub const HEAP_PAIR: u64 = 2;
pub const HEAP_LIST: u64 = 3;
pub const HEAP_BIGINT: u64 = 4;
pub const HEAP_BYTESTRING: u64 = 5;
pub const HEAP_STRING: u64 = 6;
pub const HEAP_DATA: u64 = 7;
pub const HEAP_PARTIAL_BUILTIN: u64 = 8;
pub const HEAP_BLS_G1: u64 = 13;
pub const HEAP_BLS_G2: u64 = 14;
pub const HEAP_BLS_ML: u64 = 15;
pub const HEAP_ARRAY: u64 = 16;
pub const HEAP_VALUE: u64 = 17;

#[repr(C)]
pub struct ClosureObj {
    pub code_ptr: usize,
    pub env_len: u64,
}

#[repr(C)]
pub struct DelayObj {
    pub code_ptr: usize,
    pub env_len: u64,
}

#[repr(C)]
pub struct ConstrObj {
    pub header: u64,
    pub ctor_tag: u64,
    pub fields_len: u64,
}

#[repr(C)]
pub struct PairObj {
    pub header: u64,
    pub fst: Val,
    pub snd: Val,
    pub fst_ty_id: u64,
    pub snd_ty_id: u64,
}

#[repr(C)]
pub struct ListObj {
    pub header: u64,
    pub elem_ty_id: u64,
    pub head: *const ConsNode,
}

#[repr(C)]
pub struct ConsNode {
    pub head: Val,
    pub next: *const ConsNode,
}

#[repr(C)]
pub struct PoolRefObj {
    pub header: u64,
    pub pool_idx: u64,
}

#[repr(C)]
pub struct SlicePoolRefObj {
    pub header: u64,
    pub pool_idx: u64,
    pub data_ptr: usize,
    pub len: u64,
}

pub const SLICE_OFF_DATA_PTR: i32 = offset_of!(SlicePoolRefObj, data_ptr) as i32;
pub const SLICE_OFF_LEN: i32 = offset_of!(SlicePoolRefObj, len) as i32;

pub const CTX_OFF_BUMP_PTR: i32 = offset_of!(RuntimeCtx, bump_ptr) as i32;
pub const CTX_OFF_BUMP_END: i32 = offset_of!(RuntimeCtx, bump_end) as i32;
pub const CTX_OFF_CPU_BUDGET: i32 = offset_of!(RuntimeCtx, cpu_budget) as i32;
pub const CTX_OFF_MEM_BUDGET: i32 = offset_of!(RuntimeCtx, mem_budget) as i32;
pub const CTX_OFF_LAZY_INNER: i32 = offset_of!(RuntimeCtx, lazy_inner) as i32;
pub const CTX_OFF_RT_HELPERS: i32 = offset_of!(RuntimeCtx, rt_helpers) as i32;
pub const CTX_OFF_LINEAR_MEM_BASE: i32 = offset_of!(RuntimeCtx, linear_mem_base) as i32;
pub const CTX_OFF_LINEAR_MEM_LEN: i32 = offset_of!(RuntimeCtx, linear_mem_len) as i32;

/// Pinned ILP32 guest linear memory size: 32 MiB, zero-initialized.
pub const LINEAR_MEM_SIZE: usize = 32 * 1024 * 1024;

pub const CLOSURE_HEADER_SIZE: usize = std::mem::size_of::<ClosureObj>();
pub const DELAY_HEADER_SIZE: usize = std::mem::size_of::<DelayObj>();
pub const CONSTR_HEADER_SIZE: usize = std::mem::size_of::<ConstrObj>();

#[inline]
pub const fn encode_fixnum(n: i64) -> Val {
    (n as u64) << 1
}

#[inline]
pub const fn decode_fixnum_unchecked(v: Val) -> i64 {
    (v as i64) >> 1
}

#[inline]
pub const fn encode_bool(b: bool) -> Val {
    if b { VAL_TRUE } else { VAL_FALSE }
}

pub struct BumpArena {
    slabs: Vec<Vec<u64>>,
    next_slab_words: usize,
}

impl BumpArena {
    pub fn new() -> Self {
        Self {
            slabs: Vec::new(),
            next_slab_words: 8 * 1024, // 64 KiB initial slab
        }
    }

    /// Allocates a new slab of at least `min_bytes` (aligned to 8 bytes) and returns `(start, end)`.
    pub fn alloc_slab(&mut self, min_bytes: usize) -> (*mut u8, *mut u8) {
        let min_words = min_bytes.div_ceil(8).max(self.next_slab_words);
        let mut slab = Vec::with_capacity(min_words);
        let ptr = slab.as_mut_ptr() as *mut u8;
        let end = unsafe { ptr.add(min_words * 8) };
        self.slabs.push(slab);
        self.next_slab_words = (self.next_slab_words * 2).min(2 * 1024 * 1024); // cap at 16 MiB
        (ptr, end)
    }

    pub fn bytes_allocated(&self, current_ptr: *mut u8) -> usize {
        if self.slabs.is_empty() {
            return 0;
        }
        let mut total = 0usize;
        for slab in &self.slabs[..self.slabs.len() - 1] {
            total += slab.capacity() * 8;
        }
        let last = self.slabs.last().unwrap();
        let last_start = last.as_ptr() as usize;
        total + (current_ptr as usize).saturating_sub(last_start)
    }
}

impl Default for BumpArena {
    fn default() -> Self {
        Self::new()
    }
}

/// Host-only snapshot of a [`RuntimeCtx`] allocation watermark.
///
/// Taken with `save_watermark` (typically right after guest `init`), then
/// passed to `reset_to_watermark` after each frame/step so per-frame arena
/// and pool allocations drop to zero bytes leaked between frames while
/// everything allocated at or before the watermark (guest closures,
/// constants, linear memory contents) stays live. Must only be used when
/// zero JIT frames are live.
#[derive(Debug, Clone, Copy)]
pub struct ArenaWatermark {
    slabs_len: usize,
    next_slab_words: usize,
    bump_ptr: usize,
    bump_end: usize,
    bigints_len: usize,
    bytestrings_len: usize,
    strings_len: usize,
    datas_len: usize,
    g1_len: usize,
    g2_len: usize,
    ml_len: usize,
    arrays_len: usize,
    values_len: usize,
    partial_builtins_len: usize,
    const_table_len: usize,
    logs_len: usize,
    types_len: usize,
    cpu_budget: i64,
    mem_budget: i64,
    initial_cpu: i64,
    initial_mem: i64,
    track_budget: bool,
}

#[derive(Clone)]
pub struct PartialBuiltin {
    pub builtin: Builtin,
    pub forces_remaining: u8,
    pub args: Vec<Val>,
}

pub struct TypeInterner {
    types: Vec<Type>,
    map: HashMap<Type, u64>,
}

impl TypeInterner {
    pub fn new() -> Self {
        let mut s = Self {
            types: Vec::new(),
            map: HashMap::new(),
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
            s.intern(&ty);
        }
        s
    }

    pub fn intern(&mut self, ty: &Type) -> u64 {
        if let Some(&id) = self.map.get(ty) {
            return id;
        }
        let id = self.types.len() as u64;
        self.types.push(ty.clone());
        self.map.insert(ty.clone(), id);
        id
    }

    pub fn get(&self, id: u64) -> Option<&Type> {
        self.types.get(id as usize)
    }
}

impl Default for TypeInterner {
    fn default() -> Self {
        Self::new()
    }
}

#[repr(C)]
pub struct RuntimeCtx {
    pub bump_ptr: *mut u8,
    pub bump_end: *mut u8,
    pub cpu_budget: i64,
    pub mem_budget: i64,
    pub lazy_inner: usize,
    pub rt_helpers: [usize; 14],
    pub track_budget: bool,
    pub initial_budget: ExBudget,
    pub arena: BumpArena,
    pub bigints: Vec<BigInt>,
    pub bytestrings: Vec<Vec<u8>>,
    pub strings: Vec<String>,
    pub datas: Vec<PlutusData>,
    pub bls_g1s: Vec<BlsG1>,
    pub bls_g2s: Vec<BlsG2>,
    pub bls_mls: Vec<BlsMlResult>,
    pub arrays: Vec<(u64, Vec<Val>)>,
    pub values: Vec<PlutusValue>,
    pub partial_builtins: Vec<PartialBuiltin>,
    pub type_interner: TypeInterner,
    pub const_table: Vec<Val>,
    pub logs: Vec<String>,
    pub error: Option<EvalError>,
    const_slabs_len: usize,
    const_next_slab_words: usize,
    const_bump_ptr: *mut u8,
    const_bump_end: *mut u8,
    const_bytes_used: usize,
    const_bigints_len: usize,
    const_bytestrings_len: usize,
    const_strings_len: usize,
    const_datas_len: usize,
    const_g1_len: usize,
    const_g2_len: usize,
    const_ml_len: usize,
    const_arrays_len: usize,
    const_values_len: usize,
    /// Pinned 32 MiB zero-initialized ILP32 linear memory (`uplcrane-v2`).
    pub linear_mem: Box<[u8]>,
    /// Raw base of `linear_mem`, read directly by the Tier-2 Cranelift JIT.
    pub linear_mem_base: *mut u8,
    /// Length of `linear_mem` (always [`LINEAR_MEM_SIZE`] today).
    pub linear_mem_len: usize,
}

#[inline]
pub fn default_rt_helpers() -> [usize; 14] {
    [
        rt_alloc_slow as *const () as usize,
        rt_const as *const () as usize,
        rt_make_builtin as *const () as usize,
        rt_apply_slow as *const () as usize,
        rt_force_slow as *const () as usize,
        rt_builtin_1 as *const () as usize,
        rt_builtin_2 as *const () as usize,
        rt_builtin_3 as *const () as usize,
        rt_builtin_4 as *const () as usize,
        rt_builtin_6 as *const () as usize,
        rt_error as *const () as usize,
        rt_type_error as *const () as usize,
        rt_out_of_budget as *const () as usize,
        rt_case_coerce as *const () as usize,
    ]
}

impl RuntimeCtx {
    pub fn new(budget: ExBudget, track_budget: bool, constants: &[Constant]) -> Self {
        let mut arena = BumpArena::new();
        let (bump_ptr, bump_end) = arena.alloc_slab(64 * 1024);
        let mut linear_mem = vec![0u8; LINEAR_MEM_SIZE].into_boxed_slice();
        let linear_mem_base = linear_mem.as_mut_ptr();
        let linear_mem_len = linear_mem.len();
        let mut ctx = Self {
            bump_ptr,
            bump_end,
            cpu_budget: budget.cpu,
            mem_budget: budget.mem,
            lazy_inner: 0,
            rt_helpers: default_rt_helpers(),
            track_budget,
            initial_budget: budget,
            arena,
            bigints: Vec::new(),
            bytestrings: Vec::new(),
            strings: Vec::new(),
            datas: Vec::new(),
            bls_g1s: Vec::new(),
            bls_g2s: Vec::new(),
            bls_mls: Vec::new(),
            arrays: Vec::new(),
            values: Vec::new(),
            partial_builtins: Vec::new(),
            type_interner: TypeInterner::new(),
            const_table: Vec::with_capacity(constants.len()),
            logs: Vec::new(),
            error: None,
            const_slabs_len: 1,
            const_next_slab_words: 16 * 1024,
            const_bump_ptr: bump_ptr,
            const_bump_end: bump_end,
            const_bytes_used: 0,
            const_bigints_len: 0,
            const_bytestrings_len: 0,
            const_strings_len: 0,
            const_datas_len: 0,
            const_g1_len: 0,
            const_g2_len: 0,
            const_ml_len: 0,
            const_arrays_len: 0,
            const_values_len: 0,
            linear_mem,
            linear_mem_base,
            linear_mem_len,
        };
        for c in constants {
            let v = ctx.alloc_constant(c);
            ctx.const_table.push(v);
        }
        ctx.const_slabs_len = ctx.arena.slabs.len();
        ctx.const_next_slab_words = ctx.arena.next_slab_words;
        ctx.const_bump_ptr = ctx.bump_ptr;
        ctx.const_bump_end = ctx.bump_end;
        ctx.const_bytes_used = ctx.arena.bytes_allocated(ctx.bump_ptr);
        ctx.const_bigints_len = ctx.bigints.len();
        ctx.const_bytestrings_len = ctx.bytestrings.len();
        ctx.const_strings_len = ctx.strings.len();
        ctx.const_datas_len = ctx.datas.len();
        ctx.const_g1_len = ctx.bls_g1s.len();
        ctx.const_g2_len = ctx.bls_g2s.len();
        ctx.const_ml_len = ctx.bls_mls.len();
        ctx.const_arrays_len = ctx.arrays.len();
        ctx.const_values_len = ctx.values.len();
        ctx
    }

    pub fn reset(&mut self, budget: ExBudget, track_budget: bool) {
        self.arena.slabs.truncate(self.const_slabs_len);
        self.arena.next_slab_words = self.const_next_slab_words;
        self.bump_ptr = self.const_bump_ptr;
        self.bump_end = self.const_bump_end;
        self.bigints.truncate(self.const_bigints_len);
        self.bytestrings.truncate(self.const_bytestrings_len);
        self.strings.truncate(self.const_strings_len);
        self.datas.truncate(self.const_datas_len);
        self.bls_g1s.truncate(self.const_g1_len);
        self.bls_g2s.truncate(self.const_g2_len);
        self.bls_mls.truncate(self.const_ml_len);
        self.arrays.truncate(self.const_arrays_len);
        self.values.truncate(self.const_values_len);
        self.partial_builtins.clear();
        self.logs.clear();
        self.error = None;
        self.cpu_budget = budget.cpu;
        self.mem_budget = budget.mem;
        self.initial_budget = budget;
        self.track_budget = track_budget;
    }

    /// Shared view of the pinned 32 MiB ILP32 linear memory.
    pub fn linear_mem(&self) -> &[u8] {
        &self.linear_mem
    }

    /// Mutable view of the pinned 32 MiB ILP32 linear memory.
    pub fn linear_mem_mut(&mut self) -> &mut [u8] {
        &mut self.linear_mem
    }

    /// BLAKE2b-256 digest of the first `len` bytes of linear memory.
    ///
    /// Panics if `len > linear_mem.len()`.
    pub fn linear_mem_blake2b_256(&self, len: usize) -> [u8; 32] {
        assert!(
            len <= self.linear_mem.len(),
            "linear_mem_blake2b_256: len {len} exceeds linear memory {}",
            self.linear_mem.len()
        );
        crate::builtins::blake2b_256(&self.linear_mem[..len])
            .try_into()
            .expect("blake2b-256 digest is 32 bytes")
    }

    /// Snapshot the current allocation watermark of this context.
    ///
    /// Host-only: call with zero JIT frames live (e.g. right after the
    /// guest `init` closure returns). Pair with [`Self::reset_to_watermark`].
    pub fn save_watermark(&self) -> ArenaWatermark {
        ArenaWatermark {
            slabs_len: self.arena.slabs.len(),
            next_slab_words: self.arena.next_slab_words,
            bump_ptr: self.bump_ptr as usize,
            bump_end: self.bump_end as usize,
            bigints_len: self.bigints.len(),
            bytestrings_len: self.bytestrings.len(),
            strings_len: self.strings.len(),
            datas_len: self.datas.len(),
            g1_len: self.bls_g1s.len(),
            g2_len: self.bls_g2s.len(),
            ml_len: self.bls_mls.len(),
            arrays_len: self.arrays.len(),
            values_len: self.values.len(),
            partial_builtins_len: self.partial_builtins.len(),
            const_table_len: self.const_table.len(),
            logs_len: self.logs.len(),
            types_len: self.type_interner.types.len(),
            cpu_budget: self.cpu_budget,
            mem_budget: self.mem_budget,
            initial_cpu: self.initial_budget.cpu,
            initial_mem: self.initial_budget.mem,
            track_budget: self.track_budget,
        }
    }

    /// Rewind arena and pool allocations to a previously saved watermark.
    ///
    /// Rewinds the bump cursor and truncates extra arena slabs (the primary
    /// slab is never freed when the watermark includes it), truncates every
    /// `Vec` pool (bigints, bytestrings, strings, datas, BLS elements,
    /// arrays, values, partial builtins, const table, logs, interned types),
    /// clears the sticky error, and restores the saved budgets. Arena-backed
    /// objects (pairs, lists, constrs, closures) allocated after the
    /// watermark are invalidated. Linear memory contents are preserved.
    ///
    /// Host-only: call only when zero JIT frames are live; any `Val` pointing
    /// into post-watermark allocations must not be used afterwards.
    pub fn reset_to_watermark(&mut self, wm: ArenaWatermark) {
        if wm.slabs_len >= 1 && wm.slabs_len <= self.arena.slabs.len() {
            self.arena.slabs.truncate(wm.slabs_len);
            self.arena.next_slab_words = wm.next_slab_words;
            self.bump_ptr = wm.bump_ptr as *mut u8;
            self.bump_end = wm.bump_end as *mut u8;
        }
        self.bigints.truncate(wm.bigints_len);
        self.bytestrings.truncate(wm.bytestrings_len);
        self.strings.truncate(wm.strings_len);
        self.datas.truncate(wm.datas_len);
        self.bls_g1s.truncate(wm.g1_len);
        self.bls_g2s.truncate(wm.g2_len);
        self.bls_mls.truncate(wm.ml_len);
        self.arrays.truncate(wm.arrays_len);
        self.values.truncate(wm.values_len);
        self.partial_builtins.truncate(wm.partial_builtins_len);
        self.const_table.truncate(wm.const_table_len);
        self.logs.truncate(wm.logs_len);
        self.type_interner.types.truncate(wm.types_len);
        let types_len = wm.types_len as u64;
        self.type_interner.map.retain(|_, id| *id < types_len);
        self.error = None;
        self.cpu_budget = wm.cpu_budget;
        self.mem_budget = wm.mem_budget;
        self.initial_budget = ExBudget::new(wm.initial_cpu, wm.initial_mem);
        self.track_budget = wm.track_budget;
    }

    fn mem_addr(&self, v: Val, name: &str) -> Result<usize, EvalError> {
        let n = self.as_i64_fast(v, name)?;
        if n < 0 || n > u32::MAX as i64 {
            return Err(EvalError::BuiltinError(format!(
                "{name}: linear memory address out of range: {n}"
            )));
        }
        Ok(n as usize)
    }

    fn mem_check_range(
        &self,
        name: &str,
        addr: usize,
        width: usize,
    ) -> Result<std::ops::Range<usize>, EvalError> {
        let end = addr.checked_add(width).ok_or_else(|| {
            EvalError::BuiltinError(format!("{name}: linear memory out of bounds"))
        })?;
        if end > self.linear_mem_len {
            return Err(EvalError::BuiltinError(format!(
                "{name}: linear memory out of bounds (addr {addr} + {width} > {})",
                self.linear_mem_len
            )));
        }
        Ok(addr..end)
    }

    pub fn arena_bytes_used(&self) -> usize {
        self.arena
            .bytes_allocated(self.bump_ptr)
            .saturating_sub(self.const_bytes_used)
    }

    #[inline]
    pub fn arena_alloc(&mut self, bytes: usize) -> *mut u8 {
        let aligned = (bytes + 7) & !7;
        let ptr = self.bump_ptr as usize;
        let end = self.bump_end as usize;
        if ptr + aligned <= end {
            self.bump_ptr = (ptr + aligned) as *mut u8;
            ptr as *mut u8
        } else {
            let (new_ptr, new_end) = self.arena.alloc_slab(aligned);
            self.bump_ptr = unsafe { new_ptr.add(aligned) };
            self.bump_end = new_end;
            new_ptr
        }
    }

    pub fn spent(&self) -> ExBudget {
        ExBudget {
            cpu: self.initial_budget.cpu - self.cpu_budget.max(0),
            mem: self.initial_budget.mem - self.mem_budget.max(0),
        }
    }

    fn alloc_pool_ref(&mut self, header: u64, pool_idx: u64) -> Val {
        let ptr = self.arena_alloc(std::mem::size_of::<PoolRefObj>()) as *mut PoolRefObj;
        unsafe {
            ptr.write(PoolRefObj { header, pool_idx });
        }
        (ptr as u64) | TAG_HEAP
    }

    fn alloc_slice_pool_ref(
        &mut self,
        header: u64,
        pool_idx: u64,
        data_ptr: usize,
        len: u64,
    ) -> Val {
        let ptr = self.arena_alloc(std::mem::size_of::<SlicePoolRefObj>()) as *mut SlicePoolRefObj;
        unsafe {
            ptr.write(SlicePoolRefObj {
                header,
                pool_idx,
                data_ptr,
                len,
            });
        }
        (ptr as u64) | TAG_HEAP
    }

    pub fn alloc_bigint(&mut self, n: BigInt) -> Val {
        if let Some(small) = n.to_i64()
            && (MIN_FIXNUM..=MAX_FIXNUM).contains(&small)
        {
            return encode_fixnum(small);
        }
        let idx = self.bigints.len() as u64;
        self.bigints.push(n);
        self.alloc_pool_ref(HEAP_BIGINT, idx)
    }

    pub fn alloc_bytestring(&mut self, bs: Vec<u8>) -> Val {
        let data_ptr = bs.as_ptr() as usize;
        let len = bs.len() as u64;
        let idx = self.bytestrings.len() as u64;
        self.bytestrings.push(bs);
        self.alloc_slice_pool_ref(HEAP_BYTESTRING, idx, data_ptr, len)
    }

    pub fn alloc_string(&mut self, s: String) -> Val {
        let idx = self.strings.len() as u64;
        self.strings.push(s);
        self.alloc_pool_ref(HEAP_STRING, idx)
    }

    pub fn alloc_data(&mut self, d: PlutusData) -> Val {
        let idx = self.datas.len() as u64;
        self.datas.push(d);
        self.alloc_pool_ref(HEAP_DATA, idx)
    }

    pub fn alloc_bls_g1(&mut self, g: BlsG1) -> Val {
        let idx = self.bls_g1s.len() as u64;
        self.bls_g1s.push(g);
        self.alloc_pool_ref(HEAP_BLS_G1, idx)
    }

    pub fn alloc_bls_g2(&mut self, g: BlsG2) -> Val {
        let idx = self.bls_g2s.len() as u64;
        self.bls_g2s.push(g);
        self.alloc_pool_ref(HEAP_BLS_G2, idx)
    }

    pub fn alloc_bls_ml(&mut self, m: BlsMlResult) -> Val {
        let idx = self.bls_mls.len() as u64;
        self.bls_mls.push(m);
        self.alloc_pool_ref(HEAP_BLS_ML, idx)
    }

    pub fn alloc_array(&mut self, elem_ty_id: u64, items: Vec<Val>) -> Val {
        let data_ptr = items.as_ptr() as usize;
        let len = items.len() as u64;
        let idx = self.arrays.len() as u64;
        self.arrays.push((elem_ty_id, items));
        self.alloc_slice_pool_ref(HEAP_ARRAY, idx, data_ptr, len)
    }

    pub fn alloc_value(&mut self, v: PlutusValue) -> Val {
        let idx = self.values.len() as u64;
        self.values.push(v);
        self.alloc_pool_ref(HEAP_VALUE, idx)
    }

    pub fn alloc_pair(&mut self, fst_ty: &Type, snd_ty: &Type, fst: Val, snd: Val) -> Val {
        let fst_ty_id = self.type_interner.intern(fst_ty);
        let snd_ty_id = self.type_interner.intern(snd_ty);
        let ptr = self.arena_alloc(std::mem::size_of::<PairObj>()) as *mut PairObj;
        unsafe {
            ptr.write(PairObj {
                header: HEAP_PAIR,
                fst,
                snd,
                fst_ty_id,
                snd_ty_id,
            });
        }
        (ptr as u64) | TAG_HEAP
    }

    pub fn alloc_list_raw(&mut self, elem_ty_id: u64, head: *const ConsNode) -> Val {
        let ptr = self.arena_alloc(std::mem::size_of::<ListObj>()) as *mut ListObj;
        unsafe {
            ptr.write(ListObj {
                header: HEAP_LIST,
                elem_ty_id,
                head,
            });
        }
        (ptr as u64) | TAG_HEAP
    }

    pub fn alloc_cons_node(&mut self, head: Val, next: *const ConsNode) -> *const ConsNode {
        let ptr = self.arena_alloc(std::mem::size_of::<ConsNode>()) as *mut ConsNode;
        unsafe {
            ptr.write(ConsNode { head, next });
        }
        ptr as *const ConsNode
    }

    pub fn alloc_constant(&mut self, c: &Constant) -> Val {
        match c {
            Constant::Integer(n) => self.alloc_bigint(n.clone()),
            Constant::ByteString(bs) => self.alloc_bytestring(bs.clone()),
            Constant::String(s) => self.alloc_string(s.clone()),
            Constant::Unit => VAL_UNIT,
            Constant::Bool(b) => encode_bool(*b),
            Constant::ProtoList(ty, items) => {
                let elem_ty_id = self.type_interner.intern(ty);
                let mut node: *const ConsNode = ptr::null();
                for item in items.iter().rev() {
                    let item_val = self.alloc_constant(item);
                    node = self.alloc_cons_node(item_val, node);
                }
                self.alloc_list_raw(elem_ty_id, node)
            }
            Constant::ProtoPair(a, b, fst, snd) => {
                let fst_v = self.alloc_constant(fst);
                let snd_v = self.alloc_constant(snd);
                self.alloc_pair(a, b, fst_v, snd_v)
            }
            Constant::Data(d) => self.alloc_data(d.clone()),
            Constant::Bls12_381G1(g) => self.alloc_bls_g1(*g),
            Constant::Bls12_381G2(g) => self.alloc_bls_g2(*g),
            Constant::Bls12_381MlResult(m) => self.alloc_bls_ml(m.clone()),
            Constant::Array(ty, items) => {
                let elem_ty_id = self.type_interner.intern(ty);
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    vals.push(self.alloc_constant(item));
                }
                self.alloc_array(elem_ty_id, vals)
            }
            Constant::Value(v) => self.alloc_value(v.clone()),
        }
    }

    pub fn alloc_partial_builtin(&mut self, pb: PartialBuiltin) -> Val {
        let idx = self.partial_builtins.len() as u64;
        self.partial_builtins.push(pb);
        self.alloc_pool_ref(HEAP_PARTIAL_BUILTIN, idx)
    }

    pub fn val_type(&self, v: Val) -> Option<Type> {
        if (v & 1) == 0 {
            return Some(Type::Integer);
        }
        match v {
            VAL_UNIT => return Some(Type::Unit),
            VAL_FALSE | VAL_TRUE => return Some(Type::Bool),
            _ => {}
        }
        if (v & TAG_MASK) != TAG_HEAP {
            return None;
        }
        let ptr = (v - TAG_HEAP) as *const u64;
        let header = unsafe { *ptr };
        match header {
            HEAP_BIGINT => Some(Type::Integer),
            HEAP_BYTESTRING => Some(Type::ByteString),
            HEAP_STRING => Some(Type::String),
            HEAP_DATA => Some(Type::Data),
            HEAP_BLS_G1 => Some(Type::Bls12_381G1Element),
            HEAP_BLS_G2 => Some(Type::Bls12_381G2Element),
            HEAP_BLS_ML => Some(Type::Bls12_381MlResult),
            HEAP_VALUE => Some(Type::Value),
            HEAP_ARRAY => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                let elem_ty_id = self.arrays[obj.pool_idx as usize].0;
                let elem = self.type_interner.get(elem_ty_id)?.clone();
                Some(Type::Array(Box::new(elem)))
            },
            HEAP_PAIR => unsafe {
                let p = &*(ptr as *const PairObj);
                let a = self.type_interner.get(p.fst_ty_id)?.clone();
                let b = self.type_interner.get(p.snd_ty_id)?.clone();
                Some(Type::Pair(Box::new(a), Box::new(b)))
            },
            HEAP_LIST => unsafe {
                let l = &*(ptr as *const ListObj);
                let elem = self.type_interner.get(l.elem_ty_id)?.clone();
                Some(Type::List(Box::new(elem)))
            },
            _ => None,
        }
    }

    pub fn val_to_constant(&self, v: Val) -> Result<Constant, EvalError> {
        if (v & 1) == 0 {
            return Ok(Constant::Integer(BigInt::from(decode_fixnum_unchecked(v))));
        }
        match v {
            VAL_UNIT => return Ok(Constant::Unit),
            VAL_FALSE => return Ok(Constant::Bool(false)),
            VAL_TRUE => return Ok(Constant::Bool(true)),
            _ => {}
        }
        if (v & TAG_MASK) != TAG_HEAP {
            return Err(EvalError::TypeError("expected constant value".into()));
        }
        let ptr = (v - TAG_HEAP) as *const u64;
        let header = unsafe { *ptr };
        match header {
            HEAP_BIGINT => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Integer(
                    self.bigints[obj.pool_idx as usize].clone(),
                ))
            },
            HEAP_BYTESTRING => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::ByteString(
                    self.bytestrings[obj.pool_idx as usize].clone(),
                ))
            },
            HEAP_STRING => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::String(
                    self.strings[obj.pool_idx as usize].clone(),
                ))
            },
            HEAP_DATA => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Data(self.datas[obj.pool_idx as usize].clone()))
            },
            HEAP_BLS_G1 => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Bls12_381G1(self.bls_g1s[obj.pool_idx as usize]))
            },
            HEAP_BLS_G2 => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Bls12_381G2(self.bls_g2s[obj.pool_idx as usize]))
            },
            HEAP_BLS_ML => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Bls12_381MlResult(
                    self.bls_mls[obj.pool_idx as usize].clone(),
                ))
            },
            HEAP_VALUE => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                Ok(Constant::Value(
                    self.values[obj.pool_idx as usize].clone(),
                ))
            },
            HEAP_ARRAY => unsafe {
                let obj = &*(ptr as *const PoolRefObj);
                let (elem_ty_id, items) = &self.arrays[obj.pool_idx as usize];
                let elem_ty = self.type_interner.get(*elem_ty_id).unwrap().clone();
                let mut out = Vec::with_capacity(items.len());
                for &item in items {
                    out.push(self.val_to_constant(item)?);
                }
                Ok(Constant::Array(elem_ty, out))
            },
            HEAP_PAIR => unsafe {
                let p = &*(ptr as *const PairObj);
                let a = self.type_interner.get(p.fst_ty_id).unwrap().clone();
                let b = self.type_interner.get(p.snd_ty_id).unwrap().clone();
                let fst = self.val_to_constant(p.fst)?;
                let snd = self.val_to_constant(p.snd)?;
                Ok(Constant::ProtoPair(a, b, Box::new(fst), Box::new(snd)))
            },
            HEAP_LIST => unsafe {
                let l = &*(ptr as *const ListObj);
                let elem_ty = self.type_interner.get(l.elem_ty_id).unwrap().clone();
                let mut items = Vec::new();
                let mut cur = l.head;
                while !cur.is_null() {
                    let node = &*cur;
                    items.push(self.val_to_constant(node.head)?);
                    cur = node.next;
                }
                Ok(Constant::ProtoList(elem_ty, items))
            },
            _ => Err(EvalError::TypeError("expected constant value".into())),
        }
    }

    pub fn val_to_term_with<F>(&self, v: Val, custom_discharge: &F) -> Result<Term, EvalError>
    where
        F: Fn(&Self, Val) -> Option<Result<Term, EvalError>>,
    {
        if v == VAL_ERR {
            return Err(self
                .error
                .clone()
                .unwrap_or(EvalError::ExplicitError));
        }
        if let Some(res) = custom_discharge(self, v) {
            return res;
        }
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            let header = unsafe { *ptr };
            match header {
                HEAP_CONSTR => unsafe {
                    let c = &*(ptr as *const ConstrObj);
                    let fields_ptr = (ptr as *const u8).add(CONSTR_HEADER_SIZE) as *const Val;
                    let slice = std::slice::from_raw_parts(fields_ptr, c.fields_len as usize);
                    let mut out_fields = Vec::with_capacity(slice.len());
                    for &f in slice {
                        out_fields.push(self.val_to_term_with(f, custom_discharge)?);
                    }
                    return Ok(Term::Constr {
                        tag: c.ctor_tag,
                        fields: out_fields,
                    });
                },
                HEAP_PARTIAL_BUILTIN => unsafe {
                    let obj = &*(ptr as *const PoolRefObj);
                    let pb = &self.partial_builtins[obj.pool_idx as usize];
                    let mut t = Term::Builtin(pb.builtin);
                    let applied_forces = pb
                        .builtin
                        .force_count()
                        .saturating_sub(pb.forces_remaining);
                    for _ in 0..applied_forces {
                        t = Term::Force(Box::new(t));
                    }
                    for &a in &pb.args {
                        t = Term::Apply(
                            Box::new(t),
                            Box::new(self.val_to_term_with(a, custom_discharge)?),
                        );
                    }
                    return Ok(t);
                },
                _ => {}
            }
        }
        Ok(Term::Constant(self.val_to_constant(v)?))
    }

    pub fn val_to_output(&self, v: Val) -> Result<OutputValue, EvalError> {
        if v == VAL_ERR {
            return Err(self
                .error
                .clone()
                .unwrap_or(EvalError::ExplicitError));
        }
        if (v & 1) == 0 || v == VAL_UNIT || v == VAL_FALSE || v == VAL_TRUE {
            return Ok(OutputValue::Constant(self.val_to_constant(v)?));
        }
        match v & TAG_MASK {
            TAG_CLOSURE => Ok(OutputValue::Closure),
            TAG_DELAY => Ok(OutputValue::Delay),
            TAG_HEAP => {
                let ptr = (v - TAG_HEAP) as *const u64;
                let header = unsafe { *ptr };
                match header {
                    HEAP_CONSTR => unsafe {
                        let c = &*(ptr as *const ConstrObj);
                        let fields_ptr = (ptr as *const u8).add(CONSTR_HEADER_SIZE) as *const Val;
                        let slice = std::slice::from_raw_parts(fields_ptr, c.fields_len as usize);
                        let mut out_fields = Vec::with_capacity(slice.len());
                        for &f in slice {
                            out_fields.push(self.val_to_output(f)?);
                        }
                        Ok(OutputValue::Constr(c.ctor_tag, out_fields))
                    },
                    HEAP_PARTIAL_BUILTIN => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        let pb = &self.partial_builtins[obj.pool_idx as usize];
                        Ok(OutputValue::Builtin(pb.builtin))
                    },
                    _ => Ok(OutputValue::Constant(self.val_to_constant(v)?)),
                }
            }
            _ => Err(EvalError::TypeError("corrupt tagged value".into())),
        }
    }

    pub fn alloc_constr(&mut self, ctor_tag: u64, fields: &[Val]) -> Val {
        alloc_coerced_constr(self, ctor_tag, fields)
    }

    #[inline]
    pub fn call_closure(&mut self, func: Val, arg: Val) -> Val {
        if (func & TAG_MASK) == TAG_CLOSURE {
            let base = (func - TAG_CLOSURE) as *const u8;
            let obj = unsafe { &*(base as *const ClosureObj) };
            let env_ptr = unsafe { base.add(CLOSURE_HEADER_SIZE) as *const Val };
            let f: extern "C" fn(*mut RuntimeCtx, *const Val, Val) -> Val =
                unsafe { std::mem::transmute(obj.code_ptr) };
            return f(self as *mut RuntimeCtx, env_ptr, arg);
        }
        unsafe { rt_apply_slow(self as *mut RuntimeCtx, func, arg) }
    }

    pub fn raw_constr_fields(&self, v: Val) -> Result<(u64, &[Val]), EvalError> {
        if v == VAL_ERR {
            return Err(self.error.clone().unwrap_or(EvalError::ExplicitError));
        }
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_CONSTR {
                let c = unsafe { &*(ptr as *const ConstrObj) };
                let fields_ptr = unsafe { (ptr as *const u8).add(CONSTR_HEADER_SIZE) as *const Val };
                let slice = unsafe { std::slice::from_raw_parts(fields_ptr, c.fields_len as usize) };
                return Ok((c.ctor_tag, slice));
            }
        }
        Err(EvalError::TypeError("expected Constr".into()))
    }

    pub fn raw_bytestring(&self, v: Val) -> Result<&[u8], EvalError> {
        if v == VAL_ERR {
            return Err(self.error.clone().unwrap_or(EvalError::ExplicitError));
        }
        self.as_bytestring(v)
    }

    pub fn clone_val_into(
        src: &RuntimeCtx,
        dst: &mut RuntimeCtx,
        v: Val,
        memo: &mut HashMap<Val, Val>,
    ) -> Val {
        if (v & 1) == 0 || v == VAL_UNIT || v == VAL_FALSE || v == VAL_TRUE || v == VAL_ERR {
            return v;
        }
        if let Some(&cached) = memo.get(&v) {
            return cached;
        }
        let cloned = match v & TAG_MASK {
            TAG_CLOSURE => unsafe {
                let base = (v - TAG_CLOSURE) as *const u8;
                let obj = &*(base as *const ClosureObj);
                let env_cnt = (obj.env_len & 0xFFFF_FFFF) as usize;
                let env_src = std::slice::from_raw_parts(base.add(CLOSURE_HEADER_SIZE) as *const Val, env_cnt);
                let mut cloned_env = Vec::with_capacity(env_cnt);
                for &ev in env_src {
                    cloned_env.push(Self::clone_val_into(src, dst, ev, memo));
                }
                let out_ptr = dst.arena_alloc(CLOSURE_HEADER_SIZE + env_cnt * 8);
                (out_ptr as *mut ClosureObj).write(ClosureObj {
                    code_ptr: obj.code_ptr,
                    env_len: obj.env_len,
                });
                if env_cnt > 0 {
                    ptr::copy_nonoverlapping(
                        cloned_env.as_ptr(),
                        out_ptr.add(CLOSURE_HEADER_SIZE) as *mut Val,
                        env_cnt,
                    );
                }
                (out_ptr as u64) | TAG_CLOSURE
            },
            TAG_DELAY => unsafe {
                let base = (v - TAG_DELAY) as *const u8;
                let obj = &*(base as *const DelayObj);
                let env_cnt = (obj.env_len & 0xFFFF_FFFF) as usize;
                let env_src = std::slice::from_raw_parts(base.add(DELAY_HEADER_SIZE) as *const Val, env_cnt);
                let mut cloned_env = Vec::with_capacity(env_cnt);
                for &ev in env_src {
                    cloned_env.push(Self::clone_val_into(src, dst, ev, memo));
                }
                let out_ptr = dst.arena_alloc(DELAY_HEADER_SIZE + env_cnt * 8);
                (out_ptr as *mut DelayObj).write(DelayObj {
                    code_ptr: obj.code_ptr,
                    env_len: obj.env_len,
                });
                if env_cnt > 0 {
                    ptr::copy_nonoverlapping(
                        cloned_env.as_ptr(),
                        out_ptr.add(DELAY_HEADER_SIZE) as *mut Val,
                        env_cnt,
                    );
                }
                (out_ptr as u64) | TAG_DELAY
            },
            TAG_HEAP => {
                let ptr = (v - TAG_HEAP) as *const u64;
                let header = unsafe { *ptr };
                match header {
                    HEAP_CONSTR => unsafe {
                        let c = &*(ptr as *const ConstrObj);
                        let fields_ptr = (ptr as *const u8).add(CONSTR_HEADER_SIZE) as *const Val;
                        let slice = std::slice::from_raw_parts(fields_ptr, c.fields_len as usize);
                        let mut out_fields = Vec::with_capacity(slice.len());
                        for &f in slice {
                            out_fields.push(Self::clone_val_into(src, dst, f, memo));
                        }
                        dst.alloc_constr(c.ctor_tag, &out_fields)
                    },
                    HEAP_PAIR => unsafe {
                        let p = &*(ptr as *const PairObj);
                        let a_ty = src.type_interner.get(p.fst_ty_id).unwrap().clone();
                        let b_ty = src.type_interner.get(p.snd_ty_id).unwrap().clone();
                        let fst = Self::clone_val_into(src, dst, p.fst, memo);
                        let snd = Self::clone_val_into(src, dst, p.snd, memo);
                        dst.alloc_pair(&a_ty, &b_ty, fst, snd)
                    },
                    HEAP_LIST => unsafe {
                        let l = &*(ptr as *const ListObj);
                        let elem_ty = src.type_interner.get(l.elem_ty_id).unwrap().clone();
                        let dst_ty_id = dst.type_interner.intern(&elem_ty);
                        let mut elems = Vec::new();
                        let mut cur = l.head;
                        while !cur.is_null() {
                            elems.push(Self::clone_val_into(src, dst, (*cur).head, memo));
                            cur = (*cur).next;
                        }
                        let mut node: *const ConsNode = ptr::null();
                        for ev in elems.into_iter().rev() {
                            node = dst.alloc_cons_node(ev, node);
                        }
                        dst.alloc_list_raw(dst_ty_id, node)
                    },
                    HEAP_BIGINT => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_bigint(src.bigints[obj.pool_idx as usize].clone())
                    },
                    HEAP_BYTESTRING => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_bytestring(src.bytestrings[obj.pool_idx as usize].clone())
                    },
                    HEAP_STRING => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_string(src.strings[obj.pool_idx as usize].clone())
                    },
                    HEAP_DATA => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_data(src.datas[obj.pool_idx as usize].clone())
                    },
                    HEAP_BLS_G1 => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_bls_g1(src.bls_g1s[obj.pool_idx as usize])
                    },
                    HEAP_BLS_G2 => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_bls_g2(src.bls_g2s[obj.pool_idx as usize])
                    },
                    HEAP_BLS_ML => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_bls_ml(src.bls_mls[obj.pool_idx as usize].clone())
                    },
                    HEAP_VALUE => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        dst.alloc_value(src.values[obj.pool_idx as usize].clone())
                    },
                    HEAP_ARRAY => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        let (ty_id, items) = &src.arrays[obj.pool_idx as usize];
                        let elem_ty = src.type_interner.get(*ty_id).unwrap().clone();
                        let dst_ty_id = dst.type_interner.intern(&elem_ty);
                        let mut out_items = Vec::with_capacity(items.len());
                        for &it in items {
                            out_items.push(Self::clone_val_into(src, dst, it, memo));
                        }
                        dst.alloc_array(dst_ty_id, out_items)
                    },
                    HEAP_PARTIAL_BUILTIN => unsafe {
                        let obj = &*(ptr as *const PoolRefObj);
                        let pb = &src.partial_builtins[obj.pool_idx as usize];
                        let mut new_args = Vec::with_capacity(pb.args.len());
                        for &a in &pb.args {
                            new_args.push(Self::clone_val_into(src, dst, a, memo));
                        }
                        dst.alloc_partial_builtin(PartialBuiltin {
                            builtin: pb.builtin,
                            forces_remaining: pb.forces_remaining,
                            args: new_args,
                        })
                    },
                    _ => VAL_ERR,
                }
            }
            _ => VAL_ERR,
        };
        memo.insert(v, cloned);
        cloned
    }

    pub fn set_error(&mut self, err: EvalError) -> Val {
        if self.error.is_none() {
            self.error = Some(err);
        }
        VAL_ERR
    }

    fn as_i64_fast(&self, v: Val, ctx: &str) -> Result<i64, EvalError> {
        if (v & 1) == 0 {
            return Ok(decode_fixnum_unchecked(v));
        }
        self.as_bigint(v)?
            .to_i64()
            .ok_or_else(|| EvalError::BuiltinError(format!("{ctx}: integer out of i64 range")))
    }

    fn as_bigint(&self, v: Val) -> Result<BigInt, EvalError> {
        if (v & 1) == 0 {
            return Ok(BigInt::from(decode_fixnum_unchecked(v)));
        }
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_BIGINT {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(self.bigints[obj.pool_idx as usize].clone());
            }
        }
        Err(EvalError::TypeError("expected integer".into()))
    }

    fn as_bytestring(&self, v: Val) -> Result<&[u8], EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_BYTESTRING {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(&self.bytestrings[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected bytestring".into()))
    }

    fn as_string(&self, v: Val) -> Result<&str, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_STRING {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(&self.strings[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected string".into()))
    }

    fn as_data(&self, v: Val) -> Result<&PlutusData, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_DATA {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(&self.datas[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected data".into()))
    }

    fn as_pair(&self, v: Val) -> Result<(Val, Val), EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_PAIR {
                let p = unsafe { &*(ptr as *const PairObj) };
                return Ok((p.fst, p.snd));
            }
        }
        Err(EvalError::TypeError("expected pair".into()))
    }

    fn as_list(&self, v: Val) -> Result<(u64, *const ConsNode), EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_LIST {
                let l = unsafe { &*(ptr as *const ListObj) };
                return Ok((l.elem_ty_id, l.head));
            }
        }
        Err(EvalError::TypeError("expected list".into()))
    }

    fn as_bool(&self, v: Val) -> Result<bool, EvalError> {
        match v {
            VAL_TRUE => Ok(true),
            VAL_FALSE => Ok(false),
            _ => Err(EvalError::TypeError("expected bool".into())),
        }
    }

    fn as_unit(&self, v: Val) -> Result<(), EvalError> {
        if v == VAL_UNIT {
            Ok(())
        } else {
            Err(EvalError::TypeError("expected unit".into()))
        }
    }

    fn as_g1(&self, v: Val) -> Result<BlsG1, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_BLS_G1 {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(self.bls_g1s[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected bls12_381_G1_element".into()))
    }

    fn as_g2(&self, v: Val) -> Result<BlsG2, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_BLS_G2 {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(self.bls_g2s[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected bls12_381_G2_element".into()))
    }

    fn as_ml(&self, v: Val) -> Result<&BlsMlResult, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_BLS_ML {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(&self.bls_mls[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected bls12_381_mlresult".into()))
    }

    fn as_array(&self, v: Val) -> Result<(u64, &[Val]), EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_ARRAY {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                let (ty_id, ref vec) = self.arrays[obj.pool_idx as usize];
                return Ok((ty_id, vec.as_slice()));
            }
        }
        Err(EvalError::TypeError("expected array".into()))
    }

    fn as_value(&self, v: Val) -> Result<&PlutusValue, EvalError> {
        if (v & TAG_MASK) == TAG_HEAP {
            let ptr = (v - TAG_HEAP) as *const u64;
            if unsafe { *ptr } == HEAP_VALUE {
                let obj = unsafe { &*(ptr as *const PoolRefObj) };
                return Ok(&self.values[obj.pool_idx as usize]);
            }
        }
        Err(EvalError::TypeError("expected value".into()))
    }

    pub fn eval_builtin_slice(&mut self, b: Builtin, args: &[Val]) -> Val {
        match self.eval_builtin_inner(b, args) {
            Ok(v) => v,
            Err(e) => self.set_error(e),
        }
    }

    fn eval_builtin_inner(&mut self, b: Builtin, args: &[Val]) -> Result<Val, EvalError> {
        // Fast path for fixnum arithmetic when called via slow-path (e.g. partial application).
        match b {
            Builtin::AddInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    if let Some(sum) = a.checked_add(b)
                        && (MIN_FIXNUM..=MAX_FIXNUM).contains(&sum)
                    {
                        return Ok(encode_fixnum(sum));
                    }
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(self.alloc_bigint(a + b))
            }
            Builtin::SubtractInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    if let Some(diff) = a.checked_sub(b)
                        && (MIN_FIXNUM..=MAX_FIXNUM).contains(&diff)
                    {
                        return Ok(encode_fixnum(diff));
                    }
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(self.alloc_bigint(a - b))
            }
            Builtin::MultiplyInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    if let Some(prod) = a.checked_mul(b)
                        && (MIN_FIXNUM..=MAX_FIXNUM).contains(&prod)
                    {
                        return Ok(encode_fixnum(prod));
                    }
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(self.alloc_bigint(a * b))
            }
            Builtin::DivideInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    let q = builtins::i64_div_floor(a, b)?;
                    if (MIN_FIXNUM..=MAX_FIXNUM).contains(&q) {
                        return Ok(encode_fixnum(q));
                    }
                    return Ok(self.alloc_bigint(BigInt::from(q)));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                let (q, _) = builtins::div_mod_floor(&a, &b)?;
                Ok(self.alloc_bigint(q))
            }
            Builtin::QuotientInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    if b == 0 {
                        return Err(EvalError::BuiltinError("division by zero".into()));
                    }
                    let q = a / b;
                    if (MIN_FIXNUM..=MAX_FIXNUM).contains(&q) {
                        return Ok(encode_fixnum(q));
                    }
                    return Ok(self.alloc_bigint(BigInt::from(q)));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                let (q, _) = builtins::quot_rem_trunc(&a, &b)?;
                Ok(self.alloc_bigint(q))
            }
            Builtin::RemainderInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    if b == 0 {
                        return Err(EvalError::BuiltinError("division by zero".into()));
                    }
                    return Ok(encode_fixnum(a % b));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                let (_, r) = builtins::quot_rem_trunc(&a, &b)?;
                Ok(self.alloc_bigint(r))
            }
            Builtin::ModInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    let a = decode_fixnum_unchecked(args[0]);
                    let b = decode_fixnum_unchecked(args[1]);
                    let r = builtins::i64_mod_floor(a, b)?;
                    return Ok(encode_fixnum(r));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                let (_, r) = builtins::div_mod_floor(&a, &b)?;
                Ok(self.alloc_bigint(r))
            }
            Builtin::EqualsInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    return Ok(encode_bool(args[0] == args[1]));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::LessThanInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    return Ok(encode_bool((args[0] as i64) < (args[1] as i64)));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(encode_bool(a < b))
            }
            Builtin::LessThanEqualsInteger => {
                if ((args[0] | args[1]) & 1) == 0 {
                    return Ok(encode_bool((args[0] as i64) <= (args[1] as i64)));
                }
                let a = self.as_bigint(args[0])?;
                let b = self.as_bigint(args[1])?;
                Ok(encode_bool(a <= b))
            }
            Builtin::AppendByteString => {
                let mut out = self.as_bytestring(args[0])?.to_vec();
                out.extend_from_slice(self.as_bytestring(args[1])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ConsByteString => {
                if (args[0] & 1) == 0 {
                    let byte_i = decode_fixnum_unchecked(args[0]);
                    let bs = self.as_bytestring(args[1])?;
                    let b = u8::try_from(byte_i).map_err(|_| {
                        EvalError::BuiltinError(format!(
                            "consByteString byte out of Word8 range: {byte_i}"
                        ))
                    })?;
                    let mut out = Vec::with_capacity(bs.len() + 1);
                    out.push(b);
                    out.extend_from_slice(bs);
                    return Ok(self.alloc_bytestring(out));
                }
                let byte = self.as_bigint(args[0])?;
                let bs = self.as_bytestring(args[1])?;
                let out = builtins::cons_bytestring(&byte, bs)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::SliceByteString => {
                let start = self.as_bigint(args[0])?;
                let len = self.as_bigint(args[1])?;
                let bs = self.as_bytestring(args[2])?;
                let out = builtins::slice_bytestring(&start, &len, bs);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::LengthOfByteString => {
                let bs = self.as_bytestring(args[0])?;
                Ok(self.alloc_bigint(BigInt::from(bs.len())))
            }
            Builtin::IndexByteString => {
                let bs = self.as_bytestring(args[0])?;
                if (args[1] & 1) == 0 {
                    let idx = decode_fixnum_unchecked(args[1]);
                    if idx >= 0 && (idx as usize) < bs.len() {
                        return Ok(encode_fixnum(bs[idx as usize] as i64));
                    }
                    return Err(EvalError::BuiltinError(format!(
                        "bytestring index out of bounds: {idx} (len {})",
                        bs.len()
                    )));
                }
                let idx = self.as_bigint(args[1])?;
                let byte = builtins::index_bytestring(bs, &idx)?;
                Ok(encode_fixnum(byte as i64))
            }
            Builtin::EqualsByteString => {
                let a = self.as_bytestring(args[0])?;
                let b = self.as_bytestring(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::LessThanByteString => {
                let a = self.as_bytestring(args[0])?;
                let b = self.as_bytestring(args[1])?;
                Ok(encode_bool(a < b))
            }
            Builtin::LessThanEqualsByteString => {
                let a = self.as_bytestring(args[0])?;
                let b = self.as_bytestring(args[1])?;
                Ok(encode_bool(a <= b))
            }
            Builtin::Sha2_256 => {
                let out = builtins::sha2_256(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::Sha3_256 => {
                let out = builtins::sha3_256(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::Blake2b_256 => {
                let out = builtins::blake2b_256(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::VerifyEd25519Signature => {
                let vk = self.as_bytestring(args[0])?;
                let msg = self.as_bytestring(args[1])?;
                let sig = self.as_bytestring(args[2])?;
                let ok = builtins::verify_ed25519_signature(vk, msg, sig)?;
                Ok(encode_bool(ok))
            }
            Builtin::AppendString => {
                let mut out = self.as_string(args[0])?.to_owned();
                out.push_str(self.as_string(args[1])?);
                Ok(self.alloc_string(out))
            }
            Builtin::EqualsString => {
                let a = self.as_string(args[0])?;
                let b = self.as_string(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::EncodeUtf8 => {
                let bs = self.as_string(args[0])?.as_bytes().to_vec();
                Ok(self.alloc_bytestring(bs))
            }
            Builtin::DecodeUtf8 => {
                let s = builtins::decode_utf8(self.as_bytestring(args[0])?)?;
                Ok(self.alloc_string(s))
            }
            Builtin::IfThenElse => {
                let cond = self.as_bool(args[0])?;
                Ok(if cond { args[1] } else { args[2] })
            }
            Builtin::ChooseUnit => {
                self.as_unit(args[0])?;
                Ok(args[1])
            }
            Builtin::Trace => {
                let msg = self.as_string(args[0])?.to_owned();
                self.logs.push(msg);
                Ok(args[1])
            }
            Builtin::FstPair => {
                let (fst, _) = self.as_pair(args[0])?;
                Ok(fst)
            }
            Builtin::SndPair => {
                let (_, snd) = self.as_pair(args[0])?;
                Ok(snd)
            }
            Builtin::ChooseList => {
                let (_, head) = self.as_list(args[0])?;
                Ok(if head.is_null() { args[1] } else { args[2] })
            }
            Builtin::MkCons => {
                let item = args[0];
                let (elem_ty_id, head) = self.as_list(args[1])?;
                let item_ty = self
                    .val_type(item)
                    .ok_or_else(|| EvalError::TypeError("mkCons item must be a constant".into()))?;
                let expected_ty = self.type_interner.get(elem_ty_id).unwrap();
                if &item_ty != expected_ty {
                    return Err(EvalError::TypeError(format!(
                        "mkCons element type mismatch: expected {expected_ty}, got {item_ty}"
                    )));
                }
                let node = self.alloc_cons_node(item, head);
                Ok(self.alloc_list_raw(elem_ty_id, node))
            }
            Builtin::HeadList => {
                let (_, head) = self.as_list(args[0])?;
                if head.is_null() {
                    return Err(EvalError::BuiltinError("headList on empty list".into()));
                }
                Ok(unsafe { (*head).head })
            }
            Builtin::TailList => {
                let (elem_ty_id, head) = self.as_list(args[0])?;
                if head.is_null() {
                    return Err(EvalError::BuiltinError("tailList on empty list".into()));
                }
                let next = unsafe { (*head).next };
                Ok(self.alloc_list_raw(elem_ty_id, next))
            }
            Builtin::NullList => {
                let (_, head) = self.as_list(args[0])?;
                Ok(encode_bool(head.is_null()))
            }
            Builtin::ChooseData => {
                let d = self.as_data(args[0])?;
                Ok(match d {
                    PlutusData::Constr(_, _) => args[1],
                    PlutusData::Map(_) => args[2],
                    PlutusData::List(_) => args[3],
                    PlutusData::Integer(_) => args[4],
                    PlutusData::Bytes(_) => args[5],
                })
            }
            Builtin::ConstrData => {
                let tag_big = self.as_bigint(args[0])?;
                let tag: u64 = (&tag_big).try_into().map_err(|_| {
                    EvalError::BuiltinError(format!("constrData negative or huge tag: {tag_big}"))
                })?;
                let (elem_ty_id, mut cur) = self.as_list(args[1])?;
                let data_ty_id = self.type_interner.intern(&Type::Data);
                if elem_ty_id != data_ty_id {
                    return Err(EvalError::TypeError("constrData expects list of data".into()));
                }
                let mut fields = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    fields.push(self.as_data(node.head)?.clone());
                    cur = node.next;
                }
                Ok(self.alloc_data(PlutusData::Constr(tag, fields)))
            }
            Builtin::MapData => {
                let (elem_ty_id, mut cur) = self.as_list(args[0])?;
                let pair_data_ty = Type::Pair(Box::new(Type::Data), Box::new(Type::Data));
                let expected_id = self.type_interner.intern(&pair_data_ty);
                if elem_ty_id != expected_id {
                    return Err(EvalError::TypeError(
                        "mapData expects list of (pair data data)".into(),
                    ));
                }
                let mut entries = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    let (k, v) = self.as_pair(node.head)?;
                    entries.push((self.as_data(k)?.clone(), self.as_data(v)?.clone()));
                    cur = node.next;
                }
                Ok(self.alloc_data(PlutusData::Map(entries)))
            }
            Builtin::ListData => {
                let (elem_ty_id, mut cur) = self.as_list(args[0])?;
                let data_ty_id = self.type_interner.intern(&Type::Data);
                if elem_ty_id != data_ty_id {
                    return Err(EvalError::TypeError("listData expects list of data".into()));
                }
                let mut items = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    items.push(self.as_data(node.head)?.clone());
                    cur = node.next;
                }
                Ok(self.alloc_data(PlutusData::List(items)))
            }
            Builtin::IData => {
                let n = self.as_bigint(args[0])?;
                Ok(self.alloc_data(PlutusData::Integer(n)))
            }
            Builtin::BData => {
                let bs = self.as_bytestring(args[0])?.to_vec();
                Ok(self.alloc_data(PlutusData::Bytes(bs)))
            }
            Builtin::UnConstrData => {
                let (tag, fields) = match self.as_data(args[0])? {
                    PlutusData::Constr(t, f) => (*t, f.clone()),
                    _ => return Err(EvalError::BuiltinError("unConstrData on non-Constr".into())),
                };
                let tag_val = self.alloc_bigint(BigInt::from(tag));
                let data_ty_id = self.type_interner.intern(&Type::Data);
                let mut node: *const ConsNode = ptr::null();
                for f in fields.into_iter().rev() {
                    let dv = self.alloc_data(f);
                    node = self.alloc_cons_node(dv, node);
                }
                let list_val = self.alloc_list_raw(data_ty_id, node);
                let list_data_ty = Type::List(Box::new(Type::Data));
                Ok(self.alloc_pair(&Type::Integer, &list_data_ty, tag_val, list_val))
            }
            Builtin::UnMapData => {
                let entries = match self.as_data(args[0])? {
                    PlutusData::Map(e) => e.clone(),
                    _ => return Err(EvalError::BuiltinError("unMapData on non-Map".into())),
                };
                let pair_ty = Type::Pair(Box::new(Type::Data), Box::new(Type::Data));
                let pair_ty_id = self.type_interner.intern(&pair_ty);
                let mut node: *const ConsNode = ptr::null();
                for (k, v) in entries.into_iter().rev() {
                    let kv = self.alloc_data(k);
                    let vv = self.alloc_data(v);
                    let pv = self.alloc_pair(&Type::Data, &Type::Data, kv, vv);
                    node = self.alloc_cons_node(pv, node);
                }
                Ok(self.alloc_list_raw(pair_ty_id, node))
            }
            Builtin::UnListData => {
                let items = match self.as_data(args[0])? {
                    PlutusData::List(items) => items.clone(),
                    _ => return Err(EvalError::BuiltinError("unListData on non-List".into())),
                };
                let data_ty_id = self.type_interner.intern(&Type::Data);
                let mut node: *const ConsNode = ptr::null();
                for item in items.into_iter().rev() {
                    let dv = self.alloc_data(item);
                    node = self.alloc_cons_node(dv, node);
                }
                Ok(self.alloc_list_raw(data_ty_id, node))
            }
            Builtin::UnIData => {
                let n = match self.as_data(args[0])? {
                    PlutusData::Integer(n) => n.clone(),
                    _ => return Err(EvalError::BuiltinError("unIData on non-Integer".into())),
                };
                Ok(self.alloc_bigint(n))
            }
            Builtin::UnBData => {
                let bs = match self.as_data(args[0])? {
                    PlutusData::Bytes(b) => b.clone(),
                    _ => return Err(EvalError::BuiltinError("unBData on non-Bytes".into())),
                };
                Ok(self.alloc_bytestring(bs))
            }
            Builtin::EqualsData => {
                let a = self.as_data(args[0])?;
                let b = self.as_data(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::MkPairData => {
                self.as_data(args[0])?;
                self.as_data(args[1])?;
                Ok(self.alloc_pair(&Type::Data, &Type::Data, args[0], args[1]))
            }
            Builtin::MkNilData => {
                self.as_unit(args[0])?;
                let data_ty_id = self.type_interner.intern(&Type::Data);
                Ok(self.alloc_list_raw(data_ty_id, ptr::null()))
            }
            Builtin::MkNilPairData => {
                self.as_unit(args[0])?;
                let pair_ty = Type::Pair(Box::new(Type::Data), Box::new(Type::Data));
                let pair_ty_id = self.type_interner.intern(&pair_ty);
                Ok(self.alloc_list_raw(pair_ty_id, ptr::null()))
            }
            Builtin::SerialiseData => {
                let out = builtins::serialise_data(self.as_data(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::VerifyEcdsaSecp256k1Signature => {
                let vk = self.as_bytestring(args[0])?;
                let msg = self.as_bytestring(args[1])?;
                let sig = self.as_bytestring(args[2])?;
                let ok = builtins::verify_ecdsa_secp256k1_signature(vk, msg, sig)?;
                Ok(encode_bool(ok))
            }
            Builtin::VerifySchnorrSecp256k1Signature => {
                let vk = self.as_bytestring(args[0])?;
                let msg = self.as_bytestring(args[1])?;
                let sig = self.as_bytestring(args[2])?;
                let ok = builtins::verify_schnorr_secp256k1_signature(vk, msg, sig)?;
                Ok(encode_bool(ok))
            }
            Builtin::Bls12_381_G1_add => {
                let a = self.as_g1(args[0])?;
                let b = self.as_g1(args[1])?;
                Ok(self.alloc_bls_g1(builtins::bls_g1_add(&a, &b)))
            }
            Builtin::Bls12_381_G1_neg => {
                let a = self.as_g1(args[0])?;
                Ok(self.alloc_bls_g1(builtins::bls_g1_neg(&a)))
            }
            Builtin::Bls12_381_G1_scalarMul => {
                let s = self.as_bigint(args[0])?;
                let p = self.as_g1(args[1])?;
                Ok(self.alloc_bls_g1(builtins::bls_g1_scalar_mul(&s, &p)?))
            }
            Builtin::Bls12_381_G1_equal => {
                let a = self.as_g1(args[0])?;
                let b = self.as_g1(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::Bls12_381_G1_compress => {
                let a = self.as_g1(args[0])?;
                Ok(self.alloc_bytestring(a.compress().to_vec()))
            }
            Builtin::Bls12_381_G1_uncompress => {
                let bs = self.as_bytestring(args[0])?;
                let g1 = BlsG1::from_compressed(bs).map_err(EvalError::BuiltinError)?;
                Ok(self.alloc_bls_g1(g1))
            }
            Builtin::Bls12_381_G1_hashToGroup => {
                let msg = self.as_bytestring(args[0])?;
                let dst = self.as_bytestring(args[1])?;
                Ok(self.alloc_bls_g1(builtins::bls_g1_hash_to_group(msg, dst)?))
            }
            Builtin::Bls12_381_G2_add => {
                let a = self.as_g2(args[0])?;
                let b = self.as_g2(args[1])?;
                Ok(self.alloc_bls_g2(builtins::bls_g2_add(&a, &b)))
            }
            Builtin::Bls12_381_G2_neg => {
                let a = self.as_g2(args[0])?;
                Ok(self.alloc_bls_g2(builtins::bls_g2_neg(&a)))
            }
            Builtin::Bls12_381_G2_scalarMul => {
                let s = self.as_bigint(args[0])?;
                let p = self.as_g2(args[1])?;
                Ok(self.alloc_bls_g2(builtins::bls_g2_scalar_mul(&s, &p)?))
            }
            Builtin::Bls12_381_G2_equal => {
                let a = self.as_g2(args[0])?;
                let b = self.as_g2(args[1])?;
                Ok(encode_bool(a == b))
            }
            Builtin::Bls12_381_G2_compress => {
                let a = self.as_g2(args[0])?;
                Ok(self.alloc_bytestring(a.compress().to_vec()))
            }
            Builtin::Bls12_381_G2_uncompress => {
                let bs = self.as_bytestring(args[0])?;
                let g2 = BlsG2::from_compressed(bs).map_err(EvalError::BuiltinError)?;
                Ok(self.alloc_bls_g2(g2))
            }
            Builtin::Bls12_381_G2_hashToGroup => {
                let msg = self.as_bytestring(args[0])?;
                let dst = self.as_bytestring(args[1])?;
                Ok(self.alloc_bls_g2(builtins::bls_g2_hash_to_group(msg, dst)?))
            }
            Builtin::Bls12_381_millerLoop => {
                let p = self.as_g1(args[0])?;
                let q = self.as_g2(args[1])?;
                Ok(self.alloc_bls_ml(builtins::bls_miller_loop(&p, &q)))
            }
            Builtin::Bls12_381_mulMlResult => {
                let a = self.as_ml(args[0])?;
                let b = self.as_ml(args[1])?;
                Ok(self.alloc_bls_ml(builtins::bls_mul_ml_result(a, b)))
            }
            Builtin::Bls12_381_finalVerify => {
                let a = self.as_ml(args[0])?;
                let b = self.as_ml(args[1])?;
                Ok(encode_bool(builtins::bls_final_verify(a, b)))
            }
            Builtin::Keccak_256 => {
                let out = builtins::keccak_256(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::Blake2b_224 => {
                let out = builtins::blake2b_224(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::IntegerToByteString => {
                let be = self.as_bool(args[0])?;
                let len = self.as_bigint(args[1])?;
                let n = self.as_bigint(args[2])?;
                let out = builtins::integer_to_bytestring(be, &len, &n)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ByteStringToInteger => {
                let be = self.as_bool(args[0])?;
                let bs = self.as_bytestring(args[1])?;
                Ok(self.alloc_bigint(builtins::bytestring_to_integer(be, bs)))
            }
            Builtin::AndByteString => {
                let pad = self.as_bool(args[0])?;
                let a = self.as_bytestring(args[1])?;
                let b = self.as_bytestring(args[2])?;
                let out = builtins::binary_bitwise(0, pad, a, b);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::OrByteString => {
                let pad = self.as_bool(args[0])?;
                let a = self.as_bytestring(args[1])?;
                let b = self.as_bytestring(args[2])?;
                let out = builtins::binary_bitwise(1, pad, a, b);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::XorByteString => {
                let pad = self.as_bool(args[0])?;
                let a = self.as_bytestring(args[1])?;
                let b = self.as_bytestring(args[2])?;
                let out = builtins::binary_bitwise(2, pad, a, b);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ComplementByteString => {
                let out = builtins::complement_bytestring(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ReadBit => {
                let bs = self.as_bytestring(args[0])?;
                let idx = self.as_bigint(args[1])?;
                Ok(encode_bool(builtins::read_bit(bs, &idx)?))
            }
            Builtin::WriteBits => {
                let int_ty_id = self.type_interner.intern(&Type::Integer);
                let (elem_ty_id, mut cur) = self.as_list(args[1])?;
                if elem_ty_id != int_ty_id {
                    return Err(EvalError::TypeError("writeBits expects (list integer)".into()));
                }
                let bit = self.as_bool(args[2])?;
                let mut indices = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    indices.push(self.as_bigint(node.head)?);
                    cur = node.next;
                }
                let bs = self.as_bytestring(args[0])?;
                let out = builtins::write_bits(bs, &indices, bit)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ReplicateByte => {
                let len = self.as_bigint(args[0])?;
                let byte = self.as_bigint(args[1])?;
                let out = builtins::replicate_byte(&len, &byte)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ShiftByteString => {
                let bs = self.as_bytestring(args[0])?;
                let shift = self.as_bigint(args[1])?;
                let out = builtins::shift_bytestring(bs, &shift)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::RotateByteString => {
                let bs = self.as_bytestring(args[0])?;
                let rot = self.as_bigint(args[1])?;
                let out = builtins::rotate_bytestring(bs, &rot)?;
                Ok(self.alloc_bytestring(out))
            }
            Builtin::CountSetBits => {
                let bs = self.as_bytestring(args[0])?;
                Ok(self.alloc_bigint(BigInt::from(builtins::count_set_bits(bs))))
            }
            Builtin::FindFirstSetBit => {
                let bs = self.as_bytestring(args[0])?;
                Ok(encode_fixnum(builtins::find_first_set_bit(bs)))
            }
            Builtin::Ripemd_160 => {
                let out = builtins::ripemd_160(self.as_bytestring(args[0])?);
                Ok(self.alloc_bytestring(out))
            }
            Builtin::ExpModInteger => {
                let b = self.as_bigint(args[0])?;
                let e = self.as_bigint(args[1])?;
                let m = self.as_bigint(args[2])?;
                Ok(self.alloc_bigint(builtins::exp_mod_integer(&b, &e, &m)?))
            }
            Builtin::DropList => {
                let n = self.as_bigint(args[0])?;
                let (elem_ty_id, mut cur) = self.as_list(args[1])?;
                if n > BigInt::from(0u8) {
                    let count: usize = (&n).try_into().unwrap_or(usize::MAX);
                    let mut dropped = 0usize;
                    while dropped < count && !cur.is_null() {
                        cur = unsafe { (*cur).next };
                        dropped += 1;
                    }
                }
                Ok(self.alloc_list_raw(elem_ty_id, cur))
            }
            Builtin::LengthOfArray => {
                let (_, items) = self.as_array(args[0])?;
                Ok(self.alloc_bigint(BigInt::from(items.len())))
            }
            Builtin::ListToArray => {
                let (elem_ty_id, mut cur) = self.as_list(args[0])?;
                let mut items = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    items.push(node.head);
                    cur = node.next;
                }
                Ok(self.alloc_array(elem_ty_id, items))
            }
            Builtin::IndexArray => {
                let (_, items) = self.as_array(args[0])?;
                let idx = self.as_bigint(args[1])?;
                let i = idx.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("indexArray: index out of Int bounds".into())
                })?;
                if i < 0 || (i as usize) >= items.len() {
                    return Err(EvalError::BuiltinError(format!(
                        "indexArray: index {i} out of bounds (len {})",
                        items.len()
                    )));
                }
                Ok(items[i as usize])
            }
            Builtin::Bls12_381_G1_multiScalarMul => {
                let (sty, mut scur) = self.as_list(args[0])?;
                let (pty, mut pcur) = self.as_list(args[1])?;
                if sty != self.type_interner.intern(&Type::Integer) {
                    return Err(EvalError::TypeError("multiScalarMul expects list of integers".into()));
                }
                if pty != self.type_interner.intern(&Type::Bls12_381G1Element) {
                    return Err(EvalError::TypeError("multiScalarMul expects list of G1 elements".into()));
                }
                let mut scalars = Vec::new();
                while !scur.is_null() {
                    let node = unsafe { &*scur };
                    scalars.push(self.as_bigint(node.head)?);
                    scur = node.next;
                }
                let mut points = Vec::new();
                while !pcur.is_null() {
                    let node = unsafe { &*pcur };
                    points.push(self.as_g1(node.head)?);
                    pcur = node.next;
                }
                Ok(self.alloc_bls_g1(builtins::bls_g1_msm(&scalars, &points)?))
            }
            Builtin::Bls12_381_G2_multiScalarMul => {
                let (sty, mut scur) = self.as_list(args[0])?;
                let (pty, mut pcur) = self.as_list(args[1])?;
                if sty != self.type_interner.intern(&Type::Integer) {
                    return Err(EvalError::TypeError("multiScalarMul expects list of integers".into()));
                }
                if pty != self.type_interner.intern(&Type::Bls12_381G2Element) {
                    return Err(EvalError::TypeError("multiScalarMul expects list of G2 elements".into()));
                }
                let mut scalars = Vec::new();
                while !scur.is_null() {
                    let node = unsafe { &*scur };
                    scalars.push(self.as_bigint(node.head)?);
                    scur = node.next;
                }
                let mut points = Vec::new();
                while !pcur.is_null() {
                    let node = unsafe { &*pcur };
                    points.push(self.as_g2(node.head)?);
                    pcur = node.next;
                }
                Ok(self.alloc_bls_g2(builtins::bls_g2_msm(&scalars, &points)?))
            }
            Builtin::InsertCoin => {
                let cs = self.as_bytestring(args[0])?;
                let tn = self.as_bytestring(args[1])?;
                let amt = self.as_bigint(args[2])?;
                let val = self.as_value(args[3])?;
                let next = builtins::value_insert_coin(cs, tn, &amt, val)?;
                Ok(self.alloc_value(next))
            }
            Builtin::LookupCoin => {
                let cs = self.as_bytestring(args[0])?;
                let tn = self.as_bytestring(args[1])?;
                let val = self.as_value(args[2])?;
                Ok(self.alloc_bigint(builtins::value_lookup_coin(cs, tn, val)))
            }
            Builtin::UnionValue => {
                let a = self.as_value(args[0])?;
                let b = self.as_value(args[1])?;
                let next = builtins::value_union(a, b)?;
                Ok(self.alloc_value(next))
            }
            Builtin::ValueContains => {
                let a = self.as_value(args[0])?;
                let b = self.as_value(args[1])?;
                Ok(encode_bool(builtins::value_contains(a, b)?))
            }
            Builtin::ValueData => {
                let v = self.as_value(args[0])?;
                let d = builtins::value_to_data(v)?;
                Ok(self.alloc_data(d))
            }
            Builtin::UnValueData => {
                let d = self.as_data(args[0])?;
                let v = builtins::un_value_data(d)?;
                Ok(self.alloc_value(v))
            }
            Builtin::ScaleValue => {
                let c = self.as_bigint(args[0])?;
                let v = self.as_value(args[1])?;
                let next = builtins::scale_value(&c, v)?;
                Ok(self.alloc_value(next))
            }
            Builtin::FfiOpen => {
                let h = ffi::ffi_open(self.as_string(args[0])?)?;
                Ok(self.alloc_bigint(BigInt::from(h)))
            }
            Builtin::FfiSym => {
                let h = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiSym: handle out of i64 range".into())
                })?;
                let ptr = ffi::ffi_sym(h, self.as_string(args[1])?)?;
                Ok(self.alloc_bigint(BigInt::from(ptr)))
            }
            Builtin::FfiCall => {
                let fn_ptr = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiCall: fn_ptr out of i64 range".into())
                })?;
                let sig = self.as_string(args[1])?.to_owned();
                let (elem_ty_id, mut cur) = self.as_list(args[2])?;
                if !cur.is_null() && elem_ty_id != self.type_interner.intern(&Type::Data) {
                    return Err(EvalError::TypeError("ffiCall expects (list data)".into()));
                }
                let mut ffi_args = Vec::new();
                while !cur.is_null() {
                    let node = unsafe { &*cur };
                    ffi_args.push(self.as_data(node.head)?.clone());
                    cur = node.next;
                }
                let res = ffi::ffi_call(fn_ptr, &sig, &ffi_args)?;
                Ok(self.alloc_data(res))
            }
            Builtin::FfiAlloc => {
                let sz = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiAlloc: size out of i64 range".into())
                })?;
                Ok(self.alloc_bigint(BigInt::from(ffi::ffi_alloc(sz)?)))
            }
            Builtin::FfiFree => {
                let ptr = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiFree: ptr out of i64 range".into())
                })?;
                ffi::ffi_free(ptr)?;
                Ok(VAL_UNIT)
            }
            Builtin::FfiRead => {
                let ptr = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiRead: ptr out of i64 range".into())
                })?;
                let len = self.as_bigint(args[1])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiRead: len out of i64 range".into())
                })?;
                Ok(self.alloc_bytestring(ffi::ffi_read(ptr, len)?))
            }
            Builtin::FfiWrite => {
                let ptr = self.as_bigint(args[0])?.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffiWrite: ptr out of i64 range".into())
                })?;
                ffi::ffi_write(ptr, self.as_bytestring(args[1])?)?;
                Ok(VAL_UNIT)
            }
            Builtin::FfiLoad32 => {
                let ptr = self.as_i64_fast(args[0], "ffiLoad32")?;
                let idx = self.as_i64_fast(args[1], "ffiLoad32")?;
                Ok(encode_fixnum(ffi::ffi_load32(ptr, idx)? as i64))
            }
            Builtin::FfiStore32 => {
                let ptr = self.as_i64_fast(args[0], "ffiStore32")?;
                let idx = self.as_i64_fast(args[1], "ffiStore32")?;
                let val = self.as_i64_fast(args[2], "ffiStore32")?;
                ffi::ffi_store32(ptr, idx, val)?;
                Ok(VAL_UNIT)
            }
            Builtin::FfiLoadI8 => {
                let ptr = self.as_i64_fast(args[0], "ffiLoadI8")?;
                let idx = self.as_i64_fast(args[1], "ffiLoadI8")?;
                Ok(encode_fixnum(ffi::ffi_load_i8(ptr, idx)? as i64))
            }
            Builtin::FfiStore8 => {
                let ptr = self.as_i64_fast(args[0], "ffiStore8")?;
                let idx = self.as_i64_fast(args[1], "ffiStore8")?;
                let val = self.as_i64_fast(args[2], "ffiStore8")?;
                ffi::ffi_store8(ptr, idx, val)?;
                Ok(VAL_UNIT)
            }
            Builtin::FfiLoadU8 => {
                let ptr = self.as_i64_fast(args[0], "ffiLoadU8")?;
                let idx = self.as_i64_fast(args[1], "ffiLoadU8")?;
                Ok(encode_fixnum(ffi::ffi_load_u8(ptr, idx)? as i64))
            }
            Builtin::FfiLoad16 => {
                let ptr = self.as_i64_fast(args[0], "ffiLoad16")?;
                let idx = self.as_i64_fast(args[1], "ffiLoad16")?;
                Ok(encode_fixnum(ffi::ffi_load16(ptr, idx)? as i64))
            }
            Builtin::FfiStore16 => {
                let ptr = self.as_i64_fast(args[0], "ffiStore16")?;
                let idx = self.as_i64_fast(args[1], "ffiStore16")?;
                let val = self.as_i64_fast(args[2], "ffiStore16")?;
                ffi::ffi_store16(ptr, idx, val)?;
                Ok(VAL_UNIT)
            }
            Builtin::FfiLoad64 => {
                let ptr = self.as_i64_fast(args[0], "ffiLoad64")?;
                let idx = self.as_i64_fast(args[1], "ffiLoad64")?;
                Ok(self.alloc_bigint(BigInt::from(ffi::ffi_load64(ptr, idx)?)))
            }
            Builtin::FfiStore64 => {
                let ptr = self.as_i64_fast(args[0], "ffiStore64")?;
                let idx = self.as_i64_fast(args[1], "ffiStore64")?;
                let val = self.as_i64_fast(args[2], "ffiStore64")?;
                ffi::ffi_store64(ptr, idx, val)?;
                Ok(VAL_UNIT)
            }
            Builtin::F32Add | Builtin::F32Sub | Builtin::F32Mul | Builtin::F32Div | Builtin::F32Lt => {
                let name = b.name();
                let a = self.as_i64_fast(args[0], name)?;
                let c = self.as_i64_fast(args[1], name)?;
                let to_bits = |v: i64| -> Result<u32, EvalError> {
                    u32::try_from(v).map_err(|_| {
                        EvalError::BuiltinError(format!("{name}: f32 bits out of u32 range: {v}"))
                    })
                };
                let (a, c) = (to_bits(a)?, to_bits(c)?);
                Ok(match b {
                    Builtin::F32Add => encode_fixnum(builtins::f32_add(a, c) as i64),
                    Builtin::F32Sub => encode_fixnum(builtins::f32_sub(a, c) as i64),
                    Builtin::F32Mul => encode_fixnum(builtins::f32_mul(a, c) as i64),
                    Builtin::F32Div => encode_fixnum(builtins::f32_div(a, c) as i64),
                    Builtin::F32Lt => encode_bool(builtins::f32_lt(a, c)),
                    _ => unreachable!(),
                })
            }
            Builtin::F64Add | Builtin::F64Sub | Builtin::F64Mul | Builtin::F64Div | Builtin::F64Lt => {
                let name = b.name();
                let a = self.as_i64_fast(args[0], name)?;
                let c = self.as_i64_fast(args[1], name)?;
                Ok(match b {
                    Builtin::F64Add => self.alloc_bigint(BigInt::from(builtins::f64_add(a, c))),
                    Builtin::F64Sub => self.alloc_bigint(BigInt::from(builtins::f64_sub(a, c))),
                    Builtin::F64Mul => self.alloc_bigint(BigInt::from(builtins::f64_mul(a, c))),
                    Builtin::F64Div => self.alloc_bigint(BigInt::from(builtins::f64_div(a, c))),
                    Builtin::F64Lt => encode_bool(builtins::f64_lt(a, c)),
                    _ => unreachable!(),
                })
            }
            Builtin::MemLoadI8
            | Builtin::MemLoadU8
            | Builtin::MemLoadI16
            | Builtin::MemLoadU16
            | Builtin::MemLoadI32
            | Builtin::MemLoadU32
            | Builtin::MemLoadI64 => {
                let name = b.name();
                let addr = self.mem_addr(args[0], name)?;
                let width = match b {
                    Builtin::MemLoadI8 | Builtin::MemLoadU8 => 1,
                    Builtin::MemLoadI16 | Builtin::MemLoadU16 => 2,
                    Builtin::MemLoadI32 | Builtin::MemLoadU32 => 4,
                    _ => 8,
                };
                let range = self.mem_check_range(name, addr, width)?;
                if b == Builtin::MemLoadI64 {
                    let v = i64::from_le_bytes(self.linear_mem[range].try_into().unwrap());
                    return Ok(self.alloc_bigint(BigInt::from(v)));
                }
                let s = &self.linear_mem[range];
                Ok(match b {
                    Builtin::MemLoadI8 => encode_fixnum(i8::from_le_bytes(s.try_into().unwrap()) as i64),
                    Builtin::MemLoadU8 => encode_fixnum(s[0] as i64),
                    Builtin::MemLoadI16 => {
                        encode_fixnum(i16::from_le_bytes(s.try_into().unwrap()) as i64)
                    }
                    Builtin::MemLoadU16 => {
                        encode_fixnum(u16::from_le_bytes(s.try_into().unwrap()) as i64)
                    }
                    Builtin::MemLoadI32 => {
                        encode_fixnum(i32::from_le_bytes(s.try_into().unwrap()) as i64)
                    }
                    Builtin::MemLoadU32 => {
                        encode_fixnum(u32::from_le_bytes(s.try_into().unwrap()) as i64)
                    }
                    _ => unreachable!(),
                })
            }
            Builtin::MemStore8 | Builtin::MemStore16 | Builtin::MemStore32 | Builtin::MemStore64 => {
                let name = b.name();
                let addr = self.mem_addr(args[0], name)?;
                let val = self.as_i64_fast(args[1], name)?;
                let width = match b {
                    Builtin::MemStore8 => 1,
                    Builtin::MemStore16 => 2,
                    Builtin::MemStore32 => 4,
                    _ => 8,
                };
                let range = self.mem_check_range(name, addr, width)?;
                match width {
                    1 => self.linear_mem[range].copy_from_slice(&(val as u8).to_le_bytes()),
                    2 => self
                        .linear_mem[range]
                        .copy_from_slice(&(val as u16).to_le_bytes()),
                    4 => self
                        .linear_mem[range]
                        .copy_from_slice(&(val as u32).to_le_bytes()),
                    _ => self.linear_mem[range].copy_from_slice(&val.to_le_bytes()),
                }
                Ok(VAL_UNIT)
            }
            Builtin::MemCopy | Builtin::MemMove => {
                let name = b.name();
                let dst = self.mem_addr(args[0], name)?;
                let src = self.mem_addr(args[1], name)?;
                let len = self.mem_addr(args[2], name)?;
                self.mem_check_range(name, dst, len)?;
                self.mem_check_range(name, src, len)?;
                self.linear_mem.copy_within(src..src + len, dst);
                Ok(VAL_UNIT)
            }
            Builtin::MemSet => {
                let dst = self.mem_addr(args[0], "memSet")?;
                let byte = self.as_i64_fast(args[1], "memSet")? as u8;
                let len = self.mem_addr(args[2], "memSet")?;
                let range = self.mem_check_range("memSet", dst, len)?;
                self.linear_mem[range].fill(byte);
                Ok(VAL_UNIT)
            }
            Builtin::MemCmp => {
                let a = self.mem_addr(args[0], "memCmp")?;
                let baddr = self.mem_addr(args[1], "memCmp")?;
                let len = self.mem_addr(args[2], "memCmp")?;
                let ra = self.mem_check_range("memCmp", a, len)?;
                let rb = self.mem_check_range("memCmp", baddr, len)?;
                let ord = self.linear_mem[ra].cmp(&self.linear_mem[rb]);
                Ok(encode_fixnum(match ord {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                }))
            }
            Builtin::MemInit => {
                let dst = self.mem_addr(args[0], "memInit")?;
                let (src_ptr, src_len) = {
                    let bs = self.as_bytestring(args[1])?;
                    (bs.as_ptr(), bs.len())
                };
                let range = self.mem_check_range("memInit", dst, src_len)?;
                if src_len > 0 {
                    unsafe {
                        ptr::copy_nonoverlapping(
                            src_ptr,
                            self.linear_mem.as_mut_ptr().add(range.start),
                            src_len,
                        );
                    }
                }
                Ok(VAL_UNIT)
            }
            Builtin::I32Add
            | Builtin::I32Sub
            | Builtin::I32Mul
            | Builtin::I32DivS
            | Builtin::I32DivU
            | Builtin::I32RemS
            | Builtin::I32RemU
            | Builtin::I32And
            | Builtin::I32Or
            | Builtin::I32Xor
            | Builtin::I32Shl
            | Builtin::I32ShrU
            | Builtin::I32Sar
            | Builtin::FixedMul16
            | Builtin::FixedDiv16 => {
                let name = b.name();
                let a = self.as_i64_fast(args[0], name)?;
                let bb = self.as_i64_fast(args[1], name)?;
                let (x, y) = (a as i32, bb as i32);
                let div_zero = || EvalError::BuiltinError(format!("{name}: division by zero"));
                let r: Result<i64, EvalError> = match b {
                    Builtin::I32Add => Ok(x.wrapping_add(y) as i64),
                    Builtin::I32Sub => Ok(x.wrapping_sub(y) as i64),
                    Builtin::I32Mul => Ok(x.wrapping_mul(y) as i64),
                    Builtin::I32DivS => {
                        if y == 0 {
                            Err(div_zero())
                        } else if x == i32::MIN && y == -1 {
                            Err(EvalError::BuiltinError(format!(
                                "{name}: i32::MIN / -1 overflow"
                            )))
                        } else {
                            Ok((x / y) as i64)
                        }
                    }
                    Builtin::I32DivU => {
                        if y == 0 {
                            Err(div_zero())
                        } else {
                            Ok(((x as u32) / (y as u32)) as i32 as i64)
                        }
                    }
                    Builtin::I32RemS => {
                        if y == 0 {
                            Err(div_zero())
                        } else if x == i32::MIN && y == -1 {
                            Ok(0)
                        } else {
                            Ok((x % y) as i64)
                        }
                    }
                    Builtin::I32RemU => {
                        if y == 0 {
                            Err(div_zero())
                        } else {
                            Ok(((x as u32) % (y as u32)) as i32 as i64)
                        }
                    }
                    Builtin::I32And => Ok((x & y) as i64),
                    Builtin::I32Or => Ok((x | y) as i64),
                    Builtin::I32Xor => Ok((x ^ y) as i64),
                    Builtin::I32Shl => Ok(x.wrapping_shl((bb as u32) & 31) as i64),
                    Builtin::I32ShrU => Ok(((x as u32).wrapping_shr((bb as u32) & 31) as i32) as i64),
                    Builtin::I32Sar => Ok(x.wrapping_shr((bb as u32) & 31) as i64),
                    Builtin::FixedMul16 => {
                        Ok((((x as i64).wrapping_mul(y as i64)) >> 16) as i32 as i64)
                    }
                    Builtin::FixedDiv16 => {
                        if (x.unsigned_abs() >> 14) >= y.unsigned_abs() {
                            Ok(if (x ^ y) < 0 {
                                i32::MIN as i64
                            } else {
                                i32::MAX as i64
                            })
                        } else {
                            Ok((((x as i64) << 16) / (y as i64)) as i32 as i64)
                        }
                    }
                    _ => unreachable!(),
                };
                Ok(encode_fixnum(r?))
            }
        }
    }
}

// --- C-ABI runtime helpers invoked by JIT-compiled code ---

pub unsafe extern "C" fn rt_alloc_slow(ctx: *mut RuntimeCtx, bytes: u64) -> *mut u8 {
    let ctx = unsafe { &mut *ctx };
    ctx.arena_alloc(bytes as usize)
}

pub unsafe extern "C" fn rt_const(ctx: *mut RuntimeCtx, idx: u64) -> Val {
    let ctx = unsafe { &*ctx };
    ctx.const_table[idx as usize]
}

pub unsafe extern "C" fn rt_make_builtin(ctx: *mut RuntimeCtx, builtin_id: u64) -> Val {
    let ctx = unsafe { &mut *ctx };
    let b = Builtin::from_builtin_id(builtin_id as u32).expect("valid builtin id");
    ctx.alloc_partial_builtin(PartialBuiltin {
        builtin: b,
        forces_remaining: b.force_count(),
        args: Vec::new(),
    })
}

pub unsafe extern "C" fn rt_apply_slow(ctx: *mut RuntimeCtx, f: Val, arg: Val) -> Val {
    let ctx = unsafe { &mut *ctx };
    if (f & TAG_MASK) == TAG_HEAP {
        let ptr = (f - TAG_HEAP) as *const u64;
        if unsafe { *ptr } == HEAP_PARTIAL_BUILTIN {
            let obj = unsafe { &*(ptr as *const PoolRefObj) };
            let mut pb = ctx.partial_builtins[obj.pool_idx as usize].clone();
            if pb.forces_remaining > 0 {
                return ctx.set_error(EvalError::TypeError(format!(
                    "builtin {} applied before being forced",
                    pb.builtin
                )));
            }
            pb.args.push(arg);
            if pb.args.len() == pb.builtin.arity() as usize {
                let (cpu, mem) = cost::builtin_cost(pb.builtin);
                if ctx.track_budget {
                    ctx.cpu_budget -= cpu;
                    ctx.mem_budget -= mem;
                    if ctx.cpu_budget < 0 || ctx.mem_budget < 0 {
                        return ctx.set_error(EvalError::OutOfBudget);
                    }
                }
                return ctx.eval_builtin_slice(pb.builtin, &pb.args);
            } else {
                return ctx.alloc_partial_builtin(pb);
            }
        }
    }
    ctx.set_error(EvalError::TypeError("cannot apply non-function value".into()))
}

pub unsafe extern "C" fn rt_force_slow(ctx: *mut RuntimeCtx, d: Val) -> Val {
    let ctx = unsafe { &mut *ctx };
    if (d & TAG_MASK) == TAG_HEAP {
        let ptr = (d - TAG_HEAP) as *const u64;
        if unsafe { *ptr } == HEAP_PARTIAL_BUILTIN {
            let obj = unsafe { &*(ptr as *const PoolRefObj) };
            let mut pb = ctx.partial_builtins[obj.pool_idx as usize].clone();
            if pb.forces_remaining == 0 {
                return ctx.set_error(EvalError::TypeError(format!(
                    "builtin {} forced too many times",
                    pb.builtin
                )));
            }
            pb.forces_remaining -= 1;
            return ctx.alloc_partial_builtin(pb);
        }
    }
    ctx.set_error(EvalError::TypeError("cannot force non-delayed value".into()))
}

pub unsafe extern "C" fn rt_builtin_1(ctx: *mut RuntimeCtx, id: u64, a: Val) -> Val {
    let ctx = unsafe { &mut *ctx };
    let b = Builtin::from_builtin_id(id as u32).expect("valid builtin id");
    ctx.eval_builtin_slice(b, &[a])
}

pub unsafe extern "C" fn rt_builtin_2(ctx: *mut RuntimeCtx, id: u64, a: Val, b: Val) -> Val {
    let ctx = unsafe { &mut *ctx };
    let bi = Builtin::from_builtin_id(id as u32).expect("valid builtin id");
    ctx.eval_builtin_slice(bi, &[a, b])
}

pub unsafe extern "C" fn rt_builtin_3(
    ctx: *mut RuntimeCtx,
    id: u64,
    a: Val,
    b: Val,
    c: Val,
) -> Val {
    let ctx = unsafe { &mut *ctx };
    let bi = Builtin::from_builtin_id(id as u32).expect("valid builtin id");
    ctx.eval_builtin_slice(bi, &[a, b, c])
}

pub unsafe extern "C" fn rt_builtin_4(
    ctx: *mut RuntimeCtx,
    id: u64,
    a: Val,
    b: Val,
    c: Val,
    d: Val,
) -> Val {
    let ctx = unsafe { &mut *ctx };
    let bi = Builtin::from_builtin_id(id as u32).expect("valid builtin id");
    ctx.eval_builtin_slice(bi, &[a, b, c, d])
}

pub unsafe extern "C" fn rt_builtin_6(
    ctx: *mut RuntimeCtx,
    id: u64,
    a: Val,
    b: Val,
    c: Val,
    d: Val,
    e: Val,
    f: Val,
) -> Val {
    let ctx = unsafe { &mut *ctx };
    let bi = Builtin::from_builtin_id(id as u32).expect("valid builtin id");
    ctx.eval_builtin_slice(bi, &[a, b, c, d, e, f])
}

pub unsafe extern "C" fn rt_error(ctx: *mut RuntimeCtx) -> Val {
    let ctx = unsafe { &mut *ctx };
    ctx.set_error(EvalError::ExplicitError)
}

pub unsafe extern "C" fn rt_type_error(ctx: *mut RuntimeCtx, code: u64) -> Val {
    let ctx = unsafe { &mut *ctx };
    let msg = match code {
        1 => "expected bool in ifThenElse",
        2 => "expected list in chooseList",
        3 => "case scrutinee did not evaluate to Constr",
        4 => "case branch index out of bounds",
        5 => "cannot apply non-function value",
        6 => "cannot force non-delayed value",
        7 => return ctx.set_error(EvalError::UnboundVariable("unbound".into())),
        _ => "runtime type error",
    };
    ctx.set_error(EvalError::TypeError(msg.into()))
}

pub unsafe extern "C" fn rt_out_of_budget(ctx: *mut RuntimeCtx) -> Val {
    let ctx = unsafe { &mut *ctx };
    ctx.set_error(EvalError::OutOfBudget)
}

pub unsafe extern "C" fn rt_case_coerce(
    ctx: *mut RuntimeCtx,
    scrutinee: Val,
    n_branches: u64,
) -> Val {
    let ctx = unsafe { &mut *ctx };
    ctx.case_coerce(scrutinee, n_branches)
}

impl RuntimeCtx {
    pub fn case_coerce(&mut self, scrutinee: Val, n_branches: u64) -> Val {
        if (scrutinee & 1) == 0 {
            let n = decode_fixnum_unchecked(scrutinee);
            if n < 0 {
                return self.set_error(EvalError::TypeError(
                    "case on integer requires non-negative u64".into(),
                ));
            }
            return alloc_coerced_constr(self, n as u64, &[]);
        }
        match scrutinee {
            VAL_FALSE => {
                if n_branches > 2 {
                    return self.set_error(EvalError::TypeError(
                        "case on bool expects at most 2 branches".into(),
                    ));
                }
                return alloc_coerced_constr(self, 0, &[]);
            }
            VAL_TRUE => {
                if n_branches > 2 {
                    return self.set_error(EvalError::TypeError(
                        "case on bool expects at most 2 branches".into(),
                    ));
                }
                return alloc_coerced_constr(self, 1, &[]);
            }
            VAL_UNIT => {
                if n_branches > 1 {
                    return self.set_error(EvalError::TypeError(
                        "case on unit expects at most 1 branch".into(),
                    ));
                }
                return alloc_coerced_constr(self, 0, &[]);
            }
            _ => {}
        }
        if (scrutinee & TAG_MASK) == TAG_HEAP {
            let ptr = (scrutinee - TAG_HEAP) as *const u64;
            let hdr = unsafe { *ptr };
            match hdr {
                HEAP_CONSTR => return scrutinee,
                HEAP_BIGINT => {
                    let obj = unsafe { &*(ptr as *const PoolRefObj) };
                    let tag: Result<u64, _> = (&self.bigints[obj.pool_idx as usize]).try_into();
                    match tag {
                        Ok(t) => return alloc_coerced_constr(self, t, &[]),
                        Err(_) => {
                            return self.set_error(EvalError::TypeError(
                                "case on integer requires non-negative u64".into(),
                            ));
                        }
                    }
                }
                HEAP_PAIR => {
                    if n_branches > 1 {
                        return self.set_error(EvalError::TypeError(
                            "case on pair expects at most 1 branch".into(),
                        ));
                    }
                    let p = unsafe { &*(ptr as *const PairObj) };
                    return alloc_coerced_constr(self, 0, &[p.fst, p.snd]);
                }
                HEAP_LIST => {
                    if n_branches > 2 {
                        return self.set_error(EvalError::TypeError(
                            "case on list expects at most 2 branches".into(),
                        ));
                    }
                    let l = unsafe { &*(ptr as *const ListObj) };
                    if l.head.is_null() {
                        return alloc_coerced_constr(self, 1, &[]);
                    } else {
                        let node = unsafe { &*l.head };
                        let tail = self.alloc_list_raw(l.elem_ty_id, node.next);
                        return alloc_coerced_constr(self, 0, &[node.head, tail]);
                    }
                }
                _ => {}
            }
        }
        self.set_error(EvalError::TypeError(
            "case scrutinee cannot be cased".into(),
        ))
    }
}

fn alloc_coerced_constr(ctx: &mut RuntimeCtx, ctor_tag: u64, fields: &[Val]) -> Val {
    let bytes = CONSTR_HEADER_SIZE + fields.len() * 8;
    let ptr = ctx.arena_alloc(bytes) as *mut ConstrObj;
    unsafe {
        ptr.write(ConstrObj {
            header: HEAP_CONSTR,
            ctor_tag,
            fields_len: fields.len() as u64,
        });
        if !fields.is_empty() {
            let fields_ptr = (ptr as *mut u8).add(CONSTR_HEADER_SIZE) as *mut Val;
            ptr::copy_nonoverlapping(fields.as_ptr(), fields_ptr, fields.len());
        }
    }
    (ptr as u64) | TAG_HEAP
}
