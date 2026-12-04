use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::time::{Duration, Instant};

use crate::emulator::{
    DMG_PALETTE_RGB, GB_HEIGHT, GB_WIDTH, GameBoySession, JOY_A, JOY_B, JOY_DOWN, JOY_LEFT,
    JOY_RIGHT, JOY_SELECT, JOY_START, JOY_UP, fb_shade,
};

const SDL_INIT_VIDEO: u32 = 0x0000_0020;
const SDL_WINDOWPOS_CENTERED: c_int = 0x2FFF_0000u32 as c_int;
const SDL_WINDOW_SHOWN: u32 = 0x0000_0004;
const SDL_WINDOW_RESIZABLE: u32 = 0x0000_0020;
const SDL_RENDERER_ACCELERATED: u32 = 0x0000_0002;
const SDL_RENDERER_PRESENTVSYNC: u32 = 0x0000_0004;
const SDL_PIXELFORMAT_RGB24: u32 = 0x1710_1803;
const SDL_TEXTUREACCESS_STREAMING: c_int = 1;
const SDL_QUIT: u32 = 0x100;

const SC_A: usize = 4;
const SC_D: usize = 7;
const SC_R: usize = 21;
const SC_S: usize = 22;
const SC_W: usize = 26;
const SC_X: usize = 27;
const SC_Z: usize = 29;
const SC_RETURN: usize = 40;
const SC_ESCAPE: usize = 41;
const SC_TAB: usize = 43;
const SC_SPACE: usize = 44;
const SC_RIGHT: usize = 79;
const SC_LEFT: usize = 80;
const SC_DOWN: usize = 81;
const SC_UP: usize = 82;
const SC_LSHIFT: usize = 225;

#[repr(C)]
#[derive(Clone, Copy)]
struct SdlEvent {
    type_: u32,
    pad: [u8; 60],
}

impl Default for SdlEvent {
    fn default() -> Self {
        Self {
            type_: 0,
            pad: [0u8; 60],
        }
    }
}

struct Sdl2Lib {
    handle: *mut c_void,
    path: String,
    sdl_init: unsafe extern "C" fn(u32) -> c_int,
    sdl_quit: unsafe extern "C" fn(),
    sdl_create_window: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, c_int, u32) -> *mut c_void,
    sdl_destroy_window: unsafe extern "C" fn(*mut c_void),
    sdl_create_renderer: unsafe extern "C" fn(*mut c_void, c_int, u32) -> *mut c_void,
    sdl_destroy_renderer: unsafe extern "C" fn(*mut c_void),
    sdl_create_texture: unsafe extern "C" fn(*mut c_void, u32, c_int, c_int, c_int) -> *mut c_void,
    sdl_destroy_texture: unsafe extern "C" fn(*mut c_void),
    sdl_update_texture: unsafe extern "C" fn(*mut c_void, *const c_void, *const c_void, c_int) -> c_int,
    sdl_render_clear: unsafe extern "C" fn(*mut c_void) -> c_int,
    sdl_render_copy: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, *const c_void) -> c_int,
    sdl_render_present: unsafe extern "C" fn(*mut c_void),
    sdl_poll_event: unsafe extern "C" fn(*mut SdlEvent) -> c_int,
    sdl_get_keyboard_state: unsafe extern "C" fn(*mut c_int) -> *const u8,
    sdl_set_window_title: unsafe extern "C" fn(*mut c_void, *const c_char),
    sdl_get_error: unsafe extern "C" fn() -> *const c_char,
}

impl Drop for Sdl2Lib {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { libc::dlclose(self.handle) };
        }
    }
}

unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &str) -> Result<T, String> {
    let c = CString::new(name).map_err(|e| e.to_string())?;
    let sym = unsafe { libc::dlsym(handle, c.as_ptr()) };
    if sym.is_null() {
        return Err(format!("missing SDL2 symbol '{name}'"));
    }
    Ok(unsafe { std::mem::transmute_copy(&sym) })
}

impl Sdl2Lib {
    fn load() -> Result<Self, String> {
        let candidates = [
            "/opt/homebrew/lib/libSDL2.dylib",
            "/usr/local/lib/libSDL2.dylib",
            "libSDL2.dylib",
            "libSDL2-2.0.0.dylib",
            "libSDL2-2.0.so.0",
            "libSDL2.so",
        ];
        let mut chosen_handle = ptr::null_mut();
        let mut chosen_path = String::new();
        for &cand in &candidates {
            let Ok(cpath) = CString::new(cand) else {
                continue;
            };
            let h = unsafe { libc::dlopen(cpath.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if !h.is_null() {
                chosen_handle = h;
                chosen_path = cand.to_string();
                break;
            }
        }
        if chosen_handle.is_null() {
            return Err("could not load libSDL2 via dlopen (install via `brew install sdl2`)".into());
        }

        unsafe {
            let lib = Self {
                handle: chosen_handle,
                path: chosen_path,
                sdl_init: load_sym(chosen_handle, "SDL_Init")?,
                sdl_quit: load_sym(chosen_handle, "SDL_Quit")?,
                sdl_create_window: load_sym(chosen_handle, "SDL_CreateWindow")?,
                sdl_destroy_window: load_sym(chosen_handle, "SDL_DestroyWindow")?,
                sdl_create_renderer: load_sym(chosen_handle, "SDL_CreateRenderer")?,
                sdl_destroy_renderer: load_sym(chosen_handle, "SDL_DestroyRenderer")?,
                sdl_create_texture: load_sym(chosen_handle, "SDL_CreateTexture")?,
                sdl_destroy_texture: load_sym(chosen_handle, "SDL_DestroyTexture")?,
                sdl_update_texture: load_sym(chosen_handle, "SDL_UpdateTexture")?,
                sdl_render_clear: load_sym(chosen_handle, "SDL_RenderClear")?,
                sdl_render_copy: load_sym(chosen_handle, "SDL_RenderCopy")?,
                sdl_render_present: load_sym(chosen_handle, "SDL_RenderPresent")?,
                sdl_poll_event: load_sym(chosen_handle, "SDL_PollEvent")?,
                sdl_get_keyboard_state: load_sym(chosen_handle, "SDL_GetKeyboardState")?,
                sdl_set_window_title: load_sym(chosen_handle, "SDL_SetWindowTitle")?,
                sdl_get_error: load_sym(chosen_handle, "SDL_GetError")?,
            };
            Ok(lib)
        }
    }

    fn err_msg(&self, prefix: &str) -> String {
        let p = unsafe { (self.sdl_get_error)() };
        if p.is_null() {
            prefix.to_string()
        } else {
            let s = unsafe { CStr::from_ptr(p) }.to_string_lossy();
            format!("{prefix}: {s}")
        }
    }
}

pub fn probe_sdl2() -> Result<String, String> {
    let lib = Sdl2Lib::load()?;
    Ok(format!("loaded {} (16/16 SDL2 symbols resolved)", lib.path))
}

pub fn run_sdl_gameboy(
    session: &mut GameBoySession,
    rom_name: &str,
    cycles_per_call: u64,
    scale: u32,
    verbose: bool,
) -> Result<(), String> {
    let rom_title = std::path::Path::new(rom_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(rom_name);
    let sdl = Sdl2Lib::load()?;
    let scale = scale.clamp(1, 8) as c_int;
    let win_w = (GB_WIDTH as c_int) * scale;
    let win_h = (GB_HEIGHT as c_int) * scale;

    unsafe {
        if (sdl.sdl_init)(SDL_INIT_VIDEO) != 0 {
            return Err(sdl.err_msg("SDL_Init(VIDEO) failed"));
        }
        let init_title = CString::new(format!("uplcrane-gb — {rom_title}")).unwrap();
        let window = (sdl.sdl_create_window)(
            init_title.as_ptr(),
            SDL_WINDOWPOS_CENTERED,
            SDL_WINDOWPOS_CENTERED,
            win_w,
            win_h,
            SDL_WINDOW_SHOWN | SDL_WINDOW_RESIZABLE,
        );
        if window.is_null() {
            (sdl.sdl_quit)();
            return Err(sdl.err_msg("SDL_CreateWindow failed"));
        }

        let mut renderer = (sdl.sdl_create_renderer)(
            window,
            -1,
            SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC,
        );
        if renderer.is_null() {
            renderer = (sdl.sdl_create_renderer)(window, -1, 0);
        }
        if renderer.is_null() {
            (sdl.sdl_destroy_window)(window);
            (sdl.sdl_quit)();
            return Err(sdl.err_msg("SDL_CreateRenderer failed"));
        }

        let texture = (sdl.sdl_create_texture)(
            renderer,
            SDL_PIXELFORMAT_RGB24,
            SDL_TEXTUREACCESS_STREAMING,
            GB_WIDTH as c_int,
            GB_HEIGHT as c_int,
        );
        if texture.is_null() {
            (sdl.sdl_destroy_renderer)(renderer);
            (sdl.sdl_destroy_window)(window);
            (sdl.sdl_quit)();
            return Err(sdl.err_msg("SDL_CreateTexture failed"));
        }

        let mut rgb = vec![0u8; GB_WIDTH * GB_HEIGHT * 3];
        let target_frame_dt = Duration::from_secs_f64(1.0 / 59.7275);
        let mut ev = SdlEvent::default();
        let mut fps_timer = Instant::now();
        let mut frames_in_window = 0u32;
        let mut work_time_acc = Duration::ZERO;
        let mut calls_acc = 0usize;
        let mut running = true;
        let mut prev_r_down = false;

        println!(
            "SDL2 window open ({win_w}x{win_h}) | Controls: Arrows/WASD=D-Pad, Z/Space=A, X=B, Tab/Shift=Select, Enter=Start, R=Reset, Esc=Quit"
        );

        while running {
            let frame_start = Instant::now();
            while (sdl.sdl_poll_event)(&mut ev) != 0 {
                if ev.type_ == SDL_QUIT {
                    running = false;
                }
            }

            let mut numkeys: c_int = 0;
            let keys_ptr = (sdl.sdl_get_keyboard_state)(&mut numkeys);
            let keys = if keys_ptr.is_null() || numkeys <= 0 {
                &[]
            } else {
                std::slice::from_raw_parts(keys_ptr, numkeys as usize)
            };
            let key = |sc: usize| -> bool { sc < keys.len() && keys[sc] != 0 };

            if key(SC_ESCAPE) {
                running = false;
            }
            let r_down = key(SC_R);
            if r_down && !prev_r_down {
                session.reset();
            }
            prev_r_down = r_down;

            let mut joypad = 0u8;
            if key(SC_RIGHT) || key(SC_D) {
                joypad |= JOY_RIGHT;
            }
            if key(SC_LEFT) || key(SC_A) {
                joypad |= JOY_LEFT;
            }
            if key(SC_UP) || key(SC_W) {
                joypad |= JOY_UP;
            }
            if key(SC_DOWN) || key(SC_S) {
                joypad |= JOY_DOWN;
            }
            if key(SC_Z) || key(SC_SPACE) {
                joypad |= JOY_A;
            }
            if key(SC_X) {
                joypad |= JOY_B;
            }
            if key(SC_TAB) || key(SC_LSHIFT) {
                joypad |= JOY_SELECT;
            }
            if key(SC_RETURN) {
                joypad |= JOY_START;
            }

            let t_work = Instant::now();
            let (calls, _delta_cyc) = session.step_frame(joypad, cycles_per_call)?;
            let fb = session.render_framebuffer()?;
            work_time_acc += t_work.elapsed();
            calls_acc += calls;

            for y in 0..GB_HEIGHT {
                for x in 0..GB_WIDTH {
                    let [r, g, b] = DMG_PALETTE_RGB[fb_shade(&fb, x, y) as usize];
                    let dst = (y * GB_WIDTH + x) * 3;
                    rgb[dst] = r;
                    rgb[dst + 1] = g;
                    rgb[dst + 2] = b;
                }
            }

            (sdl.sdl_update_texture)(
                texture,
                ptr::null(),
                rgb.as_ptr() as *const c_void,
                (GB_WIDTH * 3) as c_int,
            );
            (sdl.sdl_render_clear)(renderer);
            (sdl.sdl_render_copy)(renderer, texture, ptr::null(), ptr::null());
            (sdl.sdl_render_present)(renderer);

            frames_in_window += 1;
            let fps_elapsed = fps_timer.elapsed();
            if fps_elapsed >= Duration::from_millis(500) {
                let real_fps = (frames_in_window as f64) / fps_elapsed.as_secs_f64();
                let emu_fps = (frames_in_window as f64) / work_time_acc.as_secs_f64().max(1e-6);
                let avg_calls = calls_acc / (frames_in_window as usize).max(1);
                let title = CString::new(format!(
                    "uplcrane-gb [{rom_title} | {}] — {real_fps:.1} FPS (UPLC cap {emu_fps:.0} FPS, {avg_calls} calls/frame)",
                    session.engine_name(),
                ))
                .unwrap_or_else(|_| init_title.clone());
                (sdl.sdl_set_window_title)(window, title.as_ptr());
                if verbose {
                    println!(
                        "[sdl] {real_fps:.1} FPS (UPLC cap {emu_fps:.0} FPS, {avg_calls} calls/frame, arena {} KB, {} compactions)",
                        session.arena_bytes() / 1024,
                        session.compactions(),
                    );
                }
                fps_timer = Instant::now();
                frames_in_window = 0;
                work_time_acc = Duration::ZERO;
                calls_acc = 0;
            }

            let frame_elapsed = frame_start.elapsed();
            if frame_elapsed < target_frame_dt {
                std::thread::sleep(target_frame_dt - frame_elapsed);
            }
        }

        (sdl.sdl_destroy_texture)(texture);
        (sdl.sdl_destroy_renderer)(renderer);
        (sdl.sdl_destroy_window)(window);
        (sdl.sdl_quit)();
    }

    Ok(())
}
