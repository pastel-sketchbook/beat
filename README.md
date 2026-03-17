# Beat

A real-time music visualiser built with [Bevy](https://bevyengine.org/).
Fractal mandala graphics react to audio loudness -- play a file, capture
system audio, or tap a BPM clock.

## Quick Start

```bash
# Option A: react to system audio (see "Live Capture" below)
task bundle && open Beat.app

# Option B: play a bundled track
cp ~/Music/song.ogg assets/music/track.ogg
cargo run --release

# Option C: just run from terminal
task build && task run
```

The mandala appears immediately. If no audio source is detected, it
falls back to a 120 BPM clock -- tap **T** to set your own tempo.

## How It Works

Eight transparent Julia-set fractal layers are rendered by a WGSL shader.
A `beat_intensity` uniform drives zoom, colour, rotation, and orbit
parameters. Three sources can feed that intensity, tried in priority order:

1. **Live capture** -- Real-time RMS energy from a loopback device via
   [cpal](https://crates.io/crates/cpal). Reacts to any audio playing on
   the system (Spotify, browser, mpv, ffmpeg, etc.). OFF by default --
   press **C** to toggle.
2. **File energy** -- Pre-computed RMS envelope from `assets/music/track.ogg`
   (60 fps windows, peak-normalised). Synced to Bevy's audio playback.
3. **BPM fallback** -- Exponential-decay pulse from a configurable BPM clock
   with tap-tempo support.

## Live Capture Setup

| Platform | Setup |
|----------|-------|
| **macOS** | `brew install blackhole-2ch`, reboot, then create a Multi-Output Device in Audio MIDI Setup (speakers + BlackHole). |
| **Linux** | Works out of the box -- PulseAudio/PipeWire monitor sources are visible as input devices. |
| **Windows** | Usually works via WASAPI loopback. Some drivers expose it as a standard input device. |

Beat auto-detects devices whose name contains `blackhole`, `loopback`, or
`monitor`. Only loopback devices are used -- the microphone is never
captured. All available input devices are logged at startup.

Press **C** to toggle capture on/off. A persistent indicator in the
bottom-left corner shows the current state:

| Indicator | Meaning |
|-----------|---------|
| `))) C` (bright cyan) | Capture ON |
| `)   C` (dim cyan) | Capture OFF, loopback device ready |
| `x   C` (very dim cyan) | No loopback device found |

If [Noto Emoji](https://fonts.google.com/noto/specimen/Noto+Emoji) is
installed, the indicator uses emoji glyphs (🔊 🔈 🔇) instead of ASCII.
Place the font at either location:

```
~/.config/beat/fonts/NotoEmoji-Regular.ttf   # works from any CWD
assets/fonts/NotoEmoji-Regular.ttf           # works when running from project dir
```

## Controls

| Key | Action | Visual impact |
|-----|--------|---------------|
| Space | Play / pause | Freezes all animation, rotation, colour cycling |
| T | Tap tempo | Sets BPM from tap intervals (fallback mode only) |
| Up / Down | Adjust BPM | Changes pulse frequency (fallback mode only) |
| Left / Right | Zoom out / in | Magnifies or widens fractal view; per-layer parallax |
| F / D | Increase / decrease folds | Changes kaleidoscope symmetry (4-32); most dramatic shape control |
| G / H | Increase / decrease trefoil | 3-fold clover distortion, beat-gated (0.0-1.0) |
| C | Toggle live capture | Enables/disables real-time system audio reactivity |
| Q | Quit | |

## Preferences

Control values are persisted to `~/.config/beat/prefs.toml` and restored
on next launch:

```toml
folds = 12.0
zoom = 1.0
trefoil = 0.0
bpm = 120.0
capture = false
```

Delete the file to reset to defaults.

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
task build    # fmt + build release with features
task run      # run the visualiser
task install  # build + copy binary to ~/bin, optional emoji font to ~/.config/beat/fonts
task bundle   # build macOS .app bundle with Dock icon
```

## macOS App Bundle

`task bundle` creates `Beat.app` with a mandala Dock icon:

```
Beat.app/
  Contents/
    Info.plist
    MacOS/beat
    Resources/beat.icns
```

Launch with `open Beat.app` or drag to `/Applications`.

## Project Structure

```
src/main.rs                 # Audio playback, capture, energy analysis, mandala layers
src/lib.rs                  # Shared helpers: window config, constants, quit system
assets/shaders/mandala.wgsl # WGSL fragment shader (Julia set + kaleidoscope + beat)
assets/icon/                # App icon source (PNG, iconset, icns) and Info.plist
assets/music/               # Place audio files here (ogg, mp3, wav, flac)
docs/rationale/             # Architecture decision records
```

## Tech Stack

- **Rust** (Edition 2024)
- **Bevy 0.18** -- ECS game engine, rendering, audio playback
- **cpal 0.15** -- Cross-platform audio input (live capture)
- **rodio 0.20** -- Audio decoding for file energy analysis
- **serde + toml** -- Preferences persistence

## License

MIT
