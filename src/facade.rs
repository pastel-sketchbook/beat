//! Facade pattern for mandala parameter management.
//!
//! All parameter mutations (folds, zoom, trefoil, BPM, tap-tempo, capture
//! toggle) and per-layer material updates flow through `MandalaFacade`.

use crate::audio::LiveAudioCapture;
use crate::material::{LAYER_PRESETS, MandalaParams, NUM_LAYERS};
use crate::*;

/// Facade pattern: provides a unified, simplified interface for all mandala
/// parameter management. Hides the complexity of individual subsystems
/// (`MandalaConfig`, `BeatState`, `MandalaParams`) behind cohesive operations.
///
/// All parameter mutations and material updates flow through this facade,
/// ensuring consistent bounds-checking, logging, and coupling.
pub struct MandalaFacade;

impl MandalaFacade {
    // --- Capture toggle ---

    /// Toggle live capture and return (enabled, device_name).
    pub fn toggle_capture(capture: &mut LiveAudioCapture) -> (bool, &str) {
        capture.enabled = !capture.enabled;
        (capture.enabled, &capture.device_name)
    }

    // --- Config mutations ---

    pub fn increase_folds(config: &mut MandalaConfig) {
        config.folds = (config.folds + 1.0).min(MAX_FOLDS);
    }

    pub fn decrease_folds(config: &mut MandalaConfig) {
        config.folds = (config.folds - 1.0).max(MIN_FOLDS);
    }

    pub fn set_folds(config: &mut MandalaConfig, value: f32) {
        config.folds = value.clamp(MIN_FOLDS, MAX_FOLDS);
    }

    pub fn zoom_in(config: &mut MandalaConfig) {
        config.zoom = (config.zoom + ZOOM_SPEED).min(MAX_ZOOM);
    }

    pub fn zoom_out(config: &mut MandalaConfig) {
        config.zoom = (config.zoom - ZOOM_SPEED).max(MIN_ZOOM);
    }

    pub fn set_zoom(config: &mut MandalaConfig, value: f32) {
        config.zoom = value.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    pub fn increase_trefoil(config: &mut MandalaConfig) {
        config.trefoil = (config.trefoil + TREFOIL_STEP).min(MAX_TREFOIL);
    }

    pub fn decrease_trefoil(config: &mut MandalaConfig) {
        config.trefoil = (config.trefoil - TREFOIL_STEP).max(0.0);
    }

    pub fn set_trefoil(config: &mut MandalaConfig, value: f32) {
        config.trefoil = value.clamp(0.0, MAX_TREFOIL);
    }

    /// Toggle animation and return the new state.
    pub fn toggle_animation(config: &mut MandalaConfig) -> bool {
        config.animating = !config.animating;
        config.animating
    }

    // --- Beat mutations ---

    pub fn increase_bpm(beat: &mut BeatState) {
        beat.bpm = (beat.bpm + BPM_STEP).min(MAX_BPM);
    }

    pub fn decrease_bpm(beat: &mut BeatState) {
        beat.bpm = (beat.bpm - BPM_STEP).max(MIN_BPM);
    }

    pub fn tap_tempo(beat: &mut BeatState, now: f32) {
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

    pub fn cycle_theme(config: &mut MandalaConfig) {
        config.theme = (config.theme + 1) % NUM_THEMES;
    }

    /// Human-readable theme name. Keep in sync with palette_at() in mandala.wgsl
    /// and NUM_THEMES in lib.rs.
    pub fn theme_name(theme_idx: u32) -> &'static str {
        match theme_idx {
            0 => "Fuzzy",
            1 => "Cyberpunk",
            2 => "Synthwave",
            3 => "Ocean",
            4 => "Noir",
            _ => "Unknown",
        }
    }

    /// Push all current parameters to a single layer's material.
    /// Centralises the mapping from config/beat/presets to GPU uniforms.
    pub fn apply_layer_params(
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
        mat.theme = config.theme;
    }
}
