use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Persisted user preferences for `octo-switch` (pinned apps).
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppCache {
    pub pinned_bundle_ids: Vec<String>,
}

impl AppCache {
    /// Returns `~/.config/octo-switch/cache.json`.
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("octo-switch").join("cache.json"))
    }

    /// Load cache from `path`, returning `AppCache::default()` if missing or invalid.
    pub fn load_from(path: &PathBuf) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&contents).unwrap_or_default()
    }

    /// Load from the default config path.
    pub fn load() -> Self {
        Self::default_path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    /// Save cache to `path`, creating parent directories if needed.
    pub fn save_to(&self, path: &PathBuf) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)
    }

    /// Save to the default config path.
    pub fn save(&self) {
        if let Some(path) = Self::default_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn is_pinned(&self, bundle_id: &str) -> bool {
        !bundle_id.is_empty() && self.pinned_bundle_ids.iter().any(|id| id == bundle_id)
    }

    /// Returns the 1-based pin number for `bundle_id`, if pinned.
    pub fn pin_number(&self, bundle_id: &str) -> Option<usize> {
        if bundle_id.is_empty() {
            return None;
        }
        self.pinned_bundle_ids
            .iter()
            .position(|id| id == bundle_id)
            .map(|idx| idx + 1)
    }

    /// Toggle pin state for `bundle_id` and return the new pinned state.
    pub fn toggle_pin(&mut self, bundle_id: &str) -> bool {
        if bundle_id.is_empty() {
            return false;
        }
        if let Some(pos) = self.pinned_bundle_ids.iter().position(|id| id == bundle_id) {
            self.pinned_bundle_ids.remove(pos);
            false
        } else {
            self.pinned_bundle_ids.push(bundle_id.to_string());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_pin_adds_and_removes() {
        let mut cache = AppCache::default();
        assert!(!cache.is_pinned("com.apple.Safari"));
        assert_eq!(cache.pin_number("com.apple.Safari"), None);
        assert!(cache.toggle_pin("com.apple.Safari"));
        assert!(cache.is_pinned("com.apple.Safari"));
        assert_eq!(cache.pin_number("com.apple.Safari"), Some(1));
        assert!(cache.toggle_pin("com.apple.Terminal"));
        assert_eq!(cache.pin_number("com.apple.Terminal"), Some(2));
        assert!(!cache.toggle_pin("com.apple.Safari"));
        assert!(!cache.is_pinned("com.apple.Safari"));
        assert_eq!(cache.pin_number("com.apple.Terminal"), Some(1));
    }

    #[test]
    fn roundtrip_json() {
        let mut cache = AppCache::default();
        cache.toggle_pin("com.apple.Terminal");
        let json = serde_json::to_string(&cache).unwrap();
        let decoded: AppCache = serde_json::from_str(&json).unwrap();
        assert_eq!(cache, decoded);
    }
}
