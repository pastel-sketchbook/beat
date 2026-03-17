# 0002 — Onset Detection for Beat-Reactive Visuals

## Context

Beat v0.2 drives mandala visuals from raw RMS energy — the overall loudness
of the audio signal each frame. This works passably for electronic music
with sharp transients, but falls apart for genres with sustained energy:

- **Classic rock** (Hotel California, Led Zeppelin): guitars, vocals, and
  drums produce a near-constant wall of RMS energy. Individual drum hits
  and guitar accents are buried in the overall loudness. The mandala glows
  peacefully instead of pulsing to the beat.
- **Cello / orchestral**: long bowed notes sustain high RMS for seconds.
  Bowing attacks and dynamic swells — the musical "beats" — are invisible
  to a raw energy meter.

The root cause: **RMS measures loudness, not onsets**. A passage at steady
fortissimo has high RMS but zero beats. The visualiser needs to detect
*changes* in energy, not absolute energy.

## Decision

Replace raw RMS as the beat-intensity signal with **onset detection via
adaptive thresholding**:

1. Maintain a running average of recent energy using an exponential moving
   average (EMA).
2. On each frame, compare the instantaneous energy to the running average.
3. When energy spikes above the average, fire a beat proportional to the
   spike magnitude.
4. Apply the existing exponential decay for smooth falloff after the beat.

This is a standard technique in music information retrieval (MIR), known
variously as "spectral flux onset detection" (when applied to spectra) or
"energy onset detection" (when applied to RMS). Our variant uses the
simplest form — time-domain energy with an adaptive threshold — which is
sufficient for driving visuals without the latency of FFT.

## Algorithm

```
energy = raw_rms * profile.rms_gain()              // scale to 0.0–1.0
alpha  = profile.energy_avg_rate() * dt             // EMA smoothing factor
avg    = avg * (1 - alpha) + energy * alpha         // exponential moving average
onset  = max(0, (energy / avg) - 1.0) * profile.onset_sensitivity()
target = clamp(onset, 0.0, 1.0)

if target > intensity:
    intensity = target                              // instant attack
else:
    intensity *= exp(-profile.beat_decay_rate() * dt) // exponential release
```

### Audio Profiles

Rather than hardcoding onset parameters, Beat v0.3 introduces `AudioProfile`
— a set of four tuning presets selectable via the **P** key. Each profile
adjusts the four onset detection parameters to match the energy
characteristics of different content types.

| Profile | Gain | EMA Rate | Sensitivity | Decay | Rationale |
|---------|------|----------|-------------|-------|-----------|
| Default | 3.0 | 3.0 (~0.33s) | 2.0 | 16.0 | Balanced for most music |
| Rock | 3.0 | 2.0 (~0.5s) | 2.5 | 20.0 | Slow avg so sustained guitar becomes baseline; high sensitivity catches drums; punchy decay |
| Classical | 2.5 | 1.5 (~0.67s) | 3.0 | 12.0 | Very slow avg, highest sensitivity for subtle bowing attacks; graceful decay matches flowing music |
| News | 4.0 | 5.0 (~0.2s) | 1.5 | 24.0 | High gain for quiet speech; fast avg adapts to speech/silence; low sensitivity (no huge spikes); crispest decay |

Profiles are **not persisted** — the app always starts in Default mode.
Switching profiles resets `avg_energy` to 0.0 so the EMA recalibrates
immediately to the new smoothing rate.

### Parameters

| Parameter | Method | Effect |
|-----------|--------|--------|
| `rms_gain` | `profile.rms_gain()` | Maps typical RMS (0.05–0.3) to a useful 0.0–1.0 range |
| `energy_avg_rate` | `profile.energy_avg_rate()` | EMA time constant — higher adapts faster to volume changes |
| `onset_sensitivity` | `profile.onset_sensitivity()` | Multiplier on the onset ratio — how much above average triggers a full beat |
| `beat_decay_rate` | `profile.beat_decay_rate()` | Exponential release rate — higher = punchier, faster falloff |

### Why these values

- **EMA rate (energy_avg_rate)**: Too slow (0.01) → the average barely
  moves, so everything looks like a beat. Too fast (0.2) → the average
  tracks the music so closely that nothing stands out. The Default rate of
  3.0 (~0.33s time constant) lets the average represent "recent passage
  loudness" without chasing individual transients. Rock uses 2.0 (slower)
  so sustained guitar settles into the baseline; Classical uses 1.5 (slowest)
  to catch bowing attacks against long notes.

- **Sensitivity (onset_sensitivity)**: The ratio `energy / avg` is 1.0 when
  energy equals the running average (no onset). A 50% spike (`ratio = 1.5`)
  should be a strong visual pulse. Default sensitivity of 2.0 maps a 50%
  rise to full intensity: `(1.5 - 1.0) * 2.0 = 1.0`. Classical uses 3.0
  (highest) because bowing attacks are subtle; News uses 1.5 (lowest) because
  speech doesn't have huge transient spikes.

- **Decay (beat_decay_rate)**: At 16.0 (Default), intensity drops to 10% in
  ~150ms. This is fast enough that consecutive beats at 120 BPM (500ms
  apart) are fully separated, yet slow enough to avoid a strobe effect.
  Rock uses 20.0 (punchier, each hit is distinct), Classical uses 12.0
  (graceful, pulses linger), News uses 24.0 (crispest, syllable onset
  with quick return to calm).

## Worked examples

### Classic rock (Hotel California — guitar solo, Rock profile)

Using Rock profile: gain=3.0, avg_rate=2.0, sensitivity=2.5, decay=20.0

```
Frame   RMS    Energy(×3)   Avg    Ratio   Onset(×2.5) Visual
  1     0.18   0.54         0.50   1.08    0.20        subtle movement
  2     0.20   0.60         0.50   1.20    0.50        mild pulse
  3     0.28   0.84         0.51   1.65    1.00        FULL BEAT (snare)
  4     0.19   0.57         0.52   1.10    0.24        decaying (fast: decay=20)
  5     0.18   0.54         0.52   1.04    0.10        calm
```

The slow EMA (rate=2.0) keeps the average stable so sustained guitar
(0.54) becomes the baseline. Only the snare hit (0.84) spikes above it.
The high sensitivity (2.5) amplifies the spike, and the punchy decay (20.0)
ensures each hit is distinct.

### Cello — slow movement (Classical profile)

Using Classical profile: gain=2.5, avg_rate=1.5, sensitivity=3.0, decay=12.0

```
Frame   RMS    Energy(×2.5) Avg    Ratio   Onset(×3.0) Visual
  1     0.10   0.25         0.20   1.25    0.75        gentle pulse
  2     0.10   0.25         0.21   1.19    0.57        sustained bow
  3     0.10   0.25         0.22   1.14    0.41        avg catching up
  4     0.15   0.38         0.22   1.73    1.00        NEW BOW ATTACK
  5     0.14   0.35         0.23   1.52    1.00        still strong
  6     0.13   0.33         0.23   1.43    1.00        graceful fade (decay=12)
```

The very slow EMA (rate=1.5) means the average barely moves during a
sustained note. When a new bowing attack arrives at frame 4, the highest
sensitivity (3.0) amplifies the ratio into a strong visual beat. The
graceful decay (12.0) lets the pulse linger to match flowing music.

## Scope

Onset detection applies to both intensity source modes that use audio:

1. **Live capture** — real-time RMS from loopback device
2. **File energy** — pre-computed RMS envelope from decoded audio

The **BPM fallback** mode (no audio) is unaffected — it already generates
clean beat pulses from a clock.

## Implementation

- Add `avg_energy: f32` to `BeatState` (initialised to 0.0).
- Add `AudioProfile` enum as a Bevy `Resource` with `Default`, `Rock`,
  `Classical`, and `News` variants. Each variant provides four tuning
  methods: `rms_gain()`, `energy_avg_rate()`, `onset_sensitivity()`,
  `beat_decay_rate()`.
- Replace the raw-RMS-to-intensity mapping in `update_beat` (both live
  capture and energy envelope paths) with the onset algorithm above,
  reading parameters from `Res<AudioProfile>`.
- Wire **P** key in `input.rs` to cycle profiles and reset `avg_energy`
  so the EMA recalibrates immediately.
- Profile indicator in the bottom-right corner (emoji + name).
- Profiles are **not persisted** — always starts in Default.
- No new dependencies.

## Alternatives considered

| Alternative | Why rejected |
|-------------|-------------|
| FFT-based spectral flux | More accurate but adds latency (needs a window of samples), complexity (FFT crate), and CPU cost. Overkill for driving visuals. |
| Band-pass filtering (isolate kick drum) | Effective for electronic/rock but poor for cello/strings where beats live in the mid-range. Genre-dependent = bad default. |
| Fixed gain tuning | Tried in v0.2 (gain 4.0→3.0, decay 8.0→16.0). Improved slightly but fundamentally cannot distinguish beats from sustained energy. |
| Peak-tracking auto-gain | Normalises volume but still uses absolute energy, not onsets. A loud sustained passage still saturates. |

## Consequences

- The mandala now reacts to musical onsets (drum hits, bow attacks, guitar
  accents) rather than overall loudness. This is correct behaviour for a
  "beat-reactive" visualiser.
- Sustained loud passages produce a calm mandala (correct — no beats are
  happening). Users accustomed to the always-glowing v0.2 behaviour may
  initially perceive this as "less reactive" until the next beat hits.
- The adaptive threshold auto-calibrates to any volume level and genre.
  No per-song tuning required for the Default profile.
- Audio profiles let users optimise for specific content types (Rock,
  Classical, News) without modifying code. The P key cycles through them
  with immediate visual feedback.
- The EMA adds one multiply-add per frame — negligible CPU cost.
- Profile parameters are co-located in the `AudioProfile` enum methods,
  making it easy to add new profiles or adjust existing ones.
