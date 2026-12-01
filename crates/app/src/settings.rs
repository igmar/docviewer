//! Persisted settings: recent files and view preferences, stored as JSON in
//! the platform config directory.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 10;

/// View preferences. The frontend owns their meaning; Rust only clamps and
/// persists them. Mirrored by `ViewSettings` in ui/src/types.ts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewSettings {
    /// "system", "light" or "dark".
    pub theme: String,
    pub zoom: f64,
    pub outline: bool,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self { theme: "system".into(), zoom: 1.0, outline: true }
    }
}

impl ViewSettings {
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(0.5, 3.0) } else { 1.0 };
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub recent: Vec<PathBuf>,
    pub view: ViewSettings,
    /// Opt-in local renderers (crate::tools); all off by default.
    pub tools: crate::tools::ToolSettings,
}

impl Settings {
    /// Missing or unreadable settings fall back to defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(|mut s| {
                s.view = s.view.sanitized();
                s.recent.truncate(MAX_RECENT);
                s
            })
            .unwrap_or_default()
    }

    /// Write atomically (temp file + rename) so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn push_recent(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_is_deduplicated_most_recent_first_and_capped() {
        let mut s = Settings::default();
        for i in 0..12 {
            s.push_recent(Path::new(&format!("/d/{i}.md")));
        }
        s.push_recent(Path::new("/d/5.md"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], Path::new("/d/5.md"));
        assert_eq!(s.recent.iter().filter(|p| *p == Path::new("/d/5.md")).count(), 1);
    }

    #[test]
    fn round_trip_and_garbage_tolerance() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("sub/settings.json");
        let mut s = Settings::default();
        s.push_recent(Path::new("/a.adoc"));
        s.view.zoom = 1.25;
        s.save(&f).unwrap();
        assert_eq!(Settings::load(&f), s);
        std::fs::write(&f, b"{not json").unwrap();
        assert_eq!(Settings::load(&f), Settings::default());
        std::fs::write(&f, br#"{"view":{"theme":"neon","zoom":99}}"#).unwrap();
        let v = Settings::load(&f).view;
        assert_eq!((v.theme.as_str(), v.zoom, v.outline), ("system", 3.0, true));
    }
}
