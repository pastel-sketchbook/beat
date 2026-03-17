//! Shared helpers for the beat music visualiser.
//!
//! Re-exports common Bevy types and provides shared constants, systems,
//! and the standard window configuration.

#[cfg(feature = "transparent")]
use bevy::window::CompositeAlphaMode;

// --- Re-exports ---

pub use bevy::app::AppExit;
pub use bevy::prelude::*;
pub use bevy::window::{PrimaryWindow, WindowPlugin, WindowPosition, WindowResolution};

// --- Constants ---

pub const WINDOW_WIDTH: f32 = 1606.0;
pub const WINDOW_HEIGHT: f32 = 1036.0;

// BPM
pub const DEFAULT_BPM: f32 = 120.0;
pub const MIN_BPM: f32 = 40.0;
pub const MAX_BPM: f32 = 240.0;
pub const BPM_STEP: f32 = 1.0;

// Fold symmetry
pub const DEFAULT_FOLDS: f32 = 12.0;
pub const MIN_FOLDS: f32 = 4.0;
pub const MAX_FOLDS: f32 = 32.0;

// Zoom
pub const DEFAULT_ZOOM: f32 = 1.0;
pub const ZOOM_SPEED: f32 = 0.02;
pub const MIN_ZOOM: f32 = 0.2;
pub const MAX_ZOOM: f32 = 5.0;

// Trefoil modulation
pub const DEFAULT_TREFOIL: f32 = 0.0;
pub const TREFOIL_STEP: f32 = 0.1;
pub const MAX_TREFOIL: f32 = 1.0;

// Visual themes (keep in sync with palette_at() in mandala.wgsl)
pub const NUM_THEMES: u32 = 5;

// Background
pub const BACKGROUND_COLOR: Color = background_color(0.02, 0.01, 0.04, 1.0);

// --- Helpers ---

/// Construct the background `Color` with transparent support.
///
/// When the `transparent` feature is enabled the alpha channel is preserved;
/// otherwise the colour is fully opaque and `_alpha` is ignored.
#[allow(unused_variables)]
pub const fn background_color(r: f32, g: f32, b: f32, alpha: f32) -> Color {
    #[cfg(feature = "transparent")]
    {
        Color::srgba(r, g, b, alpha)
    }
    #[cfg(not(feature = "transparent"))]
    {
        Color::srgb(r, g, b)
    }
}

/// Return the standard borderless window used by the visualiser.
pub fn default_window() -> Window {
    Window {
        title: "Beat".to_string(),
        decorations: false,
        #[cfg(feature = "transparent")]
        transparent: true,
        #[cfg(feature = "transparent")]
        composite_alpha_mode: CompositeAlphaMode::PostMultiplied,
        // Cast is safe: WINDOW_WIDTH/HEIGHT are compile-time constants well within u32 range.
        resolution: WindowResolution::new(WINDOW_WIDTH as u32, WINDOW_HEIGHT as u32),
        position: WindowPosition::Centered(MonitorSelection::Primary),
        ..default()
    }
}

// --- Systems ---

/// Quit the application when the Q key is held.
pub fn handle_quit(keyboard: Res<ButtonInput<KeyCode>>, mut app_exit: MessageWriter<AppExit>) {
    if keyboard.pressed(KeyCode::KeyQ) {
        app_exit.write(AppExit::Success);
    }
}

/// Move the window to a fixed development offset (160, 88).
/// Runs once via a `Local<bool>` guard.
#[cfg(feature = "window-offset")]
pub fn offset_window(mut windows: Query<&mut Window>, mut done: Local<bool>) {
    if *done {
        return;
    }
    for mut window in windows.iter_mut() {
        window.position = WindowPosition::At(IVec2::new(160, 88));
        info!("Window positioned at: (160, 88)");
        *done = true;
    }
}
