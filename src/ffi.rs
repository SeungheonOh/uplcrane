//! Native libffi bridge (feature `cranelift` only; stubbed otherwise so
//! `uplcrane` compiles on `wasm32-unknown-unknown` with no C deps).

#[cfg(feature = "cranelift")]
pub use imp::*;

#[cfg(not(feature = "cranelift"))]
mod stub {
    use crate::ast::{EvalError, PlutusData};
    fn unavailable<T>() -> Result<T, EvalError> {
        Err(EvalError::BuiltinError(
            "ffi builtins unavailable without the `cranelift` feature".into(),
        ))
    }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_open(_name: &str) -> Result<i64, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_sym(_handle: i64, _sym: &str) -> Result<i64, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_alloc(_size: i64) -> Result<i64, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_free(_ptr: i64) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_read(_ptr: i64, _len: i64) -> Result<Vec<u8>, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_write(_ptr: i64, _bytes: &[u8]) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_load32(_ptr: i64, _idx: i64) -> Result<i32, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_store32(_ptr: i64, _idx: i64, _val: i64) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_load_i8(_ptr: i64, _idx: i64) -> Result<i8, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_store8(_ptr: i64, _idx: i64, _val: i64) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_load_u8(_ptr: i64, _idx: i64) -> Result<u8, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_load16(_ptr: i64, _idx: i64) -> Result<i16, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_store16(_ptr: i64, _idx: i64, _val: i64) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_load64(_ptr: i64, _idx: i64) -> Result<i64, EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_store64(_ptr: i64, _idx: i64, _val: i64) -> Result<(), EvalError> { unavailable() }
    #[cfg(not(feature = "cranelift"))]
    pub fn ffi_call(_fn_ptr: i64, _sig: &str, _args: &[PlutusData]) -> Result<PlutusData, EvalError> { unavailable() }
}

#[cfg(not(feature = "cranelift"))]
pub use stub::*;

#[cfg(feature = "cranelift")]
mod imp {
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::sync::{Arc, Mutex, OnceLock};

use num_bigint::BigInt;
use num_traits::ToPrimitive;

use crate::ast::{EvalError, PlutusData};

#[cfg(target_arch = "aarch64")]
const FFI_DEFAULT_ABI: c_int = 1; // FFI_SYSV
#[cfg(target_arch = "x86_64")]
const FFI_DEFAULT_ABI: c_int = 2; // FFI_UNIX64

const FFI_OK: c_int = 0;
const FFI_TYPE_STRUCT: u16 = 13;

#[repr(C)]
struct FfiType {
    size: usize,
    alignment: u16,
    type_: u16,
    elements: *mut *mut FfiType,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct FfiCif {
    _opaque: [u8; 64],
}

type FnPrepCif = unsafe extern "C" fn(
    cif: *mut FfiCif,
    abi: c_int,
    nargs: c_uint,
    rtype: *mut FfiType,
    atypes: *mut *mut FfiType,
) -> c_int;

type FnPrepCifVar = unsafe extern "C" fn(
    cif: *mut FfiCif,
    abi: c_int,
    nfixedargs: c_uint,
    ntotalargs: c_uint,
    rtype: *mut FfiType,
    atypes: *mut *mut FfiType,
) -> c_int;

type FnFfiCall = unsafe extern "C" fn(
    cif: *mut FfiCif,
    fn_ptr: *const c_void,
    rvalue: *mut c_void,
    avalue: *mut *mut c_void,
);

struct LibFfi {
    _handle: *mut c_void,
    prep_cif: FnPrepCif,
    prep_cif_var: Option<FnPrepCifVar>,
    call: FnFfiCall,
    t_void: *mut FfiType,
    t_uint8: *mut FfiType,
    t_sint8: *mut FfiType,
    t_sint16: *mut FfiType,
    t_uint16: *mut FfiType,
    t_sint32: *mut FfiType,
    t_uint32: *mut FfiType,
    t_sint64: *mut FfiType,
    t_uint64: *mut FfiType,
    t_float: *mut FfiType,
    t_double: *mut FfiType,
    t_pointer: *mut FfiType,
}

unsafe impl Send for LibFfi {}
unsafe impl Sync for LibFfi {}

static LIBFFI: OnceLock<Result<LibFfi, String>> = OnceLock::new();
static SIG_CACHE: OnceLock<Mutex<HashMap<String, Arc<PreparedSig>>>> = OnceLock::new();

unsafe fn load_dl_sym<T: Copy>(handle: *mut c_void, name: &str) -> Result<T, String> {
    let c = CString::new(name).map_err(|e| e.to_string())?;
    let sym = unsafe { libc::dlsym(handle, c.as_ptr()) };
    if sym.is_null() {
        return Err(format!("missing symbol '{name}' in libffi"));
    }
    Ok(unsafe { std::mem::transmute_copy(&sym) })
}

fn libffi() -> Result<&'static LibFfi, EvalError> {
    let res = LIBFFI.get_or_init(|| {
        const CANDIDATES: &[&str] = &[
            "/usr/lib/libffi.dylib",
            "libffi.dylib",
            "/opt/homebrew/opt/libffi/lib/libffi.dylib",
            "/usr/local/opt/libffi/lib/libffi.dylib",
            "libffi.so.8",
            "libffi.so.7",
            "libffi.so",
        ];
        let mut handle = std::ptr::null_mut();
        for &cand in CANDIDATES {
            if let Ok(c) = CString::new(cand) {
                let h = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
                if !h.is_null() {
                    handle = h;
                    break;
                }
            }
        }
        if handle.is_null() {
            return Err("could not load system libffi via dlopen".into());
        }
        unsafe {
            Ok(LibFfi {
                _handle: handle,
                prep_cif: load_dl_sym(handle, "ffi_prep_cif")?,
                prep_cif_var: load_dl_sym(handle, "ffi_prep_cif_var").ok(),
                call: load_dl_sym(handle, "ffi_call")?,
                t_void: load_dl_sym(handle, "ffi_type_void")?,
                t_uint8: load_dl_sym(handle, "ffi_type_uint8")?,
                t_sint8: load_dl_sym(handle, "ffi_type_sint8")?,
                t_sint16: load_dl_sym(handle, "ffi_type_sint16")?,
                t_uint16: load_dl_sym(handle, "ffi_type_uint16")?,
                t_sint32: load_dl_sym(handle, "ffi_type_sint32")?,
                t_uint32: load_dl_sym(handle, "ffi_type_uint32")?,
                t_sint64: load_dl_sym(handle, "ffi_type_sint64")?,
                t_uint64: load_dl_sym(handle, "ffi_type_uint64")?,
                t_float: load_dl_sym(handle, "ffi_type_float")?,
                t_double: load_dl_sym(handle, "ffi_type_double")?,
                t_pointer: load_dl_sym(handle, "ffi_type_pointer")?,
            })
        }
    });
    res.as_ref().map_err(|e| EvalError::BuiltinError(e.clone()))
}

#[derive(Clone)]
enum ValType {
    Void,
    U8,
    I8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    Usize,
    Ptr,
    CStr,
    NullableCStr,
    F32Int,
    F32Bits,
    F64Int,
    F64Bits,
    Struct {
        size: usize,
        align: usize,
        fields: Vec<(usize, ValType)>,
    },
}

#[inline]
fn align_up(v: usize, align: usize) -> usize {
    (v + align - 1) & !(align - 1)
}

impl ValType {
    fn size_align(&self) -> (usize, usize) {
        match self {
            ValType::Void => (0, 1),
            ValType::U8 | ValType::I8 => (1, 1),
            ValType::I16 | ValType::U16 => (2, 2),
            ValType::I32 | ValType::U32 | ValType::F32Int | ValType::F32Bits => (4, 4),
            ValType::I64
            | ValType::U64
            | ValType::Usize
            | ValType::Ptr
            | ValType::CStr
            | ValType::NullableCStr
            | ValType::F64Int
            | ValType::F64Bits => (8, 8),
            ValType::Struct { size, align, .. } => (*size, *align),
        }
    }
}

fn parse_type_list(bytes: &[u8], pos: &mut usize, stop_at_brace: bool) -> Result<Vec<ValType>, EvalError> {
    let mut out = Vec::new();
    while *pos < bytes.len() {
        let ch = bytes[*pos];
        if ch == b' ' || ch == b'\t' || ch == b',' {
            *pos += 1;
            continue;
        }
        if stop_at_brace && ch == b'}' {
            *pos += 1;
            return Ok(out);
        }
        out.push(parse_one_type(bytes, pos)?);
    }
    if stop_at_brace {
        return Err(EvalError::BuiltinError("FFI signature missing '}'".into()));
    }
    Ok(out)
}

fn parse_one_type(bytes: &[u8], pos: &mut usize) -> Result<ValType, EvalError> {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t' | b',') {
        *pos += 1;
    }
    if *pos >= bytes.len() {
        return Err(EvalError::BuiltinError("unexpected end of FFI type".into()));
    }
    let ch = bytes[*pos];
    *pos += 1;
    match ch {
        b'v' => Ok(ValType::Void),
        b'b' => Ok(ValType::U8),
        b'c' => Ok(ValType::I8),
        b'h' => Ok(ValType::I16),
        b'H' => Ok(ValType::U16),
        b'i' => Ok(ValType::I32),
        b'u' => Ok(ValType::U32),
        b'l' => Ok(ValType::I64),
        b'L' => Ok(ValType::U64),
        b'z' => Ok(ValType::Usize),
        b'p' => Ok(ValType::Ptr),
        b's' => Ok(ValType::CStr),
        b'S' => Ok(ValType::NullableCStr),
        b'f' => Ok(ValType::F32Int),
        b'F' => Ok(ValType::F32Bits),
        b'd' => Ok(ValType::F64Int),
        b'D' => Ok(ValType::F64Bits),
        b'{' => {
            let children = parse_type_list(bytes, pos, true)?;
            if children.is_empty() {
                return Err(EvalError::BuiltinError("empty FFI struct '{}' not supported".into()));
            }
            let mut offset = 0usize;
            let mut max_align = 1usize;
            let mut fields = Vec::with_capacity(children.len());
            for child in children {
                if matches!(child, ValType::Void) {
                    return Err(EvalError::BuiltinError("void field inside FFI struct".into()));
                }
                let (sz, al) = child.size_align();
                offset = align_up(offset, al);
                fields.push((offset, child));
                offset += sz;
                max_align = max_align.max(al);
            }
            Ok(ValType::Struct {
                size: align_up(offset, max_align),
                align: max_align,
                fields,
            })
        }
        other => Err(EvalError::BuiltinError(format!(
            "unknown FFI type tag '{}'",
            other as char
        ))),
    }
}

struct PreparedSig {
    cif: FfiCif,
    arg_specs: Vec<ValType>,
    ret_spec: ValType,
    _owned_types: Vec<Box<FfiType>>,
    _owned_elems: Vec<Box<[*mut FfiType]>>,
    _arg_types_ptr: Box<[*mut FfiType]>,
}

unsafe impl Send for PreparedSig {}
unsafe impl Sync for PreparedSig {}

fn build_ffi_type(
    ffi: &LibFfi,
    spec: &ValType,
    owned_types: &mut Vec<Box<FfiType>>,
    owned_elems: &mut Vec<Box<[*mut FfiType]>>,
) -> *mut FfiType {
    match spec {
        ValType::Void => ffi.t_void,
        ValType::U8 => ffi.t_uint8,
        ValType::I8 => ffi.t_sint8,
        ValType::I16 => ffi.t_sint16,
        ValType::U16 => ffi.t_uint16,
        ValType::I32 => ffi.t_sint32,
        ValType::U32 => ffi.t_uint32,
        ValType::I64 => ffi.t_sint64,
        ValType::U64 | ValType::Usize => ffi.t_uint64,
        ValType::Ptr | ValType::CStr | ValType::NullableCStr => ffi.t_pointer,
        ValType::F32Int | ValType::F32Bits => ffi.t_float,
        ValType::F64Int | ValType::F64Bits => ffi.t_double,
        ValType::Struct { fields, .. } => {
            let mut elems = Vec::with_capacity(fields.len() + 1);
            for (_, fspec) in fields {
                elems.push(build_ffi_type(ffi, fspec, owned_types, owned_elems));
            }
            elems.push(std::ptr::null_mut());
            let mut elems_box = elems.into_boxed_slice();
            let elems_ptr = elems_box.as_mut_ptr();
            owned_elems.push(elems_box);

            let mut ft = Box::new(FfiType {
                size: 0,
                alignment: 0,
                type_: FFI_TYPE_STRUCT,
                elements: elems_ptr,
            });
            let ft_ptr: *mut FfiType = &mut *ft;
            owned_types.push(ft);
            ft_ptr
        }
    }
}

fn prepare_sig(sig: &str) -> Result<Arc<PreparedSig>, EvalError> {
    let cache = SIG_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().unwrap().get(sig).cloned() {
        return Ok(found);
    }

    let (args_part, ret_part) = sig.split_once("->").ok_or_else(|| {
        EvalError::BuiltinError(format!("invalid FFI signature '{sig}' (expected '<args>-><ret>')"))
    })?;

    // Variadic boundary: `fixed|variadic` (e.g. "pzs|is->i" for snprintf).
    let (fixed_part, variadic_part) = match args_part.split_once('|') {
        Some((fixed, variadic)) => {
            if variadic.contains('|') {
                return Err(EvalError::BuiltinError(format!(
                    "invalid FFI signature '{sig}' (multiple '|' variadic boundaries)"
                )));
            }
            (fixed, Some(variadic))
        }
        None => (args_part, None),
    };
    let mut pos = 0usize;
    let mut arg_specs = parse_type_list(fixed_part.trim().as_bytes(), &mut pos, false)?;
    let nfixedargs = if let Some(variadic) = variadic_part {
        if arg_specs.is_empty() {
            return Err(EvalError::BuiltinError(format!(
                "invalid FFI signature '{sig}' (variadic requires at least one fixed argument)"
            )));
        }
        let nfixed = arg_specs.len();
        let mut vpos = 0usize;
        arg_specs.extend(parse_type_list(variadic.trim().as_bytes(), &mut vpos, false)?);
        Some(nfixed)
    } else {
        None
    };
    for a in &arg_specs {
        if matches!(a, ValType::Void) {
            return Err(EvalError::BuiltinError(format!(
                "void cannot be an FFI argument type in '{sig}'"
            )));
        }
    }
    let mut rpos = 0usize;
    let r_list = parse_type_list(ret_part.trim().as_bytes(), &mut rpos, false)?;
    if r_list.len() != 1 {
        return Err(EvalError::BuiltinError(format!(
            "FFI signature '{sig}' must have exactly one return type"
        )));
    }
    let ret_spec = r_list.into_iter().next().unwrap();

    let ffi = libffi()?;
    let mut owned_types = Vec::new();
    let mut owned_elems = Vec::new();
    let mut arg_ptrs = Vec::with_capacity(arg_specs.len());
    for a in &arg_specs {
        arg_ptrs.push(build_ffi_type(ffi, a, &mut owned_types, &mut owned_elems));
    }
    let ret_ptr = build_ffi_type(ffi, &ret_spec, &mut owned_types, &mut owned_elems);
    let mut arg_types_ptr = arg_ptrs.into_boxed_slice();
    let mut cif = FfiCif { _opaque: [0u8; 64] };
    let status = unsafe {
        match nfixedargs {
            Some(nfixed) => {
                let prep_cif_var = ffi.prep_cif_var.ok_or_else(|| {
                    EvalError::BuiltinError(
                        "libffi missing ffi_prep_cif_var (needed for variadic signature)"
                            .into(),
                    )
                })?;
                (prep_cif_var)(
                    &mut cif,
                    FFI_DEFAULT_ABI,
                    nfixed as c_uint,
                    arg_specs.len() as c_uint,
                    ret_ptr,
                    if arg_specs.is_empty() {
                        std::ptr::null_mut()
                    } else {
                        arg_types_ptr.as_mut_ptr()
                    },
                )
            }
            None => {
                (ffi.prep_cif)(
                    &mut cif,
                    FFI_DEFAULT_ABI,
                    arg_specs.len() as c_uint,
                    ret_ptr,
                    if arg_specs.is_empty() {
                        std::ptr::null_mut()
                    } else {
                        arg_types_ptr.as_mut_ptr()
                    },
                )
            }
        }
    };
    if status != FFI_OK {
        return Err(EvalError::BuiltinError(format!(
            "ffi_prep_cif failed for '{sig}' with status {status}"
        )));
    }

    let prepared = Arc::new(PreparedSig {
        cif,
        arg_specs,
        ret_spec,
        _owned_types: owned_types,
        _owned_elems: owned_elems,
        _arg_types_ptr: arg_types_ptr,
    });
    cache
        .lock()
        .unwrap()
        .insert(sig.to_string(), Arc::clone(&prepared));
    Ok(prepared)
}

fn data_as_i64(d: &PlutusData, ctx: &str) -> Result<i64, EvalError> {
    match d {
        PlutusData::Integer(n) => n
            .to_i64()
            .ok_or_else(|| EvalError::BuiltinError(format!("{ctx}: integer out of i64 range"))),
        other => Err(EvalError::TypeError(format!("{ctx}: expected I Data, got {other}"))),
    }
}

fn data_as_u64(d: &PlutusData, ctx: &str) -> Result<u64, EvalError> {
    match d {
        PlutusData::Integer(n) => n
            .to_u64()
            .or_else(|| n.to_i64().map(|v| v as u64))
            .ok_or_else(|| EvalError::BuiltinError(format!("{ctx}: integer out of u64 range"))),
        other => Err(EvalError::TypeError(format!("{ctx}: expected I Data, got {other}"))),
    }
}

fn data_as_u32(d: &PlutusData, ctx: &str) -> Result<u32, EvalError> {
    match d {
        PlutusData::Integer(n) => n
            .to_u32()
            .or_else(|| n.to_i64().map(|v| v as u32))
            .ok_or_else(|| EvalError::BuiltinError(format!("{ctx}: integer out of u32 range"))),
        other => Err(EvalError::TypeError(format!("{ctx}: expected I Data, got {other}"))),
    }
}

fn encode_value_into(
    spec: &ValType,
    data: &PlutusData,
    dst: &mut [u8],
    pinned_cstrs: &mut Vec<CString>,
    pinned_bufs: &mut Vec<Vec<u8>>,
) -> Result<(), EvalError> {
    match spec {
        ValType::Void => Ok(()),
        ValType::U8 => {
            dst[0] = data_as_i64(data, "ffi(u8)")? as u8;
            Ok(())
        }
        ValType::I8 => {
            dst[0] = data_as_i64(data, "ffi(i8)")? as i8 as u8;
            Ok(())
        }
        ValType::I16 => {
            dst[..2].copy_from_slice(&(data_as_i64(data, "ffi(i16)")? as i16).to_ne_bytes());
            Ok(())
        }
        ValType::U16 => {
            dst[..2].copy_from_slice(&(data_as_u64(data, "ffi(u16)")? as u16).to_ne_bytes());
            Ok(())
        }
        ValType::U64 => {
            dst[..8].copy_from_slice(&data_as_u64(data, "ffi(u64)")?.to_ne_bytes());
            Ok(())
        }
        ValType::Usize => {
            dst[..8].copy_from_slice(&data_as_u64(data, "ffi(size_t)")?.to_ne_bytes());
            Ok(())
        }
        ValType::NullableCStr => {
            let p: usize = match data {
                PlutusData::Constr(0, fields) if fields.is_empty() => 0,
                PlutusData::Constr(1, fields) if fields.len() == 1 => {
                    match &fields[0] {
                        PlutusData::Bytes(bs) => {
                            let cs = CString::new(bs.as_slice()).map_err(|_| {
                                EvalError::BuiltinError("ffi(nullable cstr): interior NUL byte".into())
                            })?;
                            let ptr = cs.as_ptr() as usize;
                            pinned_cstrs.push(cs);
                            ptr
                        }
                        PlutusData::Integer(n) => data_as_u64(
                            &PlutusData::Integer(n.clone()),
                            "ffi(nullable cstr)",
                        )? as usize,
                        other => {
                            return Err(EvalError::TypeError(format!(
                                "ffi(nullable cstr): expected B Data inside Constr(1), got {other}"
                            )));
                        }
                    }
                }
                PlutusData::Bytes(bs) => {
                    let cs = CString::new(bs.as_slice()).map_err(|_| {
                        EvalError::BuiltinError("ffi(nullable cstr): interior NUL byte".into())
                    })?;
                    let ptr = cs.as_ptr() as usize;
                    pinned_cstrs.push(cs);
                    ptr
                }
                PlutusData::Integer(n) => {
                    data_as_u64(&PlutusData::Integer(n.clone()), "ffi(nullable cstr)")? as usize
                }
                other => {
                    return Err(EvalError::TypeError(format!(
                        "ffi(nullable cstr): expected Constr(0,[])/Constr(1,[B])/B/I Data, got {other}"
                    )));
                }
            };
            dst[..8].copy_from_slice(&p.to_ne_bytes());
            Ok(())
        }
        ValType::I32 => {
            dst[..4].copy_from_slice(&(data_as_i64(data, "ffi(i32)")? as i32).to_ne_bytes());
            Ok(())
        }
        ValType::U32 => {
            dst[..4].copy_from_slice(&data_as_u32(data, "ffi(u32)")?.to_ne_bytes());
            Ok(())
        }
        ValType::I64 => {
            dst[..8].copy_from_slice(&data_as_i64(data, "ffi(i64)")?.to_ne_bytes());
            Ok(())
        }
        ValType::Ptr => {
            let p: usize = match data {
                PlutusData::Integer(n) => n.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffi(ptr): address out of range".into())
                })? as usize,
                PlutusData::Bytes(bs) => {
                    let mut owned = bs.clone();
                    let ptr = owned.as_mut_ptr() as usize;
                    pinned_bufs.push(owned);
                    ptr
                }
                other => {
                    return Err(EvalError::TypeError(format!(
                        "ffi(ptr): expected I or B Data, got {other}"
                    )));
                }
            };
            dst[..8].copy_from_slice(&p.to_ne_bytes());
            Ok(())
        }
        ValType::CStr => {
            let p: usize = match data {
                PlutusData::Bytes(bs) => {
                    let cs = CString::new(bs.as_slice()).map_err(|_| {
                        EvalError::BuiltinError("ffi(cstr): interior NUL byte".into())
                    })?;
                    let ptr = cs.as_ptr() as usize;
                    pinned_cstrs.push(cs);
                    ptr
                }
                PlutusData::Integer(n) => n.to_i64().ok_or_else(|| {
                    EvalError::BuiltinError("ffi(cstr): pointer out of range".into())
                })? as usize,
                other => {
                    return Err(EvalError::TypeError(format!(
                        "ffi(cstr): expected B or I Data, got {other}"
                    )));
                }
            };
            dst[..8].copy_from_slice(&p.to_ne_bytes());
            Ok(())
        }
        ValType::F32Int => {
            let v = data_as_i64(data, "ffi(f32)")? as f32;
            dst[..4].copy_from_slice(&v.to_ne_bytes());
            Ok(())
        }
        ValType::F32Bits => {
            let v = f32::from_bits(data_as_u32(data, "ffi(f32_bits)")?);
            dst[..4].copy_from_slice(&v.to_ne_bytes());
            Ok(())
        }
        ValType::F64Int => {
            let v = data_as_i64(data, "ffi(f64)")? as f64;
            dst[..8].copy_from_slice(&v.to_ne_bytes());
            Ok(())
        }
        ValType::F64Bits => {
            let bits = data_as_i64(data, "ffi(f64_bits)")? as u64;
            let v = f64::from_bits(bits);
            dst[..8].copy_from_slice(&v.to_ne_bytes());
            Ok(())
        }
        ValType::Struct { size, fields, .. } => match data {
            PlutusData::Bytes(bs) => {
                if bs.len() != *size {
                    return Err(EvalError::BuiltinError(format!(
                        "ffi(struct): expected {size} bytes, got {}",
                        bs.len()
                    )));
                }
                dst[..*size].copy_from_slice(bs);
                Ok(())
            }
            PlutusData::List(items) => {
                if items.len() != fields.len() {
                    return Err(EvalError::BuiltinError(format!(
                        "ffi(struct): expected {} fields, got {}",
                        fields.len(),
                        items.len()
                    )));
                }
                dst[..*size].fill(0);
                for ((off, fspec), item) in fields.iter().zip(items.iter()) {
                    let (fsz, _) = fspec.size_align();
                    encode_value_into(
                        fspec,
                        item,
                        &mut dst[*off..*off + fsz],
                        pinned_cstrs,
                        pinned_bufs,
                    )?;
                }
                Ok(())
            }
            other => Err(EvalError::TypeError(format!(
                "ffi(struct): expected List or B Data, got {other}"
            ))),
        },
    }
}

pub fn ffi_open(name: &str) -> Result<i64, EvalError> {
    if name.is_empty() {
        return Ok(0);
    }
    let mut candidates = vec![name.to_string()];
    if !name.contains('/') && !name.contains('.') {
        candidates.push(format!("lib{name}.dylib"));
        candidates.push(format!("/opt/homebrew/lib/lib{name}.dylib"));
        candidates.push(format!("/usr/local/lib/lib{name}.dylib"));
        candidates.push(format!("lib{name}.so"));
    } else if !name.starts_with('/') {
        candidates.push(format!("/opt/homebrew/lib/{name}"));
        candidates.push(format!("/usr/local/lib/{name}"));
    }
    for cand in &candidates {
        if let Ok(c) = CString::new(cand.as_str()) {
            let h = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
            if !h.is_null() {
                return Ok((h as usize) as i64);
            }
        }
    }
    let err = unsafe {
        let p = libc::dlerror();
        if p.is_null() {
            "unknown dlopen error".to_string()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    };
    Err(EvalError::BuiltinError(format!(
        "ffiOpen('{name}') failed: {err}"
    )))
}

pub fn ffi_sym(handle: i64, sym: &str) -> Result<i64, EvalError> {
    let c = CString::new(sym).map_err(|_| EvalError::BuiltinError("ffiSym: NUL in symbol".into()))?;
    let h = if handle == 0 {
        libc::RTLD_DEFAULT
    } else {
        (handle as usize) as *mut c_void
    };
    let ptr = unsafe { libc::dlsym(h, c.as_ptr()) };
    if ptr.is_null() {
        return Err(EvalError::BuiltinError(format!(
            "ffiSym('{sym}') failed: symbol not found"
        )));
    }
    Ok((ptr as usize) as i64)
}

pub fn ffi_alloc(size: i64) -> Result<i64, EvalError> {
    if size <= 0 || size > 512 * 1024 * 1024 {
        return Err(EvalError::BuiltinError(format!(
            "ffiAlloc: invalid allocation size {size}"
        )));
    }
    let ptr = unsafe { libc::calloc(1, size as usize) };
    if ptr.is_null() {
        return Err(EvalError::BuiltinError(format!(
            "ffiAlloc({size}): out of memory"
        )));
    }
    Ok((ptr as usize) as i64)
}

pub fn ffi_free(ptr: i64) -> Result<(), EvalError> {
    if ptr != 0 {
        unsafe { libc::free((ptr as usize) as *mut c_void) };
    }
    Ok(())
}

pub fn ffi_read(ptr: i64, len: i64) -> Result<Vec<u8>, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiRead: null pointer".into()));
    }
    if len < 0 || len > 64 * 1024 * 1024 {
        return Err(EvalError::BuiltinError(format!("ffiRead: invalid len {len}")));
    }
    let slice = unsafe { std::slice::from_raw_parts((ptr as usize) as *const u8, len as usize) };
    Ok(slice.to_vec())
}

pub fn ffi_write(ptr: i64, bytes: &[u8]) -> Result<(), EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiWrite: null pointer".into()));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), (ptr as usize) as *mut u8, bytes.len());
    }
    Ok(())
}

pub fn ffi_load32(ptr: i64, idx: i64) -> Result<i32, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiLoad32: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiLoad32: negative index".into()));
    }
    Ok(unsafe { *((ptr as usize as *const i32).add(idx as usize)) })
}

pub fn ffi_store32(ptr: i64, idx: i64, val: i64) -> Result<(), EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiStore32: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiStore32: negative index".into()));
    }
    unsafe {
        *((ptr as usize as *mut i32).add(idx as usize)) = val as i32;
    }
    Ok(())
}

pub fn ffi_load_i8(ptr: i64, idx: i64) -> Result<i8, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiLoadI8: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiLoadI8: negative index".into()));
    }
    Ok(unsafe { *((ptr as usize as *const i8).add(idx as usize)) })
}

pub fn ffi_store8(ptr: i64, idx: i64, val: i64) -> Result<(), EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiStore8: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiStore8: negative index".into()));
    }
    unsafe {
        *((ptr as usize as *mut u8).add(idx as usize)) = val as u8;
    }
    Ok(())
}

pub fn ffi_load_u8(ptr: i64, idx: i64) -> Result<u8, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiLoadU8: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiLoadU8: negative index".into()));
    }
    Ok(unsafe { *((ptr as usize as *const u8).add(idx as usize)) })
}

pub fn ffi_load16(ptr: i64, idx: i64) -> Result<i16, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiLoad16: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiLoad16: negative index".into()));
    }
    Ok(unsafe { *((ptr as usize as *const i16).add(idx as usize)) })
}

pub fn ffi_store16(ptr: i64, idx: i64, val: i64) -> Result<(), EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiStore16: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiStore16: negative index".into()));
    }
    unsafe {
        *((ptr as usize as *mut i16).add(idx as usize)) = val as i16;
    }
    Ok(())
}

pub fn ffi_load64(ptr: i64, idx: i64) -> Result<i64, EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiLoad64: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiLoad64: negative index".into()));
    }
    Ok(unsafe { *((ptr as usize as *const i64).add(idx as usize)) })
}

pub fn ffi_store64(ptr: i64, idx: i64, val: i64) -> Result<(), EvalError> {
    if ptr == 0 {
        return Err(EvalError::BuiltinError("ffiStore64: null pointer".into()));
    }
    if idx < 0 {
        return Err(EvalError::BuiltinError("ffiStore64: negative index".into()));
    }
    unsafe {
        *((ptr as usize as *mut i64).add(idx as usize)) = val;
    }
    Ok(())
}

pub fn ffi_call(fn_ptr: i64, sig: &str, args: &[PlutusData]) -> Result<PlutusData, EvalError> {
    if fn_ptr == 0 {
        return Err(EvalError::BuiltinError(format!(
            "ffiCall('{sig}'): null function pointer"
        )));
    }
    let ffi = libffi()?;
    let prepared = prepare_sig(sig)?;
    if args.len() != prepared.arg_specs.len() {
        return Err(EvalError::BuiltinError(format!(
            "ffiCall('{sig}'): expected {} args, got {}",
            prepared.arg_specs.len(),
            args.len()
        )));
    }

    let mut pinned_cstrs = Vec::new();
    let mut pinned_bufs = Vec::new();
    let mut arg_storage: Vec<Vec<u8>> = Vec::with_capacity(args.len());
    let mut arg_ptrs: Vec<*mut c_void> = Vec::with_capacity(args.len());

    for (spec, data) in prepared.arg_specs.iter().zip(args.iter()) {
        let (sz, _) = spec.size_align();
        let mut buf = vec![0u8; sz.max(8)];
        encode_value_into(
            spec,
            data,
            &mut buf[..sz],
            &mut pinned_cstrs,
            &mut pinned_bufs,
        )?;
        arg_ptrs.push(buf.as_mut_ptr() as *mut c_void);
        arg_storage.push(buf);
    }

    let (ret_size, _) = prepared.ret_spec.size_align();
    let mut ret_words = vec![0u64; ret_size.div_ceil(8).max(2)];
    let ret_ptr = ret_words.as_mut_ptr() as *mut c_void;

    unsafe {
        let mut cif = prepared.cif;
        (ffi.call)(
            &mut cif,
            (fn_ptr as usize) as *const c_void,
            ret_ptr,
            if arg_ptrs.is_empty() {
                std::ptr::null_mut()
            } else {
                arg_ptrs.as_mut_ptr()
            },
        );
    }

    let rbytes = unsafe { std::slice::from_raw_parts(ret_ptr as *const u8, ret_words.len() * 8) };
    Ok(match &prepared.ret_spec {
        ValType::Void => PlutusData::Integer(0.into()),
        ValType::U8 => PlutusData::Integer(((ret_words[0] as u8) as i64).into()),
        ValType::I8 => PlutusData::Integer(((rbytes[0] as i8) as i64).into()),
        ValType::I16 => PlutusData::Integer(
            (i16::from_ne_bytes(rbytes[..2].try_into().unwrap()) as i64).into(),
        ),
        ValType::U16 => PlutusData::Integer(
            (u16::from_ne_bytes(rbytes[..2].try_into().unwrap()) as i64).into(),
        ),
        ValType::U64 | ValType::Usize => PlutusData::Integer(BigInt::from(ret_words[0])),
        ValType::NullableCStr => {
            let p = ret_words[0] as usize as *const c_char;
            if p.is_null() {
                PlutusData::Constr(0, Vec::new())
            } else {
                PlutusData::Constr(
                    1,
                    vec![PlutusData::Bytes(unsafe { CStr::from_ptr(p).to_bytes().to_vec() })],
                )
            }
        }
        ValType::I32 => PlutusData::Integer(((ret_words[0] as i64 as i32) as i64).into()),
        ValType::U32 => PlutusData::Integer(((ret_words[0] as u32) as i64).into()),
        ValType::I64 => PlutusData::Integer((ret_words[0] as i64).into()),
        ValType::Ptr => PlutusData::Integer((ret_words[0] as i64).into()),
        ValType::CStr => {
            let p = ret_words[0] as usize as *const c_char;
            if p.is_null() {
                PlutusData::Bytes(Vec::new())
            } else {
                PlutusData::Bytes(unsafe { CStr::from_ptr(p).to_bytes().to_vec() })
            }
        }
        ValType::F32Int => {
            let v = f32::from_ne_bytes(rbytes[..4].try_into().unwrap());
            PlutusData::Integer((v as i64).into())
        }
        ValType::F32Bits => {
            let v = f32::from_ne_bytes(rbytes[..4].try_into().unwrap());
            PlutusData::Integer((v.to_bits() as i64).into())
        }
        ValType::F64Int => {
            let v = f64::from_ne_bytes(rbytes[..8].try_into().unwrap());
            PlutusData::Integer((v as i64).into())
        }
        ValType::F64Bits => {
            let v = f64::from_ne_bytes(rbytes[..8].try_into().unwrap());
            PlutusData::Integer((v.to_bits() as i64).into())
        }
        ValType::Struct { size, .. } => PlutusData::Bytes(rbytes[..*size].to_vec()),
    })
}

}
