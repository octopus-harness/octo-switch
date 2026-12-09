use std::fs;
use std::path::{Path, PathBuf};

use egui::Color32;
use serde::{Deserialize, Serialize};

const DEFAULT_BG: &str = "#1a1b26";
const DEFAULT_SELECTION_BG: &str = "#283457";
const DEFAULT_BORDER: &str = "#3b4261";
const DEFAULT_TEXT: &str = "#c0caf5";
const DEFAULT_TEXT_DIM: &str = "#565f89";
const DEFAULT_SLOT: &str = "#7aa2f7";

fn default_bg() -> String {
    DEFAULT_BG.to_string()
}
fn default_selection_bg() -> String {
    DEFAULT_SELECTION_BG.to_string()
}
fn default_border() -> String {
    DEFAULT_BORDER.to_string()
}
fn default_text() -> String {
    DEFAULT_TEXT.to_string()
}
fn default_text_dim() -> String {
    DEFAULT_TEXT_DIM.to_string()
}
fn default_slot() -> String {
    DEFAULT_SLOT.to_string()
}

/// Theme color configuration loaded from `[theme]` in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeConfig {
    #[serde(default = "default_bg")]
    pub background: String,
    #[serde(default = "default_selection_bg")]
    pub selection_bg: String,
    #[serde(default = "default_border")]
    pub border: String,
    #[serde(default = "default_text")]
    pub text: String,
    #[serde(default = "default_text_dim")]
    pub text_dim: String,
    #[serde(default = "default_slot")]
    pub slot: String,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            background: default_bg(),
            selection_bg: default_selection_bg(),
            border: default_border(),
            text: default_text(),
            text_dim: default_text_dim(),
            slot: default_slot(),
        }
    }
}

/// Resolved `egui::Color32` palette ready for rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedTheme {
    pub background: Color32,
    pub selection_bg: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub slot: Color32,
}

impl ThemeConfig {
    /// Parse hex color strings into `egui::Color32`, falling back to defaults on invalid values.
    pub fn resolve(&self) -> ResolvedTheme {
        ResolvedTheme {
            background: parse_hex_or(&self.background, Color32::from_rgb(26, 27, 38)),
            selection_bg: parse_hex_or(&self.selection_bg, Color32::from_rgb(40, 52, 87)),
            border: parse_hex_or(&self.border, Color32::from_rgb(59, 66, 97)),
            text: parse_hex_or(&self.text, Color32::from_rgb(192, 202, 245)),
            text_dim: parse_hex_or(&self.text_dim, Color32::from_rgb(86, 95, 137)),
            slot: parse_hex_or(&self.slot, Color32::from_rgb(0x7a, 0xa2, 0xf7)),
        }
    }
}

fn parse_hex_or(hex: &str, fallback: Color32) -> Color32 {
    let trimmed = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if trimmed.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&trimmed[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&trimmed[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&trimmed[4..6], 16) else {
        return fallback;
    };
    Color32::from_rgb(r, g, b)
}

/// Persisted user configuration for `octo-switch` (`~/.config/octo-switch/config.toml`).
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppConfig {
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default)]
    pub theme: ThemeConfig,
}

impl AppConfig {
    /// Returns `~/.config/octo-switch/config.toml`.
    pub fn default_path() -> Option<PathBuf> {
        dirs::home_dir().map(|home| home.join(".config").join("octo-switch").join("config.toml"))
    }

    /// Load config from `path`, returning `AppConfig::default()` if missing or invalid.
    pub fn load_from(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str(&contents).unwrap_or_default()
    }

    /// Load config from `path`, creating it with defaults if missing.
    pub fn load_or_create_from(path: &Path) -> Self {
        if path.exists() {
            Self::load_from(path)
        } else {
            let cfg = Self::default();
            let _ = cfg.save_to(path);
            cfg
        }
    }

    /// Load from `~/.config/octo-switch/config.toml`, creating it with defaults if missing.
    pub fn load_or_create() -> Self {
        Self::default_path()
            .map(|p| Self::load_or_create_from(&p))
            .unwrap_or_default()
    }

    /// Save config to `path`, creating parent directories if needed.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let toml_str = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        fs::write(path, toml_str)
    }

    /// Save to the default config path.
    pub fn save(&self) {
        if let Some(path) = Self::default_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn is_pinned(&self, bundle_id: &str) -> bool {
        !bundle_id.is_empty() && self.pinned.iter().any(|id| id == bundle_id)
    }

    /// Returns the 1-based pin number for `bundle_id`, if pinned.
    pub fn pin_number(&self, bundle_id: &str) -> Option<usize> {
        if bundle_id.is_empty() {
            return None;
        }
        self.pinned
            .iter()
            .position(|id| id == bundle_id)
            .map(|idx| idx + 1)
    }

    /// Toggle pin state for `bundle_id` and return the new pinned state.
    pub fn toggle_pin(&mut self, bundle_id: &str) -> bool {
        if bundle_id.is_empty() {
            return false;
        }
        if let Some(pos) = self.pinned.iter().position(|id| id == bundle_id) {
            self.pinned.remove(pos);
            false
        } else {
            self.pinned.push(bundle_id.to_string());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_pin_adds_and_removes() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.is_pinned("com.apple.Safari"));
        assert_eq!(cfg.pin_number("com.apple.Safari"), None);
        assert!(cfg.toggle_pin("com.apple.Safari"));
        assert!(cfg.is_pinned("com.apple.Safari"));
        assert_eq!(cfg.pin_number("com.apple.Safari"), Some(1));
        assert!(cfg.toggle_pin("com.apple.Terminal"));
        assert_eq!(cfg.pin_number("com.apple.Terminal"), Some(2));
        assert!(!cfg.toggle_pin("com.apple.Safari"));
        assert!(!cfg.is_pinned("com.apple.Safari"));
        assert_eq!(cfg.pin_number("com.apple.Terminal"), Some(1));
    }

    #[test]
    fn roundtrip_toml() {
        let mut cfg = AppConfig::default();
        cfg.toggle_pin("com.apple.Safari");
        cfg.theme.background = "#112233".to_string();

        let toml_str = toml::to_string_pretty(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn parses_octox_theme_with_extra_fields() {
        let raw = r##"
pinned = ["com.apple.Safari", "com.apple.Terminal"]

[theme]
background = "#101010"
border = "#202020"
selection_bg = "#303030"
text = "#eeeeee"
text_muted = "#cccccc"
text_dim = "#888888"
slot = "#00ff00"
args = "#0000ff"
category = "#ff00ff"
"##;
        let cfg: AppConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.pinned, vec!["com.apple.Safari", "com.apple.Terminal"]);
        let resolved = cfg.theme.resolve();
        assert_eq!(resolved.background, Color32::from_rgb(0x10, 0x10, 0x10));
        assert_eq!(resolved.border, Color32::from_rgb(0x20, 0x20, 0x20));
        assert_eq!(resolved.selection_bg, Color32::from_rgb(0x30, 0x30, 0x30));
        assert_eq!(resolved.text, Color32::from_rgb(0xee, 0xee, 0xee));
        assert_eq!(resolved.text_dim, Color32::from_rgb(0x88, 0x88, 0x88));
        assert_eq!(resolved.slot, Color32::from_rgb(0x00, 0xff, 0x00));
    }

    #[test]
    fn invalid_hex_falls_back_to_default() {
        let mut theme = ThemeConfig::default();
        theme.background = "not-a-color".to_string();
        let resolved = theme.resolve();
        assert_eq!(resolved.background, Color32::from_rgb(26, 27, 38));
    }

    #[test]
    fn default_path_uses_dot_config() {
        let path = AppConfig::default_path().expect("home dir should exist");
        assert!(path.ends_with(".config/octo-switch/config.toml"));
    }

    #[test]
    fn load_or_create_from_creates_default_file_when_missing() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "octo_switch_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cfg_path = tmp_dir.join("octo-switch").join("config.toml");
        assert!(!cfg_path.exists());

        let created = AppConfig::load_or_create_from(&cfg_path);
        assert!(cfg_path.exists());
        assert_eq!(created, AppConfig::default());

        let raw = fs::read_to_string(&cfg_path).unwrap();
        let parsed: AppConfig = toml::from_str(&raw).unwrap();
        assert_eq!(parsed, AppConfig::default());

        // Existing modified config is preserved on subsequent load_or_create_from calls
        let mut modified = parsed;
        modified.toggle_pin("com.apple.Safari");
        modified.theme.background = "#000000".to_string();
        modified.save_to(&cfg_path).unwrap();

        let reloaded = AppConfig::load_or_create_from(&cfg_path);
        assert_eq!(reloaded, modified);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
