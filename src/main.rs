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
//!   P           — cycle audio profile (Default / Rock / Classical / News)
//!   Q           — quit

mod audio;
mod facade;
mod hud;
mod input;
mod material;
mod prefs;

use std::sync::atomic::Ordering;

use bevy::asset::load_internal_asset;
use bevy::shader::Shader;
use bevy::sprite_render::{Material2dPlugin, MeshMaterial2d};

use beat::*;

use audio::{EnergyEnvelope, LiveAudioCapture, PlaybackTracker};
use facade::MandalaFacade;
use hud::{CaptureStatusText, EmojiAvailable, ParamHudText, ProfileStatusText};
use material::{LAYER_PRESETS, MandalaMaterial, MandalaParams, NUM_LAYERS, SHADER_HANDLE};
use prefs::{Prefs, load_emoji_font};

// --- Resources ---------------------------------------------------------------

/// Audio profile — tunes onset detection for different content types.
/// Cycle with P key.
#[derive(Resource, Clone, Copy, Default, PartialEq, Eq)]
pub enum AudioProfile {
    #[default]
    Default,
    Rock,
    Classical,
    News,
}

impl AudioProfile {
    /// Cycle to the next profile.
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::Rock,
            Self::Rock => Self::Classical,
            Self::Classical => Self::News,
            Self::News => Self::Default,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Rock => "Rock",
            Self::Classical => "Classical",
            Self::News => "News",
        }
    }

    /// Emoji icon for the profile status indicator.
    pub fn emoji(self) -> &'static str {
        match self {
            Self::Default => "\u{1F3B5}",   // 🎵
            Self::Rock => "\u{1F3B8}",      // 🎸
            Self::Classical => "\u{1F3BB}", // 🎻
            Self::News => "\u{1F399}",      // 🎙
        }
    }

    /// ASCII fallback for the profile status indicator.
    pub fn ascii(self) -> &'static str {
        match self {
            Self::Default => "~ Default",
            Self::Rock => "# Rock",
            Self::Classical => "~ Classical",
            Self::News => ". News",
        }
    }

    /// Gain applied to raw RMS to map typical levels into 0.0–1.0.
    pub fn rms_gain(self) -> f32 {
        match self {
            Self::Default => 3.0,
            Self::Rock => 3.0,
            Self::Classical => 2.5,
            Self::News => 4.0,
        }
    }

    /// EMA smoothing rate — higher adapts faster to volume changes.
    pub fn energy_avg_rate(self) -> f32 {
        match self {
            Self::Default => 3.0,   // ~0.33s window
            Self::Rock => 2.0,      // ~0.5s — slow, so sustained guitar becomes baseline
            Self::Classical => 1.5, // ~0.67s — very slow, catches bowing attacks against long notes
            Self::News => 5.0,      // ~0.2s — fast, adapts to speech/silence transitions
        }
    }

    /// How much above the running average triggers a full beat.
    pub fn onset_sensitivity(self) -> f32 {
        match self {
            Self::Default => 2.0,
            Self::Rock => 2.5, // higher — needs to catch drum hits above wall of guitar
            Self::Classical => 3.0, // highest — subtle bowing attacks need amplification
            Self::News => 1.5, // lower — speech doesn't have huge spikes
        }
    }

    /// Exponential decay rate — higher = punchier, faster falloff.
    pub fn beat_decay_rate(self) -> f32 {
        match self {
            Self::Default => 16.0,
            Self::Rock => 20.0,      // punchy — each hit is distinct
            Self::Classical => 12.0, // graceful — pulses linger to match flowing music
            Self::News => 18.0,      // crisp but not strobing — fast return without jitter
        }
    }
}

#[derive(Resource)]
pub struct MandalaConfig {
    pub folds: f32,
    pub zoom: f32,
    pub trefoil: f32,
    pub animating: bool,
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
pub struct AnimationTime {
    pub elapsed: f32,
}

/// Keeps handles to each layer's material so we can update uniforms each frame.
#[derive(Resource)]
struct LayerHandles(Vec<Handle<MandalaMaterial>>);

/// Beat tracking state — BPM-driven with tap-tempo support.
#[derive(Resource)]
pub struct BeatState {
    pub bpm: f32,
    pub intensity: f32,
    /// Recent tap timestamps for tap-tempo detection.
    pub tap_times: Vec<f32>,
    /// Running average of audio energy for onset detection (EMA).
    pub avg_energy: f32,
    /// Pre-smoothed live capture RMS (EMA) to filter noisy short callback buffers.
    pub capture_smooth: f32,
}

impl Default for BeatState {
    fn default() -> Self {
        Self {
            bpm: DEFAULT_BPM,
            intensity: 0.0,
            tap_times: Vec::new(),
            avg_energy: 0.0,
            capture_smooth: 0.0,
        }
    }
}

/// Controls the on-screen parameter HUD — shown briefly when any parameter changes.
#[derive(Resource, Default)]
pub struct ParamHud {
    /// Seconds remaining before the HUD hides. Zero = hidden.
    pub visible_timer: f32,
    /// The message currently displayed.
    pub message: String,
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
        .init_resource::<AudioProfile>()
        .add_systems(
            Startup,
            (
                setup,
                audio::analyze_audio,
                audio::setup_live_capture,
                audio::apply_capture_pref,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                #[cfg(feature = "window-offset")]
                offset_window,
                audio::track_playback_start,
                input::handle_input,
                update_beat,
                update_materials,
                hud::update_param_hud,
                hud::update_capture_status,
                hud::update_profile_status,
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
        "Controls: Space=play/pause  T=tap-tempo  Up/Down=BPM  Left/Right=zoom  F/D=folds  G/H=trefoil  C=capture  P=profile  Q=quit"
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
        text_font.clone(),
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(12.0),
            left: Val::Px(16.0),
            ..default()
        },
    ));

    // Audio profile indicator — bottom-right corner.
    commands.spawn((
        ProfileStatusText,
        Text::new(""),
        text_font,
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        TextLayout::new_with_justify(Justify::Right),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(12.0),
            right: Val::Px(16.0),
            ..default()
        },
    ));
}

// --- Beat tracking -----------------------------------------------------------

/// Convert raw energy into an onset-detected beat target.
///
/// Compares instantaneous energy against a running average (EMA). Returns
/// a value in 0.0–1.0 proportional to how much the energy exceeds the
/// average — i.e. it reacts to *changes* in loudness, not absolute level.
///
/// Uses an epsilon-stabilised divisor instead of a hard gate so that the
/// transition from silence to sound is smooth rather than discontinuous.
fn onset_target(energy: f32, avg: &mut f32, delta: f32, avg_rate: f32, sensitivity: f32) -> f32 {
    let alpha = (avg_rate * delta).min(1.0);
    *avg = *avg * (1.0 - alpha) + energy * alpha;

    // Epsilon prevents division by near-zero without a hard discontinuity.
    let ratio = energy / (*avg + 0.001);
    ((ratio - 1.0).max(0.0) * sensitivity).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)] // Bevy system — parameters are injected by the ECS.
fn update_beat(
    time: Res<Time>,
    mut anim_time: ResMut<AnimationTime>,
    config: Res<MandalaConfig>,
    mut beat: ResMut<BeatState>,
    profile: Res<AudioProfile>,
    envelope: Option<Res<EnergyEnvelope>>,
    mut tracker: ResMut<PlaybackTracker>,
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
        // Pre-smooth the noisy per-buffer RMS (~64-128 samples) with a fast
        // EMA before onset detection.  ~30 Hz cutoff keeps transients while
        // filtering waveform-frequency jitter.
        let smooth_alpha = (30.0 * delta).min(1.0);
        beat.capture_smooth = beat.capture_smooth * (1.0 - smooth_alpha) + raw * smooth_alpha;
        let energy = (beat.capture_smooth * profile.rms_gain()).clamp(0.0, 1.0);
        let target = onset_target(
            energy,
            &mut beat.avg_energy,
            delta,
            profile.energy_avg_rate(),
            profile.onset_sensitivity(),
        );

        if target > beat.intensity {
            beat.intensity = target;
        } else {
            beat.intensity *= (-profile.beat_decay_rate() * delta).exp();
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
        // Cast is safe: pos * fps is clamped non-negative; modulo keeps index in bounds.
        let total_frames = env.values.len().max(1);
        let frame = (pos * env.fps).max(0.0) as usize % total_frames;

        // Detect loop wrap: when frame jumps backwards, re-anchor the
        // playback tracker so drift doesn't accumulate across loops.
        if frame < tracker.last_frame && tracker.playing {
            let loop_duration = total_frames as f32 / env.fps;
            tracker.accumulated = 0.0;
            tracker.start_time = now - (pos % loop_duration);
        }
        tracker.last_frame = frame;

        let energy = (env.values[frame] / env.peak * profile.rms_gain()).clamp(0.0, 1.0);
        let target = onset_target(
            energy,
            &mut beat.avg_energy,
            delta,
            profile.energy_avg_rate(),
            profile.onset_sensitivity(),
        );

        if target > beat.intensity {
            beat.intensity = target;
        } else {
            beat.intensity *= (-profile.beat_decay_rate() * delta).exp();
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
