//! User preferences — persisted to `~/.config/beat/prefs.toml`.

use serde::{Deserialize, Serialize};

use crate::*;

/// Path to the user preferences file.
const PREFS_PATH: &str = "~/.config/beat/prefs.toml";

/// Persistent user preferences, serialised to `~/.config/beat/prefs.toml`.
#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub folds: f32,
    pub zoom: f32,
    pub trefoil: f32,
    pub bpm: f32,
    pub capture: bool,
    pub theme: u32,
    pub autopilot: bool,
    pub auto_theme: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            folds: DEFAULT_FOLDS,
            zoom: DEFAULT_ZOOM,
            trefoil: DEFAULT_TREFOIL,
            bpm: DEFAULT_BPM,
            capture: false,
            theme: 0,
            autopilot: false,
            auto_theme: true,
        }
    }
}

impl Prefs {
    /// Expand `~` and return the resolved path.
    pub fn path() -> std::path::PathBuf {
        let expanded = PREFS_PATH.replacen('~', &std::env::var("HOME").unwrap_or_default(), 1);
        std::path::PathBuf::from(expanded)
    }

    /// Load from disk, falling back to defaults on any error.
    pub fn load() -> Self {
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
    pub fn save(&self) {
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

/// Try to load Noto Emoji font from `~/.config/beat/fonts/` or `assets/fonts/`.
/// Returns `None` if the font file is not found in either location.
pub fn load_emoji_font(fonts: &mut Assets<Font>) -> Option<Handle<Font>> {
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
