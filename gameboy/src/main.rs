use std::env;
use std::fs;
use std::path::Path;
use std::process;
use std::str::FromStr;
use std::time::Instant;

use uplcrane_gb::{
    GB_CPU_HZ, GB_FRAME_CYCLES, GameBoySession, build_gameboy_uplc,
    build_interactive_gameboy_uplc, run_sdl_gameboy, write_png_dmg,
};

const USAGE: &str = "\
uplcrane-gb — Pure UPLC 1.1.0 Game Boy (DMG) Emulator

Usage:
  uplcrane-gb play <rom.gb> [--scale N] [--cycles-per-call N] [--baseline] [-v|--verbose]
  uplcrane-gb run  <rom.gb> [--frames N] [--cycles-per-call N] [--out file.png] [--baseline] [-v|--verbose]
  uplcrane-gb dump <rom.gb> <out.uplc> [--frames N] [-v|--verbose]";

enum Command {
    Help,
    Play {
        rom: String,
        scale: u32,
        cycles_per_call: u64,
        baseline: bool,
        verbose: bool,
    },
    Run {
        rom: String,
        frames: u32,
        cycles_per_call: u64,
        out_png: Option<String>,
        baseline: bool,
        verbose: bool,
    },
    Dump {
        rom: String,
        out: String,
        frames: Option<u32>,
        verbose: bool,
    },
}

fn next_arg<T: FromStr>(it: &mut impl Iterator<Item = String>, flag: &str) -> Result<T, String> {
    let raw = it
        .next()
        .ok_or_else(|| format!("{flag} requires a value"))?;
    raw.parse::<T>()
        .map_err(|_| format!("invalid value '{raw}' for {flag}"))
}

fn require_pos(it: &mut impl Iterator<Item = String>, name: &str) -> Result<String, String> {
    it.next()
        .filter(|s| !s.starts_with('-'))
        .ok_or_else(|| format!("missing required argument <{name}>"))
}

fn parse_args() -> Result<Command, String> {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut pre_verbose = false;
    let mut filtered = Vec::with_capacity(raw.len());
    for arg in raw {
        if arg == "-v" || arg == "--verbose" {
            pre_verbose = true;
        } else {
            filtered.push(arg);
        }
    }

    let mut it = filtered.into_iter();
    let Some(sub) = it.next() else {
        return Ok(Command::Help);
    };

    match sub.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "play" => {
            let rom = require_pos(&mut it, "rom.gb")?;
            let mut scale = 4u32;
            let mut cycles_per_call = GB_FRAME_CYCLES;
            let mut baseline = false;
            while let Some(flag) = it.next() {
                match flag.as_str() {
                    "--scale" => scale = next_arg(&mut it, "--scale")?,
                    "--cycles-per-call" => {
                        cycles_per_call = next_arg::<u64>(&mut it, "--cycles-per-call")?.max(1);
                    }
                    "--baseline" => baseline = true,
                    other => return Err(format!("unknown flag '{other}'")),
                }
            }
            Ok(Command::Play {
                rom,
                scale,
                cycles_per_call,
                baseline,
                verbose: pre_verbose,
            })
        }
        "run" => {
            let rom = require_pos(&mut it, "rom.gb")?;
            let mut frames = 60u32;
            let mut cycles_per_call = GB_FRAME_CYCLES;
            let mut out_png = None;
            let mut baseline = false;
            while let Some(flag) = it.next() {
                match flag.as_str() {
                    "--frames" => frames = next_arg(&mut it, "--frames")?,
                    "--cycles-per-call" => {
                        cycles_per_call = next_arg::<u64>(&mut it, "--cycles-per-call")?.max(1);
                    }
                    "--out" => out_png = Some(next_arg(&mut it, "--out")?),
                    "--baseline" => baseline = true,
                    other => return Err(format!("unknown flag '{other}'")),
                }
            }
            Ok(Command::Run {
                rom,
                frames,
                cycles_per_call,
                out_png,
                baseline,
                verbose: pre_verbose,
            })
        }
        "dump" => {
            let rom = require_pos(&mut it, "rom.gb")?;
            let out = require_pos(&mut it, "out.uplc")?;
            let mut frames = None;
            while let Some(flag) = it.next() {
                match flag.as_str() {
                    "--frames" => frames = Some(next_arg(&mut it, "--frames")?),
                    other => return Err(format!("unknown flag '{other}'")),
                }
            }
            Ok(Command::Dump {
                rom,
                out,
                frames,
                verbose: pre_verbose,
            })
        }
        other => Err(format!("unknown subcommand '{other}'")),
    }
}

fn print_rom_header(rom: &[u8]) {
    let raw_title = rom.get(0x0134..0x0144).unwrap_or(&[]);
    let title: String = raw_title
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' })
        .collect();
    let cart = rom.get(0x0147).copied().unwrap_or(0);
    let ram = rom.get(0x0149).copied().unwrap_or(0);
    println!(
        "ROM: title={title:?}, size={} KiB ({} banks), cart=0x{cart:02X}, ram=0x{ram:02X}",
        rom.len() / 1024,
        rom.len().div_ceil(16384),
    );
}

fn load_session(rom_path: &str, baseline: bool, verbose: bool) -> Result<GameBoySession, String> {
    let rom = fs::read(rom_path).map_err(|e| format!("failed to read '{rom_path}': {e}"))?;
    if verbose {
        print_rom_header(&rom);
    }
    let (session, m) = GameBoySession::new(&rom, baseline)?;
    if verbose {
        println!(
            "Session: {} ({} UPLC nodes) | build {:.2} ms | JIT compile {:.2} ms",
            session.engine_name(),
            m.node_count,
            m.build_time.as_secs_f64() * 1000.0,
            m.compile_time.as_secs_f64() * 1000.0,
        );
    }
    Ok(session)
}

fn cmd_play(
    rom: &str,
    scale: u32,
    cycles_per_call: u64,
    baseline: bool,
    verbose: bool,
) -> Result<(), String> {
    let mut session = load_session(rom, baseline, verbose)?;
    run_sdl_gameboy(&mut session, rom, cycles_per_call, scale, verbose)
}

fn cmd_run(
    rom: &str,
    frames: u32,
    cycles_per_call: u64,
    out_png: Option<&str>,
    baseline: bool,
    verbose: bool,
) -> Result<(), String> {
    let mut session = load_session(rom, baseline, verbose)?;
    let t0 = Instant::now();
    let mut calls = 0usize;
    let mut cycles = 0u64;
    for _ in 0..frames {
        let (c, dc) = session.step_frame(0, cycles_per_call)?;
        calls += c;
        cycles += dc;
    }
    let fb = if out_png.is_some() {
        Some(session.render_framebuffer()?)
    } else {
        None
    };
    let dt = t0.elapsed().as_secs_f64().max(1e-9);
    let info = session.state_info()?;
    println!(
        "{frames} frames in {:.2} ms ({:.2} MHz, {:.2}x DMG, {:.1} FPS)",
        dt * 1000.0,
        (cycles as f64) / dt / 1_000_000.0,
        (cycles as f64) / (dt * GB_CPU_HZ),
        (frames as f64) / dt,
    );
    if verbose {
        println!(
            "Calls: {calls} ({cycles_per_call} cyc/call) | Arena: {} KB ({} compactions)",
            session.arena_bytes() / 1024,
            session.compactions(),
        );
        println!(
            "Regs: PC=0x{:04X} SP=0x{:04X} A={:02X} F={:02X} BC={:02X}{:02X} DE={:02X}{:02X} HL={:02X}{:02X} (total_cycles={})",
            info.pc, info.sp, info.a, info.f, info.b, info.c, info.d, info.e, info.h, info.l, info.total_cycles,
        );
        if !info.serial.is_empty() {
            println!("Serial: {:?}", String::from_utf8_lossy(&info.serial));
        }
    }
    if let (Some(path), Some(fb)) = (out_png, fb) {
        write_png_dmg(Path::new(path), &fb, 3).map_err(|e| format!("failed to write '{path}': {e}"))?;
        println!("Saved {path}");
    }
    Ok(())
}

fn cmd_dump(rom_path: &str, out_path: &str, frames: Option<u32>, verbose: bool) -> Result<(), String> {
    let rom = fs::read(rom_path).map_err(|e| format!("failed to read '{rom_path}': {e}"))?;
    if verbose {
        print_rom_header(&rom);
    }
    let t0 = Instant::now();
    let uplc = match frames {
        Some(n) => build_gameboy_uplc(&rom, n, 0, true),
        None => build_interactive_gameboy_uplc(&rom),
    };
    let nodes = uplc.node_count();
    let txt = uplc.to_uplc_pretty();
    let bytes = txt.len();
    if let Some(parent) = Path::new(out_path).parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create dir '{}': {e}", parent.display()))?;
    }
    fs::write(out_path, txt).map_err(|e| format!("failed to write '{out_path}': {e}"))?;
    if verbose {
        println!(
            "Built {nodes} UPLC nodes in {:.2} ms; wrote {out_path} ({} KB)",
            t0.elapsed().as_secs_f64() * 1000.0,
            bytes / 1024,
        );
    } else {
        println!("Wrote {out_path} ({nodes} nodes)");
    }
    Ok(())
}

fn main() {
    let res = parse_args().and_then(|cmd| match cmd {
        Command::Help => {
            println!("{USAGE}");
            Ok(())
        }
        Command::Play {
            rom,
            scale,
            cycles_per_call,
            baseline,
            verbose,
        } => cmd_play(&rom, scale, cycles_per_call, baseline, verbose),
        Command::Run {
            rom,
            frames,
            cycles_per_call,
            out_png,
            baseline,
            verbose,
        } => cmd_run(&rom, frames, cycles_per_call, out_png.as_deref(), baseline, verbose),
        Command::Dump {
            rom,
            out,
            frames,
            verbose,
        } => cmd_dump(&rom, &out, frames, verbose),
    });

    if let Err(err) = res {
        eprintln!("error: {err}\n\n{USAGE}");
        process::exit(1);
    }
}
