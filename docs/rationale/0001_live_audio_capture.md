# 0001 — Live Audio Capture via cpal

## Context

Beat's mandala visuals need a beat-intensity signal. The original design
pre-computed an RMS energy envelope from a bundled audio file
(`assets/music/track.ogg`), with a BPM tap-tempo clock as fallback. This
meant the visualiser could only react to its own audio — it had no way to
respond to music playing in Spotify, a browser, or any other application.

## Decision

Add a third (highest-priority) intensity source: **real-time audio capture**
from a system input device using `cpal` (already a transitive dependency of
`rodio`). The three modes are tried in order:

1. **Live capture** — loopback input device detected, toggled on with `C`
2. **File energy** — `track.ogg` present and decoded
3. **BPM fallback** — manual / tap-tempo clock

## Why cpal

- Already in the dependency tree (rodio 0.20 depends on cpal 0.15).
- Cross-platform: works on macOS (CoreAudio), Linux (ALSA/PulseAudio),
  Windows (WASAPI).
- Minimal API surface — `build_input_stream` + an atomic is all we need.

## Platform constraints

| Platform | Loopback support |
|----------|-----------------|
| macOS    | Requires a virtual device (BlackHole or Loopback). macOS does not expose system output as a capturable source. |
| Linux    | PulseAudio/PipeWire monitor sources appear as regular input devices — works out of the box. |
| Windows  | WASAPI has a native loopback mode, though cpal may surface it as a standard input device depending on driver. |

On macOS, the user installs [BlackHole](https://github.com/ExistentialAudio/BlackHole)
and creates a Multi-Output Device in Audio MIDI Setup (speakers + BlackHole).
Beat auto-detects devices whose name contains `blackhole`, `loopback`, or
`monitor`.

## Controls and visual impact

Each keyboard shortcut modifies a parameter that flows through the
`MandalaFacade` into the GPU uniform struct (`MandalaParams`) and ultimately
shapes what the WGSL fragment shader draws. The pipeline is:

```
Key press -> MandalaFacade (bounds check) -> MandalaParams uniform -> WGSL shader
```

### Space — play / pause

Toggles `MandalaConfig.animating`. When paused, `AnimationTime.elapsed`
stops accumulating, which freezes every time-dependent effect: layer
rotation, Julia orbit animation, colour cycling, trefoil phase rotation,
and the orbiting 3D light. Audio playback also pauses. The mandala becomes
a still image.

### T / Up / Down — BPM control

Only affects the **BPM fallback mode** (no audio file, no live capture).
`BeatState.bpm` sets the period of an exponential decay pulse:
`intensity = exp(-phase * 6.0)`. Higher BPM = more frequent pulses.
This intensity drives all beat-reactive effects below. In live capture or
file energy modes, these keys have no visual impact since `beat_intensity`
comes from actual audio RMS instead.

### Left / Right — zoom

Adjusts `MandalaConfig.zoom` (range 0.2–5.0). The shader divides UV
coordinates by `effective_zoom()`:

```wgsl
zoom * (1.0 + beat_intensity * 0.15)
```

- **Right (zoom in)**: larger zoom value = UV coordinates shrink = the
  fractal appears to magnify, revealing finer boundary detail.
- **Left (zoom out)**: smaller zoom = wider view, more of the overall
  fractal structure visible.

Each of the 8 layers has a `zoom_offset` (-0.20 to +0.20) so zooming
shifts all layers while preserving their relative parallax depth.

### F / D — fold symmetry

Adjusts `MandalaConfig.folds` (range 4–32, integer steps). The
`kaleidoscope()` function folds UV space into `TAU / folds` angular
sectors with mirror reflection:

- **F (increase)**: more fold lines = higher rotational symmetry. At 32
  folds the mandala resembles a fine crystalline snowflake.
- **D (decrease)**: fewer folds = larger sectors = coarser, bolder
  geometry. At 4 folds the shape becomes a broad diamond/cross.

Fold count is the single most dramatic shape control — it completely
changes the character of the mandala.

### G / H — trefoil modulation

Adjusts `MandalaConfig.trefoil` (range 0.0–1.0, steps of 0.1). The GPU
receives `trefoil * beat_intensity`, so the distortion only appears on
beats and fades with the exponential release.

The `trefoil_modulate()` function warps radial distance before the
kaleidoscope fold:

```wgsl
modulation = 1.0 + strength * 0.3 * cos(3.0 * theta + time * 0.3)
```

- **G (increase)**: stronger 3-fold clover-like warping. The mandala
  bulges outward in three lobes on each beat, creating organic breathing.
- **H (decrease)**: weaker or no warping. At 0.0 the mandala is purely
  geometric.

The slow `time * 0.3` phase rotation keeps the trefoil orientation
drifting between beats so the pattern never looks static.

### C — toggle live capture

Toggles `LiveAudioCapture.enabled`. When ON, real-time RMS energy from the
loopback device is processed through onset detection (see
[0002_onset_detection.md](0002_onset_detection.md)) with parameters from
the current `AudioProfile`. This is the highest-priority intensity source —
it overrides both file energy and BPM fallback.

`beat_intensity` (0.0–1.0) modulates five things simultaneously in the
shader:

| Effect | Shader code | Visual result |
|--------|-------------|---------------|
| Zoom pulse | `zoom * (1.0 + beat * 0.15)` | Fractal expands outward on beat |
| Rotation kick | `rotation + beat * 0.05` | Brief rotational jolt on beat |
| Julia orbit | `orbit_radius = 0.03 + beat * 0.02` | Parameter space widens, fractal shape shifts |
| Colour shift | `hue_offset + beat * 2.0` | Palette cycles rapidly on beat |
| Brightness boost | `rgb * (1.0 + beat * 0.8)` | Flash brighter on transients |

Plus a subtle additive white centre flash (`smoothstep` radial falloff)
and trefoil lobe swelling when trefoil > 0.

### Q — quit

Exits the application. No visual effect.

### P — cycle audio profile

Cycles `AudioProfile` through Default → Rock → Classical → News → Default.
See [0002_onset_detection.md](0002_onset_detection.md) for the parameter
table. Resets `BeatState.avg_energy` to 0.0 on each switch so the EMA
recalibrates immediately. The current profile is shown in the bottom-right
corner with an emoji icon. Profiles are not persisted.

## Design details

### Atomic energy sharing

The cpal audio callback runs on a dedicated real-time thread. Sharing data
with Bevy's main thread uses a lock-free `Arc<AtomicU32>` (f32 bits stored
via `to_bits` / `from_bits`). No mutex, no allocation in the hot path.

### Stream lifetime (`mem::forget`)

`cpal::Stream` is intentionally `!Send + !Sync` (it wraps platform-specific
handles). Bevy resources require `Send + Sync`. Rather than fighting the type
system with unsafe trait impls, we call `std::mem::forget(stream)` after
`play()`. The stream's OS resources live for the process lifetime — acceptable
since the visualiser runs until quit.

### RMS gain scaling

Raw RMS from typical music at normal volume is in the 0.05–0.3 range. A
fixed 3x gain (`(raw * 3.0).clamp(0.0, 1.0)`) maps this to a usable
range. This scaled energy is then fed into onset detection (see
[0002_onset_detection.md](0002_onset_detection.md)) rather than used
directly as beat intensity.

### Device selection heuristic

`find_loopback_device` iterates all input devices and picks the first whose
name (lowercased) contains `blackhole`, `loopback`, or `monitor`. If no
loopback device is found, live capture is unavailable — the app **never**
falls back to the microphone. All available device names are logged at
startup for discoverability.

### Capture toggle (C key)

Live capture is **OFF by default**, even when a loopback device is detected.
The audio stream starts at launch (negligible CPU cost) so there is no
latency when the user enables capture, but it does not drive beat intensity
until explicitly toggled on with the `C` key. This avoids surprising
behaviour when BlackHole is installed but the user is not routing audio
through it.

A persistent status indicator in the bottom-left corner shows the current
state using ASCII art in cyan:

| State | Indicator |
|-------|-----------|
| Capture ON | `))) C` (bright) |
| Capture OFF (loopback ready) | `)   C` (dim) |
| No loopback device | `x   C` (very dim) |

### macOS .app bundle

Running via `cargo run` shows a generic terminal icon in the Dock. To
display a proper app icon, `task bundle` creates a `Beat.app` bundle:

```
Beat.app/
  Contents/
    Info.plist
    MacOS/beat          (release binary)
    Resources/beat.icns (mandala icon)
```

The icon is generated from `assets/icon/beat_1024.png` (mandala-style
design: cyan radial gradient, concentric circles, Star of David geometry)
and converted to `.icns` via `iconutil`. Launch with `open Beat.app`.

## Alternatives considered

| Alternative | Why rejected |
|-------------|-------------|
| macOS ScreenCaptureKit | Requires Objective-C bindings, user permission prompts, macOS 13+ only. Disproportionate complexity. |
| Store `cpal::Stream` in a `NonSend` Bevy resource | Forces the system onto the main thread. `mem::forget` is simpler and has no scheduling constraint. |
| Shared `Mutex<f32>` instead of atomic | Unnecessary contention; the audio callback should never block. |
| Auto-gain with decaying peak | Adds complexity. Fixed gain is good enough for v1; easy to revisit. |

## Consequences

- Users on macOS must install BlackHole (or similar) for live capture.
  Without it, Beat falls back to file energy or BPM mode gracefully.
- Live capture is OFF by default — the user must press `C` to enable it.
  This is intentional: the loopback stream is always ready but silent until
  the user opts in.
- The leaked `cpal::Stream` is never cleaned up. This is fine — the OS
  reclaims everything on process exit.
- Adding `cpal = "0.15"` as a direct dependency reuses the existing
  version from rodio, adding zero new crate downloads.
- `task bundle` produces a `Beat.app` with a Dock icon. The bundle is a
  build artifact (gitignored) and must be rebuilt after code changes.
