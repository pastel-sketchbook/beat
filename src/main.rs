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
use hud::{CaptureStatusText, EmojiAvailable, ParamHudText};
use material::{MandalaMaterial, MandalaParams, LAYER_PRESETS, NUM_LAYERS, SHADER_HANDLE};
use prefs::{Prefs, load_emoji_font};

// --- Resources ---------------------------------------------------------------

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
        let frame = (pos * env.fps).max(0.0) as usize % env.values.len().max(1);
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
