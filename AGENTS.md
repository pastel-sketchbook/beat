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

Beat intensity drives the mandala visuals. Three modes are tried in order:

1. **Live capture** — If a loopback input device is found (e.g. BlackHole on
   macOS), real-time RMS energy is captured via `cpal` and drives beat
   intensity directly. This reacts to any audio playing on the system.
2. **File energy** — If `assets/music/track.ogg` exists, it is decoded at
   startup and a per-frame RMS energy envelope is pre-computed (60 fps
   windows, normalized by peak). During playback the envelope drives
   `beat_intensity` with instant attack and exponential release smoothing.
3. **BPM fallback** — If neither of the above is available, a BPM clock
   (tap-tempo or manual Up/Down) drives beat intensity via exponential
   decay from beat onset.

Beat intensity modulates mandala parameters:
- Zoom pulses outward on each beat
- Colors shift and brighten
- Rotation speed kicks briefly
- Julia parameter orbit widens

Eight transparent fractal layers composite for depth.

### Live capture setup (macOS)

macOS does not expose system audio as a capturable device. Install
[BlackHole](https://github.com/ExistentialAudio/BlackHole) (free, open
source), then create a Multi-Output Device in Audio MIDI Setup that sends
audio to both your speakers and BlackHole. Beat auto-detects devices whose
name contains "blackhole", "loopback", or "monitor".

## Commit Conventions

- `feat:` new feature
- `fix:` bug fix
- `refactor:` code improvement
- `chore:` tooling/config

## Git Push Policy

**Do not push without explicit human approval.**
