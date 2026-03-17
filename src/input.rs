//! Keyboard input handling system.

use crate::AudioProfile;
use crate::audio::LiveAudioCapture;
use crate::facade::MandalaFacade;
use crate::hud::HUD_DISPLAY_DURATION;
use crate::prefs::Prefs;
use crate::*;

/// Process all keyboard input for parameter changes, playback, and capture toggle.
#[allow(clippy::too_many_arguments)] // Bevy system — parameters are injected by the ECS.
pub fn handle_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut config: ResMut<MandalaConfig>,
    mut beat: ResMut<BeatState>,
    mut tracker: ResMut<audio::PlaybackTracker>,
    mut hud: ResMut<ParamHud>,
    mut prefs: ResMut<Prefs>,
    mut profile: ResMut<AudioProfile>,
    mut live_capture: Option<ResMut<LiveAudioCapture>>,
    audio_sinks: Query<&AudioSink>,
    mut next_track_writer: MessageWriter<crate::audio::PlayNextTrack>,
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

    // Audio profile — cycle with P key.
    if keyboard.just_pressed(KeyCode::KeyP) {
        *profile = profile.next();
        if config.auto_theme {
            config.theme = profile.default_theme();
        }
        // Keep avg_energy at its current value so the onset detector doesn't
        // see a false spike from dividing by near-zero.  The EMA will
        // recalibrate naturally at the new profile's rate.
        hud.message = format!(
            "Profile: {} [{}]",
            profile.name(),
            MandalaFacade::theme_name(config.theme)
        );
        hud.visible_timer = HUD_DISPLAY_DURATION;
        info!(
            "Audio profile changed: {} (Theme: {})",
            profile.name(),
            MandalaFacade::theme_name(config.theme)
        );
        dirty = true;
    }

    // Theme — cycle with M key.
    if keyboard.just_pressed(KeyCode::KeyM) {
        MandalaFacade::cycle_theme(&mut config);
        config.auto_theme = false; // User manually chose a theme, decoupling from profile defaults
        hud.message = format!("Theme: {}", MandalaFacade::theme_name(config.theme));
        hud.visible_timer = HUD_DISPLAY_DURATION;
        info!("Theme changed: {}", MandalaFacade::theme_name(config.theme));
        dirty = true;
    }

    // Autopilot — toggle with A key.
    if keyboard.just_pressed(KeyCode::KeyA) {
        config.autopilot = !config.autopilot;
        hud.message = format!("Autopilot: {}", if config.autopilot { "ON" } else { "OFF" });
        hud.visible_timer = HUD_DISPLAY_DURATION;
        info!("Autopilot toggled: {}", config.autopilot);
        dirty = true;
    }

    // Playlist — next track with N key.
    if keyboard.just_pressed(KeyCode::KeyN) {
        next_track_writer.write(crate::audio::PlayNextTrack);
    }

    // Persist prefs when any value changed.
    if dirty {
        prefs.folds = config.folds;
        prefs.zoom = config.zoom;
        prefs.trefoil = config.trefoil;
        prefs.bpm = beat.bpm;
        prefs.capture = live_capture.as_ref().is_some_and(|c| c.enabled);
        prefs.theme = config.theme;
        prefs.autopilot = config.autopilot;
        prefs.auto_theme = config.auto_theme;
        prefs.save();
    }
}
