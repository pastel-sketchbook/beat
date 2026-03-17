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

1. **Live capture** — loopback input device detected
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
fixed 4x gain (`(raw * 4.0).clamp(0.0, 1.0)`) maps this to a visually
useful 0.0–1.0 range. A future improvement could track a running peak for
automatic gain normalisation.

### Device selection heuristic

`find_loopback_device` iterates all input devices and picks the first whose
name (lowercased) contains `blackhole`, `loopback`, or `monitor`. If none
matches, the default input device is used. All available device names are
logged at startup for discoverability.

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
- The leaked `cpal::Stream` is never cleaned up. This is fine — the OS
  reclaims everything on process exit.
- Adding `cpal = "0.15"` as a direct dependency reuses the existing
  version from rodio, adding zero new crate downloads.
