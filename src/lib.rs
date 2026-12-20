pub mod ast;
#[cfg(feature = "cranelift")]
pub mod baseline_jit;
pub mod builtins;
pub mod ffi;
pub mod flat;
pub mod flat_ast;
pub mod ir;
#[cfg(feature = "cranelift")]
pub mod jit;
pub mod parser;
pub mod runtime;
#[cfg(feature = "wasm-backend")]
pub mod wasm_backend;

pub use ast::{
    BlsG1, BlsG2, BlsMlResult, Builtin, Constant, EvalError, EvalResult, ExBudget, OutputValue,
    PlutusData, PlutusValue, Program, Term, Type, Version, alpha_eq_term,
};
#[cfg(feature = "cranelift")]
pub use baseline_jit::{BaselineCompiledProgram, BaselineStats};
pub use flat::{decode_program, encode_program};
pub use flat_ast::{FlatAst, decode_flat_ast};
pub use ir::{lower_program, lower_program_with_readback};
#[cfg(feature = "cranelift")]
pub use jit::{
    CompileTimings, CompiledProgram, JitCompileError, JitConfig, JitEngine, LazyCompiledProgram,
    LazyStats, OptLevel, TieredProgram, compile_jit,
};
pub use parser::{parse_program, parse_term};
pub use runtime::ArenaWatermark;
#[cfg(feature = "wasm-backend")]
pub use wasm_backend::{WasmBackendError, compile_ir_to_wasm, compile_program_to_wasm};
