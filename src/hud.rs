//! On-screen HUD: parameter display, capture status, and profile indicator.

use crate::AudioProfile;
use crate::audio::LiveAudioCapture;
use crate::*;

/// How long (seconds) the parameter HUD stays visible after a change.
pub const HUD_DISPLAY_DURATION: f32 = 2.0;

/// Marker component for the parameter HUD text entity.
#[derive(Component)]
pub struct ParamHudText;

/// Marker component for the persistent capture status indicator.
#[derive(Component)]
pub struct CaptureStatusText;

/// Marker component for the audio profile indicator (bottom-right).
#[derive(Component)]
pub struct ProfileStatusText;

/// Whether the Noto Emoji font is available for the capture indicator.
#[derive(Resource)]
pub struct EmojiAvailable(pub bool);

// --- Parameter HUD -----------------------------------------------------------

pub fn update_param_hud(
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

pub fn update_capture_status(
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

// --- Profile status indicator ------------------------------------------------

pub fn update_profile_status(
    profile: Res<AudioProfile>,
    config: Res<crate::MandalaConfig>,
    mut query: Query<&mut Text, With<ProfileStatusText>>,
) {
    for mut text in &mut query {
        let ap = if config.autopilot { " [Auto]" } else { "" };
        **text = format!(
            "[{}] [{}]{}",
            profile.name(),
            crate::facade::MandalaFacade::theme_name(config.theme),
            ap
        );
    }
}
