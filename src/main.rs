//! Beat — music visualiser with mandala graphics synced to audio energy.
//!
//! Place an audio file at `assets/music/track.ogg` (supports ogg, mp3, wav, flac).
//! The mandala reacts to the audio's loudness in real time. If no audio file
//! is found, a BPM clock drives the pulse instead (tap T or use Up/Down).
//!
//! Controls:
//!   Space       — play / pause music and animation
//!   T           — tap tempo (BPM fallback mode)
//!   Up / Down   — increase / decrease BPM (fallback mode)
//!   Left / Right— zoom in / out
//!   F / D       — increase / decrease fold symmetry
//!   G / H       — increase / decrease trefoil modulation
//!   C           — toggle live audio capture (loopback device)
//!   Q           — quit

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::asset::{load_internal_asset, uuid_handle};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin, MeshMaterial2d};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::Source;
use serde::{Deserialize, Serialize};

use beat::*;

/// Shader handle registered via `load_internal_asset!` so the binary is
/// self-contained and does not depend on an external `assets/` directory.
const SHADER_HANDLE: Handle<Shader> = uuid_handle!("a1b2c3d4-e5f6-7890-abcd-ef1234567890");

// --- Constants ---------------------------------------------------------------

const BACKGROUND_COLOR: Color = background_color(0.02, 0.01, 0.04, 1.0);

const DEFAULT_BPM: f32 = 120.0;
const MIN_BPM: f32 = 40.0;
const MAX_BPM: f32 = 240.0;
const BPM_STEP: f32 = 1.0;

const DEFAULT_FOLDS: f32 = 12.0;
const MIN_FOLDS: f32 = 4.0;
const MAX_FOLDS: f32 = 32.0;

const DEFAULT_ZOOM: f32 = 1.0;
const ZOOM_SPEED: f32 = 0.02;
const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 5.0;

const DEFAULT_TREFOIL: f32 = 0.0;
const TREFOIL_STEP: f32 = 0.1;
const MAX_TREFOIL: f32 = 1.0;

/// Number of transparent layers stacked on screen.
const NUM_LAYERS: usize = 8;

/// Path to the user preferences file.
const PREFS_PATH: &str = "~/.config/beat/prefs.toml";

// --- Preferences -------------------------------------------------------------

/// Persistent user preferences, serialised to `~/.config/beat/prefs.toml`.
#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Prefs {
    folds: f32,
    zoom: f32,
    trefoil: f32,
    bpm: f32,
    capture: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            folds: DEFAULT_FOLDS,
            zoom: DEFAULT_ZOOM,
            trefoil: DEFAULT_TREFOIL,
            bpm: DEFAULT_BPM,
            capture: false,
        }
    }
}

impl Prefs {
    /// Expand `~` and return the resolved path.
    fn path() -> std::path::PathBuf {
        let expanded = PREFS_PATH.replacen('~', &std::env::var("HOME").unwrap_or_default(), 1);
        std::path::PathBuf::from(expanded)
    }

    /// Load from disk, falling back to defaults on any error.
    fn load() -> Self {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(content) => match toml::from_str(&content) {
                Ok(prefs) => {
                    info!("Loaded prefs from {}", path.display());
                    prefs
                }
                Err(e) => {
                    warn!("Invalid prefs at {}: {e}", path.display());
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    /// Save to disk, creating parent directories as needed.
    fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match toml::to_string_pretty(self) {
            Ok(content) => {
                if let Err(e) = std::fs::write(&path, content) {
                    warn!("Failed to write prefs to {}: {e}", path.display());
                }
            }
            Err(e) => warn!("Failed to serialise prefs: {e}"),
        }
    }
}

// --- Per-layer preset table --------------------------------------------------

/// (base Julia c, hue_offset, alpha, rotation_speed_multiplier, zoom_offset)
const LAYER_PRESETS: [(Vec2, f32, f32, f32, f32); NUM_LAYERS] = [
    (Vec2::new(-0.400, 0.600), 0.000, 0.55, 1.00, 0.00), // hero
    (Vec2::new(0.285, 0.010), 0.125, 0.25, -0.70, 0.15),
    (Vec2::new(-0.800, 0.156), 0.250, 0.45, 0.50, -0.10), // hero
    (Vec2::new(-0.702, -0.384), 0.375, 0.20, -0.40, 0.20),
    (Vec2::new(0.355, 0.355), 0.500, 0.20, 0.30, -0.15),
    (Vec2::new(-0.100, 0.651), 0.625, 0.30, -0.25, 0.12),
    (Vec2::new(-0.750, 0.110), 0.750, 0.15, 0.20, -0.20),
    (Vec2::new(0.000, -0.800), 0.875, 0.15, -0.15, 0.08),
];

// --- GPU uniform (matches WGSL struct) ---------------------------------------

#[derive(Clone, Copy, ShaderType)]
struct MandalaParams {
    c: Vec2,
    folds: f32,
    time: f32,
    hue_offset: f32,
    alpha: f32,
    zoom: f32,
    rotation: f32,
    layer_depth: f32,
    beat_intensity: f32,
    trefoil: f32,
    _pad3: f32,
}

// --- Material2d implementation -----------------------------------------------

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct MandalaMaterial {
    #[uniform(0)]
    params: MandalaParams,
}

impl Material2d for MandalaMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_HANDLE.into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

// --- Resources ---------------------------------------------------------------

#[derive(Resource)]
struct MandalaConfig {
    folds: f32,
    zoom: f32,
    trefoil: f32,
    animating: bool,
}

impl Default for MandalaConfig {
    fn default() -> Self {
        Self {
            folds: DEFAULT_FOLDS,
            zoom: DEFAULT_ZOOM,
            trefoil: DEFAULT_TREFOIL,
            animating: true,
        }
    }
}

/// Accumulates time only while animation is active so pausing truly freezes.
#[derive(Resource, Default)]
struct AnimationTime {
    elapsed: f32,
}

/// Keeps handles to each layer's material so we can update uniforms each frame.
#[derive(Resource)]
struct LayerHandles(Vec<Handle<MandalaMaterial>>);

/// Beat tracking state — BPM-driven with tap-tempo support.
#[derive(Resource)]
struct BeatState {
    bpm: f32,
    intensity: f32,
    /// Recent tap timestamps for tap-tempo detection.
    tap_times: Vec<f32>,
}

impl Default for BeatState {
    fn default() -> Self {
        Self {
            bpm: DEFAULT_BPM,
            intensity: 0.0,
            tap_times: Vec::new(),
        }
    }
}

/// Pre-computed RMS energy envelope from the audio file.
/// Used to drive beat intensity from actual audio loudness.
#[derive(Resource)]
struct EnergyEnvelope {
    /// Per-frame RMS energy values.
    values: Vec<f32>,
    /// Frames per second of the envelope.
    fps: f32,
    /// Peak energy for normalisation.
    peak: f32,
}

/// Tracks playback position for syncing visuals to audio.
#[derive(Resource, Default)]
struct PlaybackTracker {
    /// Wall-clock time when playback last started/resumed.
    start_time: f32,
    /// Accumulated playback time from previous play segments.
    accumulated: f32,
    /// Whether audio is currently playing.
    playing: bool,
    /// Whether audio has ever started (AudioSink detected).
    started: bool,
}

/// Real-time audio capture from a system loopback device (e.g. BlackHole).
/// The audio callback thread writes RMS energy atomically; the Bevy system reads it.
/// Capture is OFF by default — press C to toggle.
#[derive(Resource)]
struct LiveAudioCapture {
    /// Latest RMS energy from the audio callback (f32 bits stored as u32).
    energy: Arc<AtomicU32>,
    /// Whether capture is actively driving beat intensity.
    enabled: bool,
    /// Name of the loopback device (for HUD display).
    device_name: String,
}

/// Controls the on-screen parameter HUD — shown briefly when any parameter changes.
#[derive(Resource, Default)]
struct ParamHud {
    /// Seconds remaining before the HUD hides. Zero = hidden.
    visible_timer: f32,
    /// The message currently displayed.
    message: String,
}

/// How long (seconds) the parameter HUD stays visible after a change.
const HUD_DISPLAY_DURATION: f32 = 2.0;

/// Marker component for the parameter HUD text entity.
#[derive(Component)]
struct ParamHudText;

/// Marker component for the persistent capture status indicator.
#[derive(Component)]
struct CaptureStatusText;

/// Whether the Noto Emoji font is available for the capture indicator.
#[derive(Resource)]
struct EmojiAvailable(bool);

// --- Facade ------------------------------------------------------------------

/// Facade pattern: provides a unified, simplified interface for all mandala
/// parameter management. Hides the complexity of individual subsystems
/// (`MandalaConfig`, `BeatState`, `MandalaParams`) behind cohesive operations.
///
/// All parameter mutations and material updates flow through this facade,
/// ensuring consistent bounds-checking, logging, and coupling.
struct MandalaFacade;

impl MandalaFacade {
    // --- Capture toggle ---

    /// Toggle live capture and return (enabled, device_name).
    fn toggle_capture(capture: &mut LiveAudioCapture) -> (bool, &str) {
        capture.enabled = !capture.enabled;
        (capture.enabled, &capture.device_name)
    }

    // --- Config mutations ---

    fn increase_folds(config: &mut MandalaConfig) {
        config.folds = (config.folds + 1.0).min(MAX_FOLDS);
    }

    fn decrease_folds(config: &mut MandalaConfig) {
        config.folds = (config.folds - 1.0).max(MIN_FOLDS);
    }

    fn zoom_in(config: &mut MandalaConfig) {
        config.zoom = (config.zoom + ZOOM_SPEED).min(MAX_ZOOM);
    }

    fn zoom_out(config: &mut MandalaConfig) {
        config.zoom = (config.zoom - ZOOM_SPEED).max(MIN_ZOOM);
    }

    fn increase_trefoil(config: &mut MandalaConfig) {
        config.trefoil = (config.trefoil + TREFOIL_STEP).min(MAX_TREFOIL);
    }

    fn decrease_trefoil(config: &mut MandalaConfig) {
        config.trefoil = (config.trefoil - TREFOIL_STEP).max(0.0);
    }

    /// Toggle animation and return the new state.
    fn toggle_animation(config: &mut MandalaConfig) -> bool {
        config.animating = !config.animating;
        config.animating
    }

    // --- Beat mutations ---

    fn increase_bpm(beat: &mut BeatState) {
        beat.bpm = (beat.bpm + BPM_STEP).min(MAX_BPM);
    }

    fn decrease_bpm(beat: &mut BeatState) {
        beat.bpm = (beat.bpm - BPM_STEP).max(MIN_BPM);
    }

    fn tap_tempo(beat: &mut BeatState, now: f32) {
        beat.tap_times.push(now);

        // Keep only the last 8 taps.
        if beat.tap_times.len() > 8 {
            beat.tap_times.remove(0);
        }

        if beat.tap_times.len() >= 2 {
            let intervals: Vec<f32> = beat.tap_times.windows(2).map(|w| w[1] - w[0]).collect();
            let avg = intervals.iter().sum::<f32>() / intervals.len() as f32;
            if avg > 0.0 {
                beat.bpm = (60.0 / avg).clamp(MIN_BPM, MAX_BPM);
            }
        }
    }

    // --- Material update ---

    /// Push all current parameters to a single layer's material.
    /// Centralises the mapping from config/beat/presets to GPU uniforms.
    fn apply_layer_params(
        mat: &mut MandalaParams,
        config: &MandalaConfig,
        beat: &BeatState,
        time: f32,
        layer_index: usize,
    ) {
        let (c, hue_offset, alpha, rot_speed, zoom_offset) = (
            LAYER_PRESETS[layer_index].0,
            LAYER_PRESETS[layer_index].1,
            LAYER_PRESETS[layer_index].2,
            LAYER_PRESETS[layer_index].3,
            LAYER_PRESETS[layer_index].4,
        );

        mat.c = c;
        mat.folds = config.folds;
        mat.time = time;
        mat.hue_offset = hue_offset;
        mat.alpha = alpha;
        mat.zoom = config.zoom + zoom_offset;
        mat.rotation = time * rot_speed * 0.3;
        mat.layer_depth = layer_index as f32 / NUM_LAYERS.saturating_sub(1) as f32;
        mat.beat_intensity = beat.intensity;
        mat.trefoil = config.trefoil * beat.intensity;
    }
}

// --- Main --------------------------------------------------------------------

fn main() {
    let prefs = Prefs::load();

    let mut app = App::new();

    app.add_plugins((
        DefaultPlugins.set(WindowPlugin {
            primary_window: Some(default_window()),
            ..default()
        }),
        Material2dPlugin::<MandalaMaterial>::default(),
    ));

    // Embed the WGSL shader at compile time so the binary is self-contained.
    load_internal_asset!(
        app,
        SHADER_HANDLE,
        "../assets/shaders/mandala.wgsl",
        Shader::from_wgsl
    );

    app.insert_resource(ClearColor(BACKGROUND_COLOR))
        .insert_resource(MandalaConfig {
            folds: prefs.folds,
            zoom: prefs.zoom,
            trefoil: prefs.trefoil,
            animating: true,
        })
        .insert_resource(BeatState {
            bpm: prefs.bpm,
            ..default()
        })
        .insert_resource(prefs)
        .init_resource::<AnimationTime>()
        .init_resource::<PlaybackTracker>()
        .init_resource::<ParamHud>()
        .add_systems(
            Startup,
            (setup, analyze_audio, setup_live_capture, apply_capture_pref).chain(),
        )
        .add_systems(
            Update,
            (
                #[cfg(feature = "window-offset")]
                offset_window,
                track_playback_start,
                handle_input,
                update_beat,
                update_materials,
                update_param_hud,
                update_capture_status,
                handle_quit,
            ),
        )
        .run();
}

// --- Setup -------------------------------------------------------------------

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MandalaMaterial>>,
    mut fonts: ResMut<Assets<Font>>,
    asset_server: Res<AssetServer>,
) {
    commands.spawn(Camera2d);

    // Full-screen rectangle mesh (Bevy 2D coordinates).
    let mesh_handle = meshes.add(Rectangle::new(WINDOW_WIDTH, WINDOW_HEIGHT));

    let mut handles = Vec::with_capacity(NUM_LAYERS);

    for (i, &(c, hue_offset, alpha, _rot_speed, _zoom_off)) in LAYER_PRESETS.iter().enumerate() {
        let mat = MandalaMaterial {
            params: MandalaParams {
                c,
                folds: DEFAULT_FOLDS,
                time: 0.0,
                hue_offset,
                alpha,
                zoom: DEFAULT_ZOOM,
                rotation: 0.0,
                layer_depth: i as f32 / NUM_LAYERS.saturating_sub(1) as f32,
                beat_intensity: 0.0,
                trefoil: DEFAULT_TREFOIL,
                _pad3: 0.0,
            },
        };

        let mat_handle = materials.add(mat);
        handles.push(mat_handle.clone());

        // Stack layers at increasing z depths so they composite back-to-front.
        commands.spawn((
            Mesh2d(mesh_handle.clone()),
            MeshMaterial2d(mat_handle),
            Transform::from_xyz(0.0, 0.0, i as f32),
        ));
    }

    commands.insert_resource(LayerHandles(handles));

    // Load and play music if the file exists.
    // Guard with a filesystem check to avoid a spurious Bevy ERROR log.
    if std::path::Path::new("assets/music/track.ogg").exists() {
        let audio_handle: Handle<AudioSource> = asset_server.load("music/track.ogg");
        commands.spawn((AudioPlayer::new(audio_handle), PlaybackSettings::LOOP));
    }

    info!("Beat visualiser started — BPM: {DEFAULT_BPM}");
    info!("Place audio at assets/music/track.ogg");
    info!(
        "Controls: Space=play/pause  T=tap-tempo  Up/Down=BPM  Left/Right=zoom  F/D=folds  G/H=trefoil  C=capture  Q=quit"
    );

    // Parameter HUD — hidden by default, shown when any parameter changes.
    commands.spawn((
        ParamHudText,
        Text::new(""),
        TextFont {
            font_size: 32.0,
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
        TextLayout::new_with_justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(24.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            ..default()
        },
        Visibility::Hidden,
    ));

    // Persistent capture status indicator — bottom-left corner.
    // Use Noto Emoji font if available in ~/.config/beat/fonts/ or assets/fonts/.
    let emoji_font = load_emoji_font(&mut fonts);
    let has_emoji = emoji_font.is_some();
    let text_font = TextFont {
        font: emoji_font.unwrap_or_default(),
        font_size: 24.0,
        ..default()
    };
    commands.insert_resource(EmojiAvailable(has_emoji));
    commands.spawn((
        CaptureStatusText,
        Text::new(""),
        text_font,
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(12.0),
            left: Val::Px(16.0),
            ..default()
        },
    ));
}

/// Try to load Noto Emoji font from `~/.config/beat/fonts/` or `assets/fonts/`.
/// Returns `None` if the font file is not found in either location.
fn load_emoji_font(fonts: &mut Assets<Font>) -> Option<Handle<Font>> {
    const FONT_NAME: &str = "NotoEmoji-Regular.ttf";
    let config_path = Prefs::path().parent()?.join("fonts").join(FONT_NAME);
    let local_path = std::path::PathBuf::from("assets/fonts").join(FONT_NAME);

    let data = std::fs::read(&config_path)
        .or_else(|_| std::fs::read(&local_path))
        .ok()?;

    match Font::try_from_bytes(data) {
        Ok(font) => {
            info!(
                "Loaded emoji font from {}",
                if config_path.exists() {
                    config_path.display().to_string()
                } else {
                    local_path.display().to_string()
                }
            );
            Some(fonts.add(font))
        }
        Err(e) => {
            warn!("Failed to parse emoji font: {e:?}");
            None
        }
    }
}

// --- Audio energy analysis ---------------------------------------------------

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
    let window = (sample_rate as f32 / fps) as usize;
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

/// Startup system: analyse the audio file and insert the energy envelope
/// resource if the file exists. Falls back to BPM clock mode otherwise.
fn analyze_audio(mut commands: Commands) {
    match compute_energy_envelope("assets/music/track.ogg") {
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
            info!("No audio at assets/music/track.ogg — BPM clock mode");
        }
    }
}

/// Detect when the AudioSink is first added (audio loaded and started)
/// and begin tracking playback position.
fn track_playback_start(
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

// --- Live audio capture ------------------------------------------------------

/// Startup system: open a real-time input stream for system audio capture.
/// Only uses loopback devices (BlackHole, Monitor) — never the microphone.
/// Capture is OFF by default; press C to toggle.
fn setup_live_capture(mut commands: Commands) {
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

    // Intentionally leak the stream so it lives for the entire process.
    // cpal::Stream is !Send so it cannot be stored in a Bevy Resource.
    std::mem::forget(stream);

    commands.insert_resource(LiveAudioCapture {
        energy,
        enabled: false,
        device_name,
    });
}

/// Apply the saved capture preference after the live capture resource is created.
fn apply_capture_pref(prefs: Res<Prefs>, mut live_capture: Option<ResMut<LiveAudioCapture>>) {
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

// --- Input -------------------------------------------------------------------

fn handle_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut config: ResMut<MandalaConfig>,
    mut beat: ResMut<BeatState>,
    mut tracker: ResMut<PlaybackTracker>,
    mut hud: ResMut<ParamHud>,
    mut prefs: ResMut<Prefs>,
    mut live_capture: Option<ResMut<LiveAudioCapture>>,
    audio_sinks: Query<&AudioSink>,
) {
    let mut dirty = false;

    // Play / pause music and animation.
    if keyboard.just_pressed(KeyCode::Space) {
        let animating = MandalaFacade::toggle_animation(&mut config);
        let now = time.elapsed_secs();
        for sink in &audio_sinks {
            if animating {
                sink.play();
                tracker.start_time = now;
                tracker.playing = true;
            } else {
                sink.pause();
                tracker.accumulated += now - tracker.start_time;
                tracker.playing = false;
            }
        }
    }

    // Tap tempo — tap T repeatedly to detect BPM.
    if keyboard.just_pressed(KeyCode::KeyT) {
        MandalaFacade::tap_tempo(&mut beat, time.elapsed_secs());
        hud.message = format!("BPM: {:.0}", beat.bpm);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }

    // Manual BPM adjustment.
    if keyboard.just_pressed(KeyCode::ArrowUp) {
        MandalaFacade::increase_bpm(&mut beat);
        hud.message = format!("BPM: {:.0}", beat.bpm);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }
    if keyboard.just_pressed(KeyCode::ArrowDown) {
        MandalaFacade::decrease_bpm(&mut beat);
        hud.message = format!("BPM: {:.0}", beat.bpm);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }

    // Zoom.
    if keyboard.just_released(KeyCode::ArrowRight) || keyboard.just_released(KeyCode::ArrowLeft) {
        dirty = true;
    }
    if keyboard.pressed(KeyCode::ArrowRight) {
        MandalaFacade::zoom_in(&mut config);
        hud.message = format!("Zoom: {:.2}", config.zoom);
        hud.visible_timer = HUD_DISPLAY_DURATION;
    }
    if keyboard.pressed(KeyCode::ArrowLeft) {
        MandalaFacade::zoom_out(&mut config);
        hud.message = format!("Zoom: {:.2}", config.zoom);
        hud.visible_timer = HUD_DISPLAY_DURATION;
    }

    // Fold symmetry.
    if keyboard.just_pressed(KeyCode::KeyF) {
        MandalaFacade::increase_folds(&mut config);
        hud.message = format!("Folds: {:.0}", config.folds);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }
    if keyboard.just_pressed(KeyCode::KeyD) {
        MandalaFacade::decrease_folds(&mut config);
        hud.message = format!("Folds: {:.0}", config.folds);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }

    // Trefoil modulation.
    if keyboard.just_pressed(KeyCode::KeyG) {
        MandalaFacade::increase_trefoil(&mut config);
        hud.message = format!("Trefoil: {:.1}", config.trefoil);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }
    if keyboard.just_pressed(KeyCode::KeyH) {
        MandalaFacade::decrease_trefoil(&mut config);
        hud.message = format!("Trefoil: {:.1}", config.trefoil);
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }

    // Live capture toggle.
    if keyboard.just_pressed(KeyCode::KeyC) {
        if let Some(ref mut capture) = live_capture {
            let (on, name) = MandalaFacade::toggle_capture(capture);
            if on {
                hud.message = format!("Capture: ON ({name})");
                info!("Live capture enabled: {name}");
            } else {
                hud.message = "Capture: OFF".into();
                info!("Live capture disabled");
            }
        } else {
            hud.message = "No loopback device".into();
        }
        hud.visible_timer = HUD_DISPLAY_DURATION;
        dirty = true;
    }

    // Persist prefs when any value changed.
    if dirty {
        prefs.folds = config.folds;
        prefs.zoom = config.zoom;
        prefs.trefoil = config.trefoil;
        prefs.bpm = beat.bpm;
        prefs.capture = live_capture.as_ref().is_some_and(|c| c.enabled);
        prefs.save();
    }
}

// --- Beat tracking -----------------------------------------------------------

fn update_beat(
    time: Res<Time>,
    mut anim_time: ResMut<AnimationTime>,
    config: Res<MandalaConfig>,
    mut beat: ResMut<BeatState>,
    envelope: Option<Res<EnergyEnvelope>>,
    tracker: Res<PlaybackTracker>,
    live_capture: Option<Res<LiveAudioCapture>>,
) {
    if config.animating {
        anim_time.elapsed += time.delta_secs();
    }

    let delta = time.delta_secs();

    // --- Live capture mode: real-time system audio -------------------------
    if let Some(ref capture) = live_capture
        && capture.enabled
    {
        let raw = f32::from_bits(capture.energy.load(Ordering::Relaxed));
        // Raw RMS from typical music is ~0.05–0.3; scale up for visual impact.
        let target = (raw * 4.0).clamp(0.0, 1.0);

        if target > beat.intensity {
            beat.intensity = target;
        } else {
            beat.intensity *= (-8.0 * delta).exp();
        }

        return;
    }

    // --- Energy mode: drive intensity from pre-computed audio RMS -----------
    if let Some(ref env) = envelope
        && tracker.started
    {
        // Compute current playback position in seconds.
        let now = time.elapsed_secs();
        let pos = if tracker.playing {
            tracker.accumulated + (now - tracker.start_time)
        } else {
            tracker.accumulated
        };

        // Look up the energy frame (wraps for looping audio).
        let frame = (pos * env.fps) as usize % env.values.len().max(1);
        let raw = env.values[frame];
        let target = (raw / env.peak).clamp(0.0, 1.0);

        // Fast attack, exponential release smoothing.
        if target > beat.intensity {
            beat.intensity = target;
        } else {
            beat.intensity *= (-8.0 * delta).exp();
        }

        return;
    }

    // --- BPM fallback mode -------------------------------------------------
    let t = anim_time.elapsed;
    let beat_duration = 60.0 / beat.bpm;

    // Beat phase: 0.0 at beat onset, approaches 1.0 at next beat.
    let phase = (t / beat_duration) % 1.0;

    // Exponential decay from beat onset — sharp attack, smooth falloff.
    let decay_rate = 6.0;
    beat.intensity = (-phase * decay_rate).exp();
}

// --- Per-frame material update -----------------------------------------------

fn update_materials(
    config: Res<MandalaConfig>,
    anim_time: Res<AnimationTime>,
    beat: Res<BeatState>,
    layer_handles: Res<LayerHandles>,
    mut materials: ResMut<Assets<MandalaMaterial>>,
) {
    let t = anim_time.elapsed;

    for (i, handle) in layer_handles.0.iter().enumerate() {
        let Some(mat) = materials.get_mut(handle) else {
            continue;
        };

        MandalaFacade::apply_layer_params(&mut mat.params, &config, &beat, t, i);
    }
}

// --- Parameter HUD -----------------------------------------------------------

fn update_param_hud(
    time: Res<Time>,
    mut hud: ResMut<ParamHud>,
    mut query: Query<(&mut Text, &mut Visibility), With<ParamHudText>>,
) {
    if hud.visible_timer <= 0.0 {
        return;
    }

    hud.visible_timer -= time.delta_secs();

    for (mut text, mut vis) in &mut query {
        if hud.visible_timer > 0.0 {
            **text = hud.message.clone();
            *vis = Visibility::Visible;
        } else {
            hud.visible_timer = 0.0;
            *vis = Visibility::Hidden;
        }
    }
}

// --- Capture status indicator ------------------------------------------------

fn update_capture_status(
    live_capture: Option<Res<LiveAudioCapture>>,
    emoji: Res<EmojiAvailable>,
    mut query: Query<(&mut Text, &mut TextColor), With<CaptureStatusText>>,
) {
    for (mut text, mut color) in &mut query {
        match live_capture {
            Some(ref cap) if cap.enabled => {
                **text = if emoji.0 { "\u{1F50A}" } else { "))) C" }.into();
                *color = TextColor(Color::srgba(0.0, 1.0, 1.0, 0.8));
            }
            Some(_) => {
                **text = if emoji.0 { "\u{1F508}" } else { ")   C" }.into();
                *color = TextColor(Color::srgba(0.0, 1.0, 1.0, 0.25));
            }
            None => {
                **text = if emoji.0 { "\u{1F507}" } else { "x   C" }.into();
                *color = TextColor(Color::srgba(0.0, 1.0, 1.0, 0.15));
            }
        }
    }
}
