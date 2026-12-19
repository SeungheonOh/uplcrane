//! v0.9.0 M0 hard abort gate: synthetic 320x200 column+span UPLC rasterizer.
//!
//! The guest program is `Constr 0 [init_fn, tick_fn, fb_info_fn]`:
//! `init_fn` installs a 256-byte palette and a 256-byte texture in guest
//! linear memory via `memInit`; every `tick_fn(frame)` renders all
//! 64,000 pixels (320x200, 4 bytes each at FB base 4096) with a Tier-2
//! `FuncKind::Loop` pixel loop using `fixedMul16`, `i32*`, `memLoadU8`
//! and `memStore32`. The host drives it through
//! `LazyCompiledProgram::{execute_val_in_ctx, call_closure_in_ctx}` with a
//! `RuntimeCtx` arena watermark saved right after `init_fn` and reset
//! after every frame.
//!
//! Prints the four gate measurements as `KEY=VALUE` lines and asserts:
//! 1. 10,000 frames at >= 60 FPS
//! 2. < 1 MiB RSS delta between frame 500 and frame 10,000
//! 3. < 500 ms lazy Tier-2 startup (engine + compile_lazy + first init/tick)
//! 4. BLAKE2b-256 of linear_mem[0..256_000] (compared across processes by
//!    `tests/m0_uplcrane_v2.rs`)

use std::time::Instant;

use uplcrane::ir::FuncKind;
use uplcrane::runtime::{RuntimeCtx, VAL_UNIT, encode_fixnum};
use uplcrane::{ExBudget, JitConfig, JitEngine, OptLevel, lower_program, parse_program};

const WIDTH: u64 = 320;
const HEIGHT: u64 = 200;
const PIXELS: u64 = WIDTH * HEIGHT; // 64_000
const FB_BASE: u64 = 4096;
const FRAMES: u64 = 10_000;
const HASH_LEN: usize = 256_000;
const MIB: u64 = 1024 * 1024;

fn ci(n: u64) -> String {
    format!("(con integer {n})")
}

fn call(name: &str, args: &[&str]) -> String {
    let mut s = format!("[(builtin {name})");
    for a in args {
        s.push(' ');
        s.push_str(a);
    }
    s.push(']');
    s
}

fn force_if(cond: &str, then: &str, els: &str) -> String {
    format!(
        "(force [(force (builtin ifThenElse)) {cond} (delay {then}) (delay {els})])"
    )
}

fn bytestring_hex(seed_mul: u32, seed_add: u32) -> String {
    let mut s = String::with_capacity(512);
    for i in 0..256u32 {
        s.push_str(&format!("{:02x}", (i.wrapping_mul(seed_mul).wrapping_add(seed_add)) & 0xff));
    }
    s
}

/// guest rhs: [(builtin B) a b]
fn bin(b: &str, a: &str, bb: &str) -> String {
    call(b, &[a, bb])
}

fn build_program_text() -> String {
    let palette = bytestring_hex(37, 11);
    let texture = bytestring_hex(91, 7);

    // init_fn(_) = memInit(0, palette) ;; memInit(256, texture) ;; ()
    let init_pal = call(
        "memInit",
        &[&ci(0), &format!("(con bytestring #{palette})")],
    );
    let init_tex = call(
        "memInit",
        &[&ci(256), &format!("(con bytestring #{texture})")],
    );
    let init_fn = format!("(lam _u [(lam _a [(lam _b (con unit ())) {init_tex}]) {init_pal}])");

    // Loop body pieces (names bound by M's lams: self i x y acc dummy,
    // plus `frame` captured from the enclosing tick lam).
    let shade = bin(
        "i32Sar",
        &bin("fixedMul16", &bin("i32Mul", "x", &ci(65536)), &ci(49152)),
        &ci(16),
    );
    let pal = bin(
        "i32And",
        &bin("i32Add", &bin("i32Xor", "x", "y"), &shade),
        &ci(255),
    );
    let tex = call("memLoadU8", &[&pal]);
    let tex2 = call("memLoadU8", &[&bin("i32Add", &ci(256), &pal)]);
    let pix = bin(
        "i32Or",
        &bin("i32Shl", &tex, &ci(16)),
        &bin(
            "i32Or",
            &bin("i32Shl", &tex2, &ci(8)),
            &bin(
                "i32And",
                &bin("i32Add", "frame", &bin("i32Add", "x", "y")),
                &ci(255),
            ),
        ),
    );
    let addr = bin("i32Add", &ci(FB_BASE), &bin("i32Shl", "i", &ci(2)));
    let store = call("memStore32", &[&addr, &pix]);
    let acc1 = bin("i32Add", "acc", &pix);
    let i1 = bin("i32Add", "i", &ci(1));
    let x1raw = bin("i32Add", "x", &ci(1));
    let wrap = bin("equalsInteger", &x1raw, &ci(WIDTH));
    let x1 = force_if(&wrap, &ci(0), &x1raw);
    let y1 = force_if(&wrap, &bin("i32Add", "y", &ci(1)), "y");
    // [self self i1 x1 y1 acc1 store-as-dummy]: the store evaluates as the
    // last backedge argument, before LoopContinue jumps back.
    let rec = format!("[self self {i1} {x1} {y1} {acc1} {store}]");
    let done = bin("equalsInteger", "i", &ci(PIXELS));
    let body = force_if(&done, "acc", &rec);
    let m = format!(
        "(lam self (lam i (lam x (lam y (lam acc (lam dummy {body}))))))"
    );
    // tick_fn(frame) = [(lam s [s s]) M 0 0 0 0 acc0 unit]  (SelfPass comb)
    let mut tick = format!("[(lam s [s s]) {m}");
    for _ in 0..4 {
        tick.push_str(&format!(" {}", ci(0)));
    }
    tick.push_str(" (con unit ())]");
    let tick_fn = format!("(lam frame {tick})");

    let fb_info_fn = format!(
        "(lam _u (constr 0 {} {} {}))",
        ci(WIDTH),
        ci(HEIGHT),
        ci(FB_BASE)
    );

    format!("(program 1.1.0 (constr 0 {init_fn} {tick_fn} {fb_info_fn}))")
}

/// Current OS RSS in bytes. macOS: `getrusage(RUSAGE_SELF).ru_maxrss`
/// (peak RSS, in bytes on macOS). Linux: resident pages from
/// `/proc/self/statm` times the page size.
#[cfg(target_os = "macos")]
fn rss_bytes() -> u64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    assert_eq!(rc, 0, "getrusage failed");
    usage.ru_maxrss as u64
}

#[cfg(target_os = "linux")]
fn rss_bytes() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").expect("read /proc/self/statm");
    let resident_pages: u64 = statm
        .split_whitespace()
        .nth(1)
        .expect("statm resident field")
        .parse()
        .expect("statm resident parses");
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    assert!(page > 0, "sysconf pagesize");
    resident_pages * page as u64
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn rss_bytes() -> u64 {
    0
}

fn hex32(digest: &[u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    let budget = ExBudget::unlimited();
    let cfg = JitConfig {
        track_budget: false,
        capture_clif: false,
        opt_level: OptLevel::Speed,
    };

    let prog_text = build_program_text();
    let program = parse_program(&prog_text).expect("parse rasterizer");
    let ir = lower_program(&program).expect("lower rasterizer");
    let loop_arity = ir
        .functions
        .iter()
        .find_map(|f| match f.kind {
            FuncKind::Loop(a) => Some(a),
            _ => None,
        })
        .expect("rasterizer must lower to a FuncKind::Loop pixel loop");

    // Gate 3 (startup): engine creation + lazy compile + entry + init +
    // first tick (forces lazy Tier-2 compile of tick and the pixel loop).
    let t_start = Instant::now();
    let engine = JitEngine::new().expect("jit engine");
    let mut lazy = engine.compile_lazy(ir, cfg).expect("lazy compile");
    let mut ctx = lazy.new_ctx(budget);

    let root = lazy
        .execute_val_in_ctx(&mut ctx)
        .expect("execute rasterizer entry");
    let (tag, fields) = ctx.raw_constr_fields(root).expect("root Constr 0");
    assert_eq!(tag, 0, "root must be Constr 0");
    assert_eq!(fields.len(), 3, "root fields [init_fn, tick_fn, fb_info_fn]");
    let (init_fn, tick_fn, fb_info_fn) = (fields[0], fields[1], fields[2]);

    let init_out = lazy
        .call_closure_in_ctx(init_fn, VAL_UNIT, &mut ctx)
        .expect("init_fn");
    assert_eq!(init_out, VAL_UNIT, "init_fn returns unit");
    assert_eq!(&ctx.linear_mem()[0..4], &[11, 48, 85, 122], "palette installed by memInit");

    // Host watermark: everything live from here on (init/tick/fb closures,
    // constants, palette) survives every per-frame reset below.
    let wm = ctx.save_watermark();
    let arena_after_init = ctx.arena_bytes_used();

    let acc0 = lazy
        .call_closure_in_ctx(tick_fn, encode_fixnum(0), &mut ctx)
        .expect("tick frame 0");
    let startup_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    ctx.reset_to_watermark(wm);

    // fb_info_fn sanity: Constr 0 [320, 200, 4096].
    let fb = lazy
        .call_closure_in_ctx(fb_info_fn, VAL_UNIT, &mut ctx)
        .expect("fb_info_fn");
    let (fb_tag, fb_fields) = ctx.raw_constr_fields(fb).expect("fb_info Constr");
    assert_eq!(fb_tag, 0);
    let fb_vals: Vec<i64> = fb_fields.iter().map(|&v| (v as i64) >> 1).collect();
    assert_eq!(
        fb_vals,
        vec![WIDTH as i64, HEIGHT as i64, FB_BASE as i64],
        "fb_info [width, height, fb_base]"
    );
    ctx.reset_to_watermark(wm);

    // Timed gate loop: frames 1..10_000, watermark reset after each frame.
    // Frame 0 already ran above; together they make the 10,000 frames.
    let t_frames = Instant::now();
    let mut rss_500: u64 = 0;
    let mut acc = acc0;
    for frame in 1..FRAMES {
        acc = lazy
            .call_closure_in_ctx(tick_fn, encode_fixnum(frame as i64), &mut ctx)
            .unwrap_or_else(|e| panic!("tick frame {frame}: {e}"));
        ctx.reset_to_watermark(wm);
        if frame == 500 {
            rss_500 = rss_bytes();
        }
    }
    let frame_secs = t_frames.elapsed().as_secs_f64();
    let fps = (FRAMES as f64 - 1.0) / frame_secs.max(1e-9);
    let rss_final = rss_bytes();
    let rss_delta = rss_final.saturating_sub(rss_500);
    let digest = ctx.linear_mem_blake2b_256(HASH_LEN);
    let stats = lazy.stats();

    // Per-frame arena must return to the watermark exactly (0 leaked).
    assert_eq!(
        ctx.arena_bytes_used(),
        arena_after_init,
        "arena must rewind to the watermark after every frame"
    );

    println!("LOOP_ARITY={loop_arity}");
    println!("LAZY_FUNCS={}/{}", stats.compiled_funcs, stats.total_funcs);
    println!("STARTUP_MS={startup_ms:.3}");
    println!("FRAMES={FRAMES}");
    println!("FRAME_SECONDS={frame_secs:.3}");
    println!("FPS={fps:.2}");
    println!("RSS_500_BYTES={rss_500}");
    println!("RSS_10000_BYTES={rss_final}");
    println!("RSS_DELTA_BYTES={rss_delta}");
    println!("ACC={}", (acc as i64) >> 1);
    println!("BLAKE2B256={}", hex32(&digest));

    assert!(fps >= 60.0, "gate 1 failed: {fps:.2} FPS < 60");
    assert!(
        rss_delta < MIB,
        "gate 2 failed: RSS delta {rss_delta} bytes >= 1 MiB"
    );
    assert!(startup_ms < 500.0, "gate 3 failed: startup {startup_ms:.3} ms >= 500");
    let _: &RuntimeCtx = &ctx;
}
