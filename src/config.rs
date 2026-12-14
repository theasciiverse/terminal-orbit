use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub fn config_dir() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".config")
        });
    base.join("terminal-orbit")
}

fn ensure_dir() {
    let _ = std::fs::create_dir_all(config_dir());
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub player_name: String,
    pub gravity: bool,
    pub dense_stars: bool,
    pub vulnerable: bool,
    /// How planets are drawn: "wireframe", or a surface style
    /// (half, quarters, sextants, mosaic, braille, blocks).
    pub surface: String,
}

/// The title menu's choices for planet surfaces, in order.
pub const SURFACES: [&str; 7] = ["wireframe", "half", "quarters", "sextants", "mosaic", "braille", "blocks"];

/// A surface word as the title menu shows it.
pub fn surface_label(key: &str) -> &'static str {
    match key {
        "wireframe" => "wireframe",
        "half" => "half blocks",
        "quarters" => "quarters",
        "sextants" => "sextants",
        "braille" => "Braille on colour",
        "blocks" => "blocks",
        _ => "mosaic",
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            player_name: "Ace".to_string(),
            gravity: false,
            dense_stars: false,
            vulnerable: false,
            surface: "mosaic".to_string(),
        }
    }
}

pub fn read_prefs() -> Prefs {
    let path = config_dir().join("config.toml");
    let content = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => return Prefs::default(),
    };
    toml::from_str(&content).unwrap_or_default()
}

pub fn write_prefs(prefs: &Prefs) {
    ensure_dir();
    if let Ok(content) = toml::to_string_pretty(prefs) {
        let _ = std::fs::write(config_dir().join("config.toml"), content);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_config_keeps_its_settings_and_gets_mosaic() {
        let old = "player_name = \"David\"\ngravity = false\ndense_stars = true\nvulnerable = false\n";
        let p: Prefs = toml::from_str(old).unwrap();
        assert_eq!(p.player_name, "David");
        assert!(p.dense_stars);
        assert_eq!(p.surface, "mosaic");
    }

    #[test]
    fn every_surface_choice_is_known() {
        for s in SURFACES {
            assert!(s == "wireframe" || crate::hud::panels::TextureMode::from_key(s).is_some(), "{s}");
        }
    }
}
