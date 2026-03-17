# Beat — Music Visualiser

A Bevy-based music player that displays beat-reactive mandala graphics.
Place an audio file at `assets/music/track.ogg` and the fractal mandala
reacts to the audio's loudness in real time. If no audio file is found,
a BPM clock drives the pulse instead (tap T or use Up/Down).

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
2. At startup, the audio file is decoded and a per-frame RMS energy envelope
   is pre-computed (60 fps windows, normalized by peak)
3. During playback, the energy envelope drives `beat_intensity` with
   instant attack and exponential release smoothing
4. If no audio file is present, a BPM clock (tap-tempo or manual) drives
   beat intensity via exponential decay from beat onset
5. Beat intensity modulates mandala parameters:
   - Zoom pulses outward on each beat
   - Colors shift and brighten
   - Rotation speed kicks briefly
   - Julia parameter orbit widens
6. Eight transparent fractal layers composite for depth

## Commit Conventions

- `feat:` new feature
- `fix:` bug fix
- `refactor:` code improvement
- `chore:` tooling/config

## Git Push Policy

**Do not push without explicit human approval.**
