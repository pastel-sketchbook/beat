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
VERSION                     # Single source of truth for semver version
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
| G / H        | Increase / decrease trefoil   |
| C            | Toggle live audio capture      |
| P            | Cycle audio profile (Default/Rock/Classical/News) |
| Q            | Quit                          |

## Commands

```bash
cargo build --release
task build              # Format + build release with features
task run                # Run the visualiser
task version:patch      # Bump patch (0.1.0 -> 0.1.1)
task version:minor      # Bump minor (0.1.0 -> 0.2.0)
task version:major      # Bump major (0.1.0 -> 1.0.0)
task version:tag        # Create git tag v{version}
```

## Feature Flags

| Feature | Description |
|---------|-------------|
| `window-offset` | Offset window position for development |
| `transparent` | Semi-transparent window background |

## How It Works

Beat intensity drives the mandala visuals. Three modes are tried in order:

1. **Live capture** — If a loopback input device is found (e.g. BlackHole on
   macOS), real-time RMS energy is captured via `cpal`. Because OS audio
   callbacks deliver very short buffers (~64–128 samples), the raw RMS is
   pre-smoothed with a fast EMA (~30 Hz cutoff, stored in
   `BeatState::capture_smooth`) before being fed to onset detection. This
   filters waveform-frequency jitter while preserving transient attacks.
2. **File energy** — If `assets/music/track.ogg` exists, it is decoded at
   startup and a per-frame RMS energy envelope is pre-computed (60 fps
   windows, normalized by peak). The active audio profile's `rms_gain` is
   applied so profile tuning affects file playback the same way it affects
   live capture. A loop-wrap detector re-anchors the playback tracker
   whenever the envelope frame jumps backwards, preventing drift from
   accumulating across repeated loops.
3. **BPM fallback** — If neither of the above is available, a BPM clock
   (tap-tempo or manual Up/Down) drives beat intensity via exponential
   decay from beat onset.

### Onset detection

Both live capture and file energy feed into `onset_target()`, an EMA-based
onset detector. It compares instantaneous energy against a running average
and returns a value proportional to how much energy *exceeds* the average —
reacting to changes in loudness, not absolute level. An epsilon-stabilised
divisor (`avg + 0.001`) replaces a hard threshold gate so the transition
from silence to sound is smooth rather than discontinuous. Attack is
instant (intensity jumps to the onset target); release is exponential decay
at the profile's `beat_decay_rate`.

### Audio profiles

Four profiles (`AudioProfile`) tune the onset detector for different
content types. Each profile controls four parameters:

| Parameter          | Default | Rock | Classical | News | Rationale |
|--------------------|---------|------|-----------|------|-----------|
| `rms_gain`         | 3.0     | 3.0  | 2.5       | 4.0  | Maps typical RMS levels into 0–1; classical is quieter, news is sparse |
| `energy_avg_rate`  | 3.0     | 2.0  | 1.5       | 5.0  | EMA speed — slow for sustained instruments, fast for speech gaps |
| `onset_sensitivity`| 2.0     | 2.5  | 3.0       | 1.5  | Threshold multiplier — high for subtle attacks, low for speech |
| `beat_decay_rate`  | 16.0    | 20.0 | 12.0      | 18.0 | Exponential falloff — punchy for drums, graceful for strings |

Switching profiles preserves the current `avg_energy` so the EMA
recalibrates naturally at the new rate without a false onset spike.

Beat intensity modulates mandala parameters:
- Zoom pulses outward on each beat
- Colors shift and brighten
- Rotation speed kicks briefly
- Julia parameter orbit widens
- Trefoil lobes swell on beat (when trefoil > 0)

Eight transparent fractal layers composite for depth.

### Trefoil modulation

Trefoil adds a 3-fold symmetric (`cos(3*theta)`) radial distortion before
the kaleidoscope fold, warping the UV space into a clover-like shape. The
strength is adjustable from 0.0 (off) to 1.0 via G/H keys in steps of 0.1.
When trefoil > 0, the effective strength is `trefoil * beat_intensity` so
the clover shape kicks in on each detected beat and fades with the
exponential release -- no manual timing required. A slow phase rotation
keeps the pattern evolving between pulses.

### Facade pattern

All parameter mutations (folds, zoom, trefoil, BPM, tap-tempo, animation
toggle) and per-layer material updates flow through `MandalaFacade`. This
provides a single, simplified interface that encapsulates bounds-checking,
logging, and the mapping from config/beat/presets to GPU uniforms.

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
