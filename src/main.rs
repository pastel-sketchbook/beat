//! Beat — music visualiser with mandala graphics synced to BPM.
//!
//! Place an audio file at `assets/music/track.ogg` (supports ogg, mp3, wav, flac).
//! The mandala pulses to the configured BPM — tap T to sync or use Up/Down.
//!
//! Controls:
//!   Space       — play / pause music and animation
//!   T           — tap tempo (tap repeatedly to detect BPM)
//!   Up / Down   — increase / decrease BPM manually
//!   Left / Right— zoom in / out
//!   F / D       — increase / decrease fold symmetry
//!   Q           — quit

use bevy::asset::{load_internal_asset, uuid_handle};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin, MeshMaterial2d};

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

/// Number of transparent layers stacked on screen.
const NUM_LAYERS: usize = 8;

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
    _pad2: f32,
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
    animating: bool,
}

impl Default for MandalaConfig {
    fn default() -> Self {
        Self {
            folds: DEFAULT_FOLDS,
            zoom: DEFAULT_ZOOM,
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
    beat_count: u32,
    /// Recent tap timestamps for tap-tempo detection.
    tap_times: Vec<f32>,
}

impl Default for BeatState {
    fn default() -> Self {
        Self {
            bpm: DEFAULT_BPM,
            intensity: 0.0,
            beat_count: 0,
            tap_times: Vec::new(),
        }
    }
}

// --- Main --------------------------------------------------------------------

fn main() {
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
        .init_resource::<MandalaConfig>()
        .init_resource::<AnimationTime>()
        .init_resource::<BeatState>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                #[cfg(feature = "window-offset")]
                offset_window,
                handle_input,
                update_beat,
                update_materials,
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
                layer_depth: i as f32 / (NUM_LAYERS - 1) as f32,
                beat_intensity: 0.0,
                _pad2: 0.0,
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

    // Load and play music if available.
    // Bevy logs a warning if the file is missing but does not crash.
    let audio_handle: Handle<AudioSource> = asset_server.load("music/track.ogg");
    commands.spawn((AudioPlayer::new(audio_handle), PlaybackSettings::LOOP));

    info!("Beat visualiser started — BPM: {DEFAULT_BPM}");
    info!("Place audio at assets/music/track.ogg");
    info!(
        "Controls: Space=play/pause  T=tap-tempo  Up/Down=BPM  Left/Right=zoom  F/D=folds  Q=quit"
    );
}

// --- Input -------------------------------------------------------------------

fn handle_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut config: ResMut<MandalaConfig>,
    mut beat: ResMut<BeatState>,
    audio_sinks: Query<&AudioSink>,
) {
    // Play / pause music and animation.
    if keyboard.just_pressed(KeyCode::Space) {
        config.animating = !config.animating;
        for sink in &audio_sinks {
            if sink.is_paused() {
                sink.play();
            } else {
                sink.pause();
            }
        }
    }

    // Tap tempo — tap T repeatedly to detect BPM.
    if keyboard.just_pressed(KeyCode::KeyT) {
        let now = time.elapsed_secs();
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
                info!("Tap tempo: {:.0} BPM", beat.bpm);
            }
        }
    }

    // Manual BPM adjustment.
    if keyboard.just_pressed(KeyCode::ArrowUp) {
        beat.bpm = (beat.bpm + BPM_STEP).min(MAX_BPM);
        info!("BPM: {:.0}", beat.bpm);
    }
    if keyboard.just_pressed(KeyCode::ArrowDown) {
        beat.bpm = (beat.bpm - BPM_STEP).max(MIN_BPM);
        info!("BPM: {:.0}", beat.bpm);
    }

    // Zoom.
    if keyboard.pressed(KeyCode::ArrowRight) {
        config.zoom = (config.zoom + ZOOM_SPEED).min(MAX_ZOOM);
    }
    if keyboard.pressed(KeyCode::ArrowLeft) {
        config.zoom = (config.zoom - ZOOM_SPEED).max(MIN_ZOOM);
    }

    // Fold symmetry.
    if keyboard.just_pressed(KeyCode::KeyF) {
        config.folds = (config.folds + 1.0).min(MAX_FOLDS);
    }
    if keyboard.just_pressed(KeyCode::KeyD) {
        config.folds = (config.folds - 1.0).max(MIN_FOLDS);
    }
}

// --- Beat tracking -----------------------------------------------------------

fn update_beat(
    time: Res<Time>,
    mut anim_time: ResMut<AnimationTime>,
    config: Res<MandalaConfig>,
    mut beat: ResMut<BeatState>,
) {
    if config.animating {
        anim_time.elapsed += time.delta_secs();
    }

    let t = anim_time.elapsed;
    let beat_duration = 60.0 / beat.bpm;

    // Beat phase: 0.0 at beat onset, approaches 1.0 at next beat.
    let phase = (t / beat_duration) % 1.0;

    // Exponential decay from beat onset — sharp attack, smooth falloff.
    let decay_rate = 6.0;
    beat.intensity = (-phase * decay_rate).exp();

    // Track beat count for potential future use (e.g. accent on bar).
    let current = (t / beat_duration) as u32;
    if current != beat.beat_count {
        beat.beat_count = current;
    }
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

        let (c, hue_offset, alpha, rot_speed, zoom_offset) = (
            LAYER_PRESETS[i].0,
            LAYER_PRESETS[i].1,
            LAYER_PRESETS[i].2,
            LAYER_PRESETS[i].3,
            LAYER_PRESETS[i].4,
        );

        mat.params.c = c;
        mat.params.folds = config.folds;
        mat.params.time = t;
        mat.params.hue_offset = hue_offset;
        mat.params.alpha = alpha;
        mat.params.zoom = config.zoom + zoom_offset;
        mat.params.rotation = t * rot_speed * 0.3;
        mat.params.layer_depth = i as f32 / (NUM_LAYERS - 1) as f32;
        mat.params.beat_intensity = beat.intensity;
    }
}
