# Beat

A real-time music visualiser built with [Bevy](https://bevyengine.org/).
Fractal mandala graphics react to audio loudness -- play a file, capture
system audio, or tap a BPM clock.

## Quick Start

```bash
# Option A: react to system audio (see "Live Capture" below)
cargo run --release

# Option B: play a bundled track
cp ~/Music/song.ogg assets/music/track.ogg
cargo run --release
```

The mandala appears immediately. If no audio source is detected, it
falls back to a 120 BPM clock -- tap **T** to set your own tempo.

## How It Works

Eight transparent Julia-set fractal layers are rendered by a WGSL shader.
A `beat_intensity` uniform drives zoom, colour, rotation, and orbit
parameters. Three sources can feed that intensity, tried in priority order:

1. **Live capture** -- Real-time RMS energy from a system input device via
   [cpal](https://crates.io/crates/cpal). Reacts to any audio playing on
   the system (Spotify, browser, DAW, etc.).
2. **File energy** -- Pre-computed RMS envelope from `assets/music/track.ogg`
   (60 fps windows, peak-normalised). Synced to Bevy's audio playback.
3. **BPM fallback** -- Exponential-decay pulse from a configurable BPM clock
   with tap-tempo support.

## Live Capture Setup

| Platform | Setup |
|----------|-------|
| **macOS** | Install [BlackHole](https://github.com/ExistentialAudio/BlackHole) (free). Create a Multi-Output Device in Audio MIDI Setup that sends audio to both your speakers and BlackHole. |
| **Linux** | Works out of the box -- PulseAudio/PipeWire monitor sources are visible as input devices. |
| **Windows** | Usually works via WASAPI loopback. Some drivers expose it as a standard input device. |

Beat auto-detects devices whose name contains `blackhole`, `loopback`, or
`monitor`. All available input devices are logged at startup.

## Controls

| Key | Action |
|-----|--------|
| Space | Play / pause music |
| T | Tap tempo (BPM fallback mode) |
| Up / Down | Adjust BPM manually |
| Left / Right | Zoom in / out |
| F / D | Increase / decrease fold symmetry |
| Q | Quit |

## Building

```bash
cargo build --release

# With development features
cargo build --release --features window-offset,transparent
```

| Feature | Description |
|---------|-------------|
| `window-offset` | Offset window position for multi-monitor development |
| `transparent` | Semi-transparent window background |

If you have [Task](https://taskfile.dev/) installed:

```bash
task build   # fmt + clippy + build release with features
task run     # run the visualiser
```

## Project Structure

```
src/main.rs                 # Audio playback, capture, energy analysis, mandala layers
src/lib.rs                  # Shared helpers: window config, constants, quit system
assets/shaders/mandala.wgsl # WGSL fragment shader (Julia set + kaleidoscope + beat)
assets/music/               # Place audio files here (ogg, mp3, wav, flac)
docs/rationale/             # Architecture decision records
```

## Tech Stack

- **Rust** (Edition 2024)
- **Bevy 0.18** -- ECS game engine, rendering, audio playback
- **cpal 0.15** -- Cross-platform audio input (live capture)
- **rodio 0.20** -- Audio decoding for file energy analysis

## License

This is a personal study project.
