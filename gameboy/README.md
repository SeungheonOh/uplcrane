# uplcrane-gb

A Game Boy (DMG) emulator implemented entirely in pure **UPLC 1.1.0**, JIT-compiled to native machine code by `uplcrane`.

## Features

- **CPU**: Sharp LR35902 instruction set, interrupts (`VBlank`, `STAT`, `Timer`), `HALT`, `DAA`, OAM DMA (`0xFF46`).
- **Cartridges**: Unbanked 32 KiB ROMs and **MBC1** bank-switched ROMs (`0x2000..0x3FFF`).
- **Timer & PPU**: Live `DIV` (`0xFF04`), `TIMA`/`TMA`/`TAC` (`0xFF05..0xFF07`), live `STAT` (`0xFF41`) / `LY` (`0xFF44`) / `LYC` (`0xFF45`) coincidence & HBlank polling, per-scanline `SCX`/`SCY`/`LCDC`/`BGP` latching, BG + Window + 40 OAM sprites (10/line).
- **Interactive Mode & SDL2**: Exports `Constr 0 [init_state, step_fn, render_fn]` backed by double-buffered `RuntimeCtx` arena compaction so `--cycles-per-call N` can step the emulator interactively from 1 cycle/call up to full frames at **>200 FPS**.

## Usage

```bash
# Play any .gb ROM in an SDL2 window (requires libSDL2)
cargo run --offline --release -p uplcrane-gb -- play /path/to/rom.gb --scale 4

# Headless run & optional PNG render (-v/--verbose prints header, compile timings, regs)
cargo run --offline --release -p uplcrane-gb -- run /path/to/rom.gb --frames 60 --out frame.png -v

# Export formatted interactive or batch pure-UPLC 1.1.0 programs (`gameboy/examples/`)
cargo run --offline --release -p uplcrane-gb -- dump /path/to/rom.gb gameboy/examples/gameboy_interactive.uplc
cargo run --offline --release -p uplcrane-gb -- dump /path/to/rom.gb gameboy/examples/gameboy.uplc --frames 60
```

## SDL2 Controls

- **Arrows / WASD**: D-Pad
- **Z / Space**: A
- **X**: B
- **Enter**: Start
- **Tab / Left Shift**: Select
- **R**: Reset
- **Esc**: Quit

## How UPLC Is Invoked

### 1. Compile Once, Obtain `[init_state, step_fn, render_fn]`

`build_interactive_gameboy_uplc(rom)` in `gameboy/src/emulator.rs` generates a single pure **UPLC 1.1.0** program with the cartridge ROM embedded as a `ByteString` constant.

`GameBoySession::new(rom, baseline)` JIT-compiles that program once (Tier-2 Cranelift by default, or Tier-1 Baseline with `--baseline`), then evaluates its top-level term via `execute_val_in_ctx` to obtain a 3-field SOP constructor:

```text
root = Constr 0 [init_state, step_fn, render_fn]
```

- `init_state`: initial 14-field `State` value (`Constr 0 [...]`) with DMG post-boot registers (`PC=0x0100`, `SP=0xFFFE`, `A=0x01`, `F=0xB0`, `BC=0x0013`, `DE=0x00D8`, `HL=0x014D`, `rom_bank=1`).
- `step_fn`: compiled UPLC closure stored as a live `Val` handle inside `RuntimeCtx`.
- `render_fn`: compiled UPLC closure stored as a live `Val` handle inside `RuntimeCtx`.

### 2. Stepping the CPU (`step_fn`)

```text
step_fn : Constr 0 [state, joypad, max_cycles] -> next_state
```

On each host step (`GameBoySession::step(joypad, max_cycles)`), Rust packs 3 arguments into a heap `Constr 0` packet via `ctx_front.alloc_constr(0, &[state_val, encode_fixnum(joypad), encode_fixnum(max_cycles)])`:

| Arg | UPLC Type | Meaning |
| :--- | :--- | :--- |
| `0: state` | `Constr 0` (14 fields) | Current immutable DMG CPU + memory snapshot |
| `1: joypad` | `Integer` (`0..255`) | Active-high input bitmask sampled dynamically on `0xFF00` reads |
| `2: max_cycles` | `Integer` (`>= 1`) | T-cycle budget for this UPLC invocation (`target_cyc = total_cyc + max_cycles`) |

**Joypad bitmask (`joypad`)**:

| Bit | Mask | Button |
| :--- | :--- | :--- |
| `0` | `0x01` | Right |
| `1` | `0x02` | Left |
| `2` | `0x04` | Up |
| `3` | `0x08` | Down |
| `4` | `0x10` | A |
| `5` | `0x20` | B |
| `6` | `0x40` | Select |
| `7` | `0x80` | Start |

Inside UPLC, `step_fn` unpacks `state` and calls the Z-combinator loop `cpu_fn(jp, total_cyc + mc, a, f, b, c, d, e, h, l, sp, pc, ctrl, frame_cyc, total_cyc, mem)`. Each instruction (or 4-cycle `HALT` tick) advances `total_cyc` and `frame_cyc`, ticks the Timer / PPU / STAT / VBlank state in `hw_tick`, and tail-recurses until `total_cyc >= target_cyc`, returning the updated 14-field `State`.

`GameBoySession::step_frame(joypad, cycles_per_call)` loops `step(joypad, rem.min(cycles_per_call))` until `total_cycles` advances by `70,224` T-cycles (one 59.73 Hz DMG frame):
- `--cycles-per-call 70224` (default): **1 UPLC call per frame** (`cpu_fn` runs all 70,224 T-cycles internally in a native register loop).
- `--cycles-per-call 1`: **1 UPLC call per CPU instruction / 4-cycle `HALT` tick** (~15k–17k UPLC transitions per frame).

### 3. Rendering a Frame (`render_fn`)

```text
render_fn : State -> ByteString
```

Once per displayed frame, `GameBoySession::render_framebuffer()` invokes `render_fn(state_val)`. Inside UPLC, it reads `vram`, `oam`, `io`, and per-scanline latched `line_regs`, renders all `160 × 144` pixels (Background + Window + up to 10 OAM sprites/scanline), and returns a **5,760-byte `ByteString`** packed 2bpp (4 pixels/byte MSB-first, shade `0..3` per pixel). The SDL2 host converts those 2-bit shades to RGB24 for display.

### 4. Immutable UPLC Value Layouts (`State` and `Mem`)

**`State` (`Constr 0`, 14 fields)**:

| Index | Field | Encoding |
| :--- | :--- | :--- |
| `0..7` | `a, f, b, c, d, e, h, l` | `Integer` (`0..255`) |
| `8, 9` | `sp, pc` | `Integer` (`0..65535`) |
| `10` | `ctrl` | `Integer`: bit 0 = `HALT`, bit 1 = `IME`, bit 2 = `EI` delay |
| `11` | `frame_cyc` | `Integer` (`0..70223`) |
| `12` | `total_cyc` | `Integer` cumulative T-cycles |
| `13` | `mem` | `Constr 0` (`Mem`, 7 fields) |

**`Mem` (`Constr 0`, 7 fields)**:

| Index | Field | Representation |
| :--- | :--- | :--- |
| `0` | `vram` | `T2048` 4/8-way tree of packed 4-byte integers (8 KiB `0x8000..0x9FFF`) |
| `1` | `wram` | `T2048` tree (8 KiB `0xC000..0xDFFF`, mirrored at `0xE000..0xFDFF`) |
| `2` | `oam` | `T64` tree of 64 4-byte integers (256 B `0xFE00..0xFE9F`) |
| `3` | `io` | `T64` tree (256 B `0xFF00..0xFFFF`: IO ports, HRAM, `IE`) |
| `4` | `serial` | `ByteString` capturing bytes written via `0xFF01`/`0xFF02` |
| `5` | `hw_cfg` | Packed `Integer`: `rom_bank + tac * 256` |
| `6` | `line_regs` | `T256` tree (`144` words): per-scanline `scx + scy*256 + lcdc*65536 + bgp*16_777_216` |

### 5. Host ↔ JIT Call Path & Double-Buffered Arena Compaction

- **Call trampoline**: Host calls closures via `call_closure_in_ctx(&mut ctx, func_val, arg_val)`. Because Tier-2 Cranelift compiles functions with `CallConv::Tail`, `CompiledProgram::call_closure_in_ctx` enters via a JIT-compiled C-ABI trampoline (`compile_apply_trampoline` in `src/jit.rs`).
- **Bounded memory**: UPLC values are immutable and allocated in a bump arena (`RuntimeCtx`). `GameBoySession` keeps two contexts (`ctx_front` and `ctx_back`). Whenever `ctx_front` exceeds **32 MiB**, `compact()` deep-copies the 4 live roots (`init_state`, `state`, `step_fn`, `render_fn`) into `ctx_back` via DAG-preserving memoization (`RuntimeCtx::clone_val_into`) and swaps buffers, keeping memory bounded even across millions of per-cycle calls.
