//! One browser tab: where it is, its history, what's listed, what's selected.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use eframe::egui;

use crate::entries::{self, Entry, Sort};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Folder(PathBuf),
    /// "This PC": drives and the standard folders.
    Computer,
}

impl Location {
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Location::Folder(p) => Some(p),
            Location::Computer => None,
        }
    }

    pub fn title(&self) -> String {
        match self {
            Location::Computer => "This PC".into(),
            Location::Folder(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabView {
    Files,
    Space,
}

/// A search through subfolders, running on its own thread.
pub struct Search {
    pub query: String,
    pub rx: Receiver<Vec<Entry>>,
    pub cancel: Arc<AtomicBool>,
    pub done: Arc<AtomicBool>,
    pub scanned: Arc<std::sync::atomic::AtomicU64>,
    pub took_ms: Arc<std::sync::atomic::AtomicU64>,
    pub capped: Arc<AtomicBool>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Rename {
    pub path: PathBuf,
    pub text: String,
    /// Select the name without its extension on the first frame.
    pub fresh: bool,
}

pub struct Tab {
    pub loc: Location,
    pub back: Vec<Location>,
    pub forward: Vec<Location>,
    pub view: TabView,
    /// Everything in the folder (or search results), sorted.
    pub entries: Vec<Entry>,
    /// Indices into `entries` that are shown (hidden files and filter applied).
    pub visible: Vec<usize>,
    pub error: Option<String>,
    pub loading: Option<Receiver<std::io::Result<Vec<Entry>>>>,
    pub selected: HashSet<PathBuf>,
    /// Index into `visible` where a Shift-selection starts.
    pub anchor: Option<usize>,
    /// Keyboard focus (index into `visible`).
    pub focus: Option<usize>,
    pub filter: String,
    pub search: Option<Search>,
    pub rename: Option<Rename>,
    pub scroll_to: Option<usize>,
    /// Paths to select once the next listing arrives (after paste, new folder).
    pub select_after_load: Vec<PathBuf>,
    pub rename_after_load: Option<PathBuf>,
    watcher: Option<notify::RecommendedWatcher>,
    dirty: Arc<AtomicBool>,
    pub dirty_since: Option<f64>,
    /// Rubber-band selection start (screen position).
    pub band: Option<egui::Pos2>,
    pub type_ahead: (String, f64),
    /// Back-stack depth at which Back returns to the space screens (set when
    /// a space screen sent you to a file).
    pub space_return: Option<usize>,
}

impl Tab {
    pub fn new(loc: Location) -> Tab {
        Tab {
            loc,
            back: Vec::new(),
            forward: Vec::new(),
            view: TabView::Files,
            entries: Vec::new(),
            visible: Vec::new(),
            error: None,
            loading: None,
            selected: HashSet::new(),
            anchor: None,
            focus: None,
            filter: String::new(),
            search: None,
            rename: None,
            scroll_to: None,
            select_after_load: Vec::new(),
            rename_after_load: None,
            watcher: None,
            dirty: Arc::new(AtomicBool::new(false)),
            dirty_since: None,
            band: None,
            type_ahead: (String::new(), 0.0),
            space_return: None,
        }
    }

    pub fn title(&self) -> String {
        if let Some(s) = &self.search {
            return format!("Search: {}", s.query);
        }
        self.loc.title()
    }

    /// Read the folder on a background thread (slow drives and network
    /// shares don't freeze the window), and watch it for changes.
    pub fn reload(&mut self, ctx: &egui::Context) {
        self.search = None;
        let Some(dir) = self.loc.folder().map(Path::to_path_buf) else {
            self.entries.clear();
            self.visible.clear();
            self.error = None;
            self.watcher = None;
            return;
        };
        let (tx, rx) = channel();
        let c = ctx.clone();
        let d = dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(entries::list_dir(&d));
            c.request_repaint();
        });
        self.loading = Some(rx);
        self.watch(&dir, ctx);
    }

    fn watch(&mut self, dir: &Path, ctx: &egui::Context) {
        use notify::Watcher;
        let dirty = self.dirty.clone();
        let c = ctx.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if !matches!(ev.kind, notify::EventKind::Access(_)) {
                    dirty.store(true, Ordering::Relaxed);
                    c.request_repaint_after(std::time::Duration::from_millis(350));
                }
            }
        });
        self.watcher = w.ok().and_then(|mut w| w.watch(dir, notify::RecursiveMode::NonRecursive).ok().map(|_| w));
    }

    /// Pick up a finished listing, and reload after the folder changed
    /// (debounced, so a big copy doesn't reload on every file).
    pub fn poll(&mut self, ctx: &egui::Context, sort: Sort, show_hidden: bool, now: f64) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.loading {
            if let Ok(res) = rx.try_recv() {
                self.loading = None;
                match res {
                    Ok(mut v) => {
                        entries::sort_entries(&mut v, sort);
                        self.entries = v;
                        self.error = None;
                    }
                    Err(e) => {
                        self.entries.clear();
                        self.error = Some(friendly_io(&e));
                    }
                }
                self.refilter(show_hidden);
                let keep: HashSet<PathBuf> = self.entries.iter().map(|e| e.path.clone()).collect();
                self.selected.retain(|p| keep.contains(p));
                if !self.select_after_load.is_empty() {
                    self.selected = self.select_after_load.drain(..).filter(|p| keep.contains(p)).collect();
                    if let Some(first) = self.visible.iter().position(|&i| self.selected.contains(&self.entries[i].path)) {
                        self.focus = Some(first);
                        self.anchor = Some(first);
                        self.scroll_to = Some(first);
                    }
                }
                if let Some(p) = self.rename_after_load.take() {
                    if keep.contains(&p) {
                        self.start_rename(&p);
                    }
                }
                if self.focus.is_some_and(|f| f >= self.visible.len()) {
                    self.focus = None;
                }
                changed = true;
            }
        }
        if let Some(s) = &mut self.search {
            let mut got = false;
            while let Ok(batch) = s.rx.try_recv() {
                self.entries.extend(batch);
                got = true;
            }
            if got {
                entries::sort_entries(&mut self.entries, sort);
                self.refilter(show_hidden);
                changed = true;
            }
        }
        if self.dirty.swap(false, Ordering::Relaxed) {
            self.dirty_since.get_or_insert(now);
        }
        if let Some(t) = self.dirty_since {
            if now - t > 0.3 && self.loading.is_none() && self.search.is_none() {
                self.dirty_since = None;
                self.reload(ctx);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        changed
    }

    pub fn refilter(&mut self, show_hidden: bool) {
        let searching = self.search.is_some();
        self.visible = (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                (show_hidden || !e.hidden) && (searching || self.filter.is_empty() || entries::matches_filter(&e.name, &self.filter))
            })
            .collect();
    }

    pub fn resort(&mut self, sort: Sort, show_hidden: bool) {
        entries::sort_entries(&mut self.entries, sort);
        self.refilter(show_hidden);
    }

    pub fn go(&mut self, loc: Location, ctx: &egui::Context) {
        if loc == self.loc && self.search.is_none() {
            return;
        }
        let old = std::mem::replace(&mut self.loc, loc);
        // Coming back up selects the folder we came from, like Explorer.
        let came_from = old.folder().map(Path::to_path_buf);
        self.back.push(old);
        self.forward.clear();
        self.after_move(ctx, came_from);
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty() || self.view == TabView::Space
    }

    pub fn go_back(&mut self, ctx: &egui::Context) {
        // Back from the space screens is the folder you came from.
        if self.view == TabView::Space {
            self.view = TabView::Files;
            return;
        }
        // Back to the space screen you jumped from (Show on a duplicate, a big file...).
        let to_space = self.space_return.is_some_and(|n| n == self.back.len());
        if let Some(l) = self.back.pop() {
            if to_space {
                self.space_return = None;
                self.view = TabView::Space;
            }
            let old = std::mem::replace(&mut self.loc, l);
            let came_from = old.folder().map(Path::to_path_buf);
            self.forward.push(old);
            self.after_move(ctx, came_from);
        }
    }

    pub fn go_forward(&mut self, ctx: &egui::Context) {
        if let Some(l) = self.forward.pop() {
            self.view = TabView::Files;
            let old = std::mem::replace(&mut self.loc, l);
            self.back.push(old);
            self.after_move(ctx, None);
        }
    }

    pub fn go_up(&mut self, ctx: &egui::Context) {
        match &self.loc {
            Location::Folder(p) => match p.parent() {
                Some(parent) => self.go(Location::Folder(parent.to_path_buf()), ctx),
                None => self.go(Location::Computer, ctx),
            },
            Location::Computer => {}
        }
    }

    fn after_move(&mut self, ctx: &egui::Context, came_from: Option<PathBuf>) {
        self.selected.clear();
        self.anchor = None;
        self.focus = None;
        self.filter.clear();
        self.rename = None;
        self.entries.clear();
        self.visible.clear();
        self.scroll_to = Some(0);
        if let (Some(from), Some(here)) = (came_from, self.loc.folder()) {
            if from.parent() == Some(here) {
                self.select_after_load = vec![from];
            }
        }
        self.reload(ctx);
    }

    pub fn visible_entry(&self, vi: usize) -> Option<&Entry> {
        self.visible.get(vi).and_then(|&i| self.entries.get(i))
    }

    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.visible.iter().map(|&i| &self.entries[i]).filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected_entries().into_iter().map(|e| e.path.clone()).collect()
    }

    /// Click selection with Ctrl / Shift, the way Explorer does it.
    pub fn click(&mut self, vi: usize, ctrl: bool, shift: bool) {
        let Some(path) = self.visible_entry(vi).map(|e| e.path.clone()) else { return };
        if shift {
            let a = self.anchor.unwrap_or(vi);
            let (lo, hi) = if a <= vi { (a, vi) } else { (vi, a) };
            if !ctrl {
                self.selected.clear();
            }
            for i in lo..=hi {
                if let Some(e) = self.visible_entry(i) {
                    self.selected.insert(e.path.clone());
                }
            }
        } else if ctrl {
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(vi);
        } else {
            self.selected.clear();
            self.selected.insert(path);
            self.anchor = Some(vi);
        }
        self.focus = Some(vi);
    }

    /// Keyboard move: select the new spot (or extend with Shift).
    pub fn move_focus(&mut self, to: usize, shift: bool) {
        if self.visible.is_empty() {
            return;
        }
        let to = to.min(self.visible.len() - 1);
        if shift {
            let a = self.anchor.unwrap_or(self.focus.unwrap_or(to));
            self.anchor = Some(a);
            self.selected.clear();
            let (lo, hi) = if a <= to { (a, to) } else { (to, a) };
            for i in lo..=hi {
                if let Some(e) = self.visible_entry(i) {
                    self.selected.insert(e.path.clone());
                }
            }
            self.focus = Some(to);
        } else {
            self.click(to, false, false);
        }
        self.scroll_to = Some(to);
    }

    pub fn select_all(&mut self) {
        self.selected = self.visible.iter().map(|&i| self.entries[i].path.clone()).collect();
    }

    pub fn invert_selection(&mut self) {
        let all: HashSet<PathBuf> = self.visible.iter().map(|&i| self.entries[i].path.clone()).collect();
        self.selected = all.difference(&self.selected).cloned().collect();
    }

    pub fn start_rename(&mut self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.rename = Some(Rename { path: path.to_path_buf(), text: name, fresh: true });
        self.selected = [path.to_path_buf()].into();
        if let Some(vi) = self.visible.iter().position(|&i| self.entries[i].path == path) {
            self.focus = Some(vi);
            self.scroll_to = Some(vi);
        }
    }

    /// Type-ahead: typing a name's first letters jumps to it.
    pub fn type_ahead(&mut self, text: &str, now: f64) {
        if now - self.type_ahead.1 > 1.0 {
            self.type_ahead.0.clear();
        }
        self.type_ahead.0.push_str(&text.to_lowercase());
        self.type_ahead.1 = now;
        let q = self.type_ahead.0.clone();
        let start = self.focus.map(|f| if q.chars().count() == 1 { f + 1 } else { f }).unwrap_or(0);
        let n = self.visible.len();
        for k in 0..n {
            let vi = (start + k) % n;
            if self.visible_entry(vi).is_some_and(|e| e.name.to_lowercase().starts_with(&q)) {
                self.move_focus(vi, false);
                return;
            }
        }
    }

    /// Show a fixed list of files (a finished "search" nobody typed).
    pub fn show_list(&mut self, title: String, list: Vec<Entry>) {
        let (_tx, rx) = channel();
        let n = list.len() as u64;
        self.entries = list;
        self.search = Some(Search {
            query: title,
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            done: Arc::new(AtomicBool::new(true)),
            scanned: Arc::new(std::sync::atomic::AtomicU64::new(n)),
            took_ms: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            capped: Arc::new(AtomicBool::new(false)),
        });
    }

    /// Search this folder and everything below it, or every drive (`roots`)
    /// on This PC. See `search.rs`.
    pub fn start_search(&mut self, query: String, ctx: &egui::Context, roots: &[PathBuf]) {
        let scope = self.loc.folder().map(Path::to_path_buf);
        if scope.is_none() && roots.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let p = crate::search::start(&query, scope, roots, tx, cancel.clone(), ctx.clone());
        self.entries.clear();
        self.visible.clear();
        self.selected.clear();
        self.focus = None;
        self.error = None;
        self.search = Some(Search { query, rx, cancel, done: p.done, scanned: p.scanned, took_ms: p.took_ms, capped: p.capped });
    }
}

pub fn friendly_io(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "You don't have permission to open this folder.".into(),
        std::io::ErrorKind::NotFound => "This folder doesn't exist (anymore).".into(),
        _ => format!("Couldn't open this folder: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::Kind;

    fn tab_with(names: &[&str]) -> Tab {
        let mut t = Tab::new(Location::Computer);
        t.entries = names
            .iter()
            .map(|n| Entry {
                path: PathBuf::from(format!("/x/{n}")),
                name: n.to_string(),
                is_dir: false,
                size: 1,
                modified: None,
                created: None,
                hidden: n.starts_with('.'),
                readonly: false,
                is_link: false,
                ext: String::new(),
                kind: Kind::Other,
            })
            .collect();
        t.refilter(false);
        t
    }

    #[test]
    fn click_ctrl_shift_selection() {
        let mut t = tab_with(&["a", "b", "c", "d", "e"]);
        t.click(1, false, false);
        t.click(3, false, true);
        let mut s: Vec<_> = t.selected_paths().into_iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        s.sort();
        assert_eq!(s, ["b", "c", "d"]);
        t.click(0, true, false);
        assert_eq!(t.selected.len(), 4);
        t.click(0, true, false);
        assert_eq!(t.selected.len(), 3);
        t.invert_selection();
        assert_eq!(t.selected.len(), 2);
    }

    #[test]
    fn hidden_and_filter() {
        let mut t = tab_with(&[".git", "alpha", "beta"]);
        assert_eq!(t.visible.len(), 2);
        t.refilter(true);
        assert_eq!(t.visible.len(), 3);
        t.filter = "al".into();
        t.refilter(true);
        assert_eq!(t.visible.len(), 1);
    }

    #[test]
    fn type_ahead_finds_names() {
        let mut t = tab_with(&["apple", "banana", "blueberry", "cherry"]);
        t.type_ahead("b", 0.0);
        assert_eq!(t.focus, Some(1));
        t.type_ahead("l", 0.2);
        assert_eq!(t.focus, Some(2));
        t.type_ahead("c", 5.0);
        assert_eq!(t.focus, Some(3));
    }

    #[test]
    fn shift_arrows_extend() {
        let mut t = tab_with(&["a", "b", "c", "d"]);
        t.move_focus(1, false);
        t.move_focus(2, true);
        t.move_focus(3, true);
        assert_eq!(t.selected.len(), 3);
        t.move_focus(0, false);
        assert_eq!(t.selected.len(), 1);
    }
}
