//! Audio analysis and live capture.
//!
//! - `compute_energy_envelope` decodes an audio file and builds a per-frame
//!   RMS energy lookup table.
//! - `setup_live_capture` opens a real-time loopback input stream via cpal.
//! - `track_playback_start` detects when Bevy's AudioSink starts playing.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::Source;

use crate::prefs::Prefs;
use crate::*;

#[derive(Message)]
pub struct PlayNextTrack;

#[derive(Resource, Default)]
pub struct Playlist {
    pub paths: Vec<std::path::PathBuf>,
    pub current_index: usize,
}

impl Playlist {
    pub fn scan(dir: &str) -> Self {
        let mut paths = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension() {
                    let ext = ext.to_string_lossy().to_lowercase();
                    if ["ogg", "mp3", "wav", "flac"].contains(&ext.as_str()) {
                        paths.push(path);
                    }
                }
            }
        }
        paths.sort();
        Self {
            paths,
            current_index: 0,
        }
    }

    pub fn current(&self) -> Option<&std::path::PathBuf> {
        self.paths.get(self.current_index)
    }

    pub fn next(&mut self) {
        if !self.paths.is_empty() {
            self.current_index = (self.current_index + 1) % self.paths.len();
        }
    }
}

// --- Resources ---------------------------------------------------------------

/// Pre-computed RMS energy envelope from the audio file.
/// Used to drive beat intensity from actual audio loudness.
#[derive(Resource)]
pub struct EnergyEnvelope {
    /// Per-frame RMS energy values.
    pub values: Vec<f32>,
    /// Frames per second of the envelope.
    pub fps: f32,
    /// Peak energy for normalisation.
    pub peak: f32,
}

/// Tracks playback position for syncing visuals to audio.
#[derive(Resource, Default)]
pub struct PlaybackTracker {
    /// Wall-clock time when playback last started/resumed.
    pub start_time: f32,
    /// Accumulated playback time from previous play segments.
    pub accumulated: f32,
    /// Whether audio is currently playing.
    pub playing: bool,
    /// Whether audio has ever started (AudioSink detected).
    pub started: bool,
    /// Last envelope frame index — used to detect loop wraps and re-sync.
    pub last_frame: usize,
}

/// Real-time audio capture from a system loopback device (e.g. BlackHole).
/// The audio callback thread writes RMS energy atomically; the Bevy system reads it.
/// Capture is OFF by default — press C to toggle.
#[derive(Resource)]
pub struct LiveAudioCapture {
    /// Latest RMS energy from the audio callback (f32 bits stored as u32).
    pub energy: Arc<AtomicU32>,
    /// Whether capture is actively driving beat intensity.
    pub enabled: bool,
    /// Name of the loopback device (for HUD display).
    pub device_name: String,
}

// --- Energy analysis ---------------------------------------------------------

/// Decode the audio file and compute a per-frame RMS energy envelope.
fn compute_energy_envelope(path: &str) -> Option<EnergyEnvelope> {
    let bytes = std::fs::read(path).ok()?;
    let cursor = Cursor::new(bytes);
    let decoder = rodio::Decoder::new(cursor).ok()?;

    let sample_rate = decoder.sample_rate();
    let channels = decoder.channels() as usize;

    // Collect all samples as f32 (-1.0 to 1.0).
    let samples: Vec<f32> = decoder.convert_samples::<f32>().collect();

    // Mix to mono by averaging channels.
    let mono: Vec<f32> = if channels > 1 {
        samples
            .chunks(channels)
            .map(|chunk| chunk.iter().sum::<f32>() / channels as f32)
            .collect()
    } else {
        samples
    };

    // Compute RMS energy in windows at 60 fps.
    let fps = 60.0_f32;
    // Cast is safe: sample_rate (≤384 kHz) fits in f32 without precision loss;
    // result is clamped non-negative and checked for zero on the next line.
    let window = (sample_rate as f32 / fps).max(0.0) as usize;
    if window == 0 {
        return None;
    }

    let values: Vec<f32> = mono
        .chunks(window)
        .map(|chunk| (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt())
        .collect();

    if values.is_empty() {
        return None;
    }

    let peak = values.iter().cloned().fold(0.0_f32, f32::max).max(0.001);

    Some(EnergyEnvelope { values, fps, peak })
}

/// Startup system: analyse the audio file from the playlist and insert the energy envelope
/// resource if the file exists. Falls back to BPM clock mode otherwise.
pub fn analyze_audio(mut commands: Commands, playlist: Res<Playlist>) {
    if let Some(path) = playlist.current() {
        match compute_energy_envelope(path.to_str().unwrap_or("")) {
            Some(envelope) => {
                info!(
                    "Audio energy: {} frames ({:.1}s), peak {:.3}",
                    envelope.values.len(),
                    envelope.values.len() as f32 / envelope.fps,
                    envelope.peak,
                );
                commands.insert_resource(envelope);
            }
            None => {
                info!("Failed to compute energy for {:?}", path);
            }
        }
    } else {
        info!("No audio files found — BPM clock mode");
    }
}

pub fn handle_next_track(
    mut events: MessageReader<PlayNextTrack>,
    mut commands: Commands,
    mut playlist: ResMut<Playlist>,
    mut tracker: ResMut<PlaybackTracker>,
    asset_server: Res<AssetServer>,
    audio_query: Query<Entity, With<AudioPlayer<AudioSource>>>,
    mut hud: ResMut<ParamHud>,
) {
    if events.read().next().is_some() {
        playlist.next();
        if let Some(path) = playlist.current() {
            // Compute new envelope
            if let Some(envelope) = compute_energy_envelope(path.to_str().unwrap_or("")) {
                commands.insert_resource(envelope);
            } else {
                commands.remove_resource::<EnergyEnvelope>();
            }

            // Despawn old
            for entity in &audio_query {
                commands.entity(entity).despawn();
            }

            // Spawn new
            let asset_path = path.strip_prefix("assets/").unwrap_or(path);
            let audio_handle: Handle<AudioSource> =
                asset_server.load(asset_path.to_string_lossy().to_string());
            commands.spawn((AudioPlayer::new(audio_handle), PlaybackSettings::LOOP));

            // Reset tracker
            tracker.started = false;
            tracker.accumulated = 0.0;
            tracker.last_frame = 0;

            let name = path.file_name().unwrap_or_default().to_string_lossy();
            hud.message = format!("Playing: {}", name);
            hud.visible_timer = crate::hud::HUD_DISPLAY_DURATION;
            info!("Playing next track: {}", name);
        }
    }
}

/// Detect when the AudioSink is first added (audio loaded and started)
/// and begin tracking playback position.
pub fn track_playback_start(
    query: Query<&AudioSink, Added<AudioSink>>,
    time: Res<Time>,
    mut tracker: ResMut<PlaybackTracker>,
) {
    if tracker.started {
        return;
    }
    for _sink in &query {
        tracker.start_time = time.elapsed_secs();
        tracker.playing = true;
        tracker.started = true;
        info!("Audio playback started — syncing visuals to energy");
    }
}

// --- Live capture ------------------------------------------------------------

/// Startup system: open a real-time input stream for system audio capture.
/// Only uses loopback devices (BlackHole, Monitor) — never the microphone.
/// Capture is OFF by default; press C to toggle.
pub fn setup_live_capture(mut commands: Commands) {
    let host = cpal::default_host();

    // Log available input devices for discoverability.
    if let Ok(devices) = host.input_devices() {
        let names: Vec<String> = devices.filter_map(|d| d.name().ok()).collect();
        info!("Available input devices: {names:?}");
    }

    // Only use loopback devices — do NOT fall back to the microphone.
    let Some(device) = find_loopback_device(&host) else {
        info!("No loopback device found — install BlackHole for live capture (C to toggle)");
        return;
    };

    let device_name = device.name().unwrap_or_else(|_| "Unknown".into());

    let config = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            warn!("Cannot get input config for {device_name}: {e}");
            return;
        }
    };

    let energy = Arc::new(AtomicU32::new(0));
    let energy_a = energy.clone();
    let energy_b = energy.clone();
    let sample_format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                energy_a.store(rms_f32(data).to_bits(), Ordering::Relaxed);
            },
            |err: cpal::StreamError| eprintln!("Audio capture error: {err}"),
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _: &cpal::InputCallbackInfo| {
                energy_b.store(rms_i16(data).to_bits(), Ordering::Relaxed);
            },
            |err: cpal::StreamError| eprintln!("Audio capture error: {err}"),
            None,
        ),
        fmt => {
            warn!("Unsupported sample format {fmt:?} on {device_name}");
            return;
        }
    };

    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            warn!("Failed to open input stream on {device_name}: {e}");
            return;
        }
    };

    if let Err(e) = stream.play() {
        warn!("Failed to start capture on {device_name}: {e}");
        return;
    }

    info!("Loopback device ready: {device_name} (capture OFF — press C to toggle)");

    // SAFETY: Intentionally leak the stream so it lives for the entire process.
    // cpal::Stream is !Send so it cannot be stored in a Bevy Resource.
    std::mem::forget(stream);

    commands.insert_resource(LiveAudioCapture {
        energy,
        enabled: false,
        device_name,
    });
}

/// Apply the saved capture preference after the live capture resource is created.
pub fn apply_capture_pref(prefs: Res<Prefs>, mut live_capture: Option<ResMut<LiveAudioCapture>>) {
    if let Some(ref mut cap) = live_capture {
        cap.enabled = prefs.capture;
        if cap.enabled {
            info!("Capture restored from prefs: ON ({})", cap.device_name);
        }
    }
}

/// Search for a loopback/monitor input device by name.
fn find_loopback_device(host: &cpal::Host) -> Option<cpal::Device> {
    let devices = host.input_devices().ok()?;
    for device in devices {
        if let Ok(name) = device.name() {
            let lower = name.to_lowercase();
            if lower.contains("blackhole")
                || lower.contains("loopback")
                || lower.contains("monitor")
            {
                info!("Found loopback device: {name}");
                return Some(device);
            }
        }
    }
    None
}

fn rms_f32(data: &[f32]) -> f32 {
    if data.is_empty() {
        return 0.0;
    }
    (data.iter().map(|s| s * s).sum::<f32>() / data.len() as f32).sqrt()
}

fn rms_i16(data: &[i16]) -> f32 {
    if data.is_empty() {
        return 0.0;
    }
    let scale = 1.0 / i16::MAX as f32;
    (data
        .iter()
        .map(|&s| {
            let f = s as f32 * scale;
            f * f
        })
        .sum::<f32>()
        / data.len() as f32)
        .sqrt()
}
