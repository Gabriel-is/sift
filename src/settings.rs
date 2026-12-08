//! What trees remembers between runs, as JSON in the config folder
//! (%APPDATA%\trees on Windows, ~/.config/trees on Linux).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::entries::Sort;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Grid,
    Details,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    /// Theme name (Theme::all); empty = Dark or Light from `dark`.
    pub theme: String,
    pub view: ViewMode,
    /// Tile width in the grid (Ctrl+wheel changes it).
    pub tile: f32,
    pub sort: Sort,
    pub show_hidden: bool,
    pub show_extensions: bool,
    pub preview_pane: bool,
    pub pane_width: f32,
    pub sidebar_width: f32,
    /// Hover previews play with sound from the start.
    pub hover_sound: bool,
    /// Hover previews at all (off = still thumbnails only).
    pub hover_play: bool,
    pub pinned: Vec<PathBuf>,
    /// Named sets of folders that open together as tabs ("Work", "Videos").
    pub groups: Vec<Group>,
    /// Download updates in the background and install them when trees closes.
    pub auto_update: bool,
    /// Offer pre-releases too (all trees releases are pre-releases for now).
    pub update_prerelease: bool,
    pub recent: Vec<PathBuf>,
    /// Folders open in tabs when trees closed.
    pub tabs: Vec<PathBuf>,
    pub details_cols: [f32; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Group {
    pub name: String,
    pub paths: Vec<PathBuf>,
}

/// Move item `from` to sit where item `to` is (drag to reorder).
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from < v.len() && to < v.len() && from != to {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            theme: String::new(),
            view: ViewMode::Grid,
            tile: 168.0,
            sort: Sort::default(),
            show_hidden: false,
            show_extensions: true,
            preview_pane: true,
            pane_width: 340.0,
            sidebar_width: 210.0,
            hover_sound: false,
            hover_play: true,
            pinned: Vec::new(),
            groups: Vec::new(),
            auto_update: true,
            update_prerelease: true,
            recent: Vec::new(),
            tabs: Vec::new(),
            details_cols: [170.0, 150.0, 90.0],
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("TREES_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    let dir = base.join("trees");
    migrate_from_sift(&base.join("sift"), &dir);
    dir
}

/// trees was called sift: the first run copies the old config folder
/// (settings, scans, notes) into the new one. The old folder stays.
fn migrate_from_sift(old: &Path, new: &Path) {
    if new.exists() || !old.is_dir() {
        return;
    }
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let t = to.join(e.file_name());
            if e.file_type()?.is_dir() { copy(&e.path(), &t)?; } else { std::fs::copy(e.path(), t)?; }
        }
        Ok(())
    }
    let _ = copy(old, new);
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(config_dir().join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = dir.join("settings.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, dir.join("settings.json"));
            }
        }
    }

    pub fn remember_recent(&mut self, p: &std::path::Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(12);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn move_item_reorders() {
        let mut v = vec!['a', 'b', 'c', 'd'];
        super::move_item(&mut v, 0, 2);
        assert_eq!(v, ['b', 'c', 'a', 'd']);
        super::move_item(&mut v, 3, 0);
        assert_eq!(v, ['d', 'b', 'c', 'a']);
        super::move_item(&mut v, 9, 0);
        assert_eq!(v.len(), 4);
    }

    #[test]
    fn groups_survive_a_save() {
        let mut s = super::Settings::default();
        s.groups.push(super::Group { name: "Work".into(), paths: vec!["/a".into(), "/b".into()] });
        let back: super::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.groups, s.groups);
    }

    use super::*;

    #[test]
    fn unknown_and_missing_fields_fall_back() {
        let s: Settings = serde_json::from_str(r#"{"dark": false, "future_field": 3}"#).unwrap();
        assert!(!s.dark);
        assert_eq!(s.tile, 168.0);
        let mut s = Settings::default();
        for i in 0..20 {
            s.remember_recent(std::path::Path::new(&format!("/d{i}")));
        }
        s.remember_recent(std::path::Path::new("/d5"));
        assert_eq!(s.recent.len(), 12);
        assert_eq!(s.recent[0], PathBuf::from("/d5"));
    }
}
