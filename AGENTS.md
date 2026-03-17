# Beat — Music Visualiser

A Bevy-based music player that displays beat-reactive mandala graphics.
Place an audio file at `assets/music/track.ogg` and the fractal mandala
pulses to the configured BPM.

## Tech Stack

- **Rust** (Edition 2024)
- **Bevy 0.18** — Data-driven game engine with audio support

## Project Structure

```
src/main.rs                 # Main binary: audio playback + mandala visualiser
src/lib.rs                  # Shared helpers: window, constants, quit system
assets/shaders/mandala.wgsl # WGSL fragment shader (Julia + kaleidoscope + beat)
assets/music/               # Place audio files here (ogg, mp3, wav, flac)
```

## Usage

```bash
# Place your music file at assets/music/track.ogg

# Build and run
task build && task run

# Or directly
cargo run --release --features window-offset,transparent
```

## Controls

| Key          | Action                        |
|--------------|-------------------------------|
| Space        | Play / pause music            |
| T            | Tap tempo (detect BPM)        |
| Up / Down    | Increase / decrease BPM       |
| Left / Right | Zoom in / out                 |
| F / D        | Increase / decrease folds     |
| Q            | Quit                          |

## Commands

```bash
cargo build --release
task build              # Format + build release with features
task run                # Run the visualiser
```

## Feature Flags

| Feature | Description |
|---------|-------------|
| `window-offset` | Offset window position for development |
| `transparent` | Semi-transparent window background |

## How It Works

1. Audio plays via Bevy's built-in audio system
2. Beat timing is driven by configurable BPM (tap-tempo or manual)
3. Beat intensity (exponential decay) modulates mandala parameters:
   - Zoom pulses outward on each beat
   - Colors shift and brighten
   - Rotation speed kicks briefly
   - Julia parameter orbit widens
4. Eight transparent fractal layers composite for depth

## Commit Conventions

- `feat:` new feature
- `fix:` bug fix
- `refactor:` code improvement
- `chore:` tooling/config

## Git Push Policy

**Do not push without explicit human approval.**
