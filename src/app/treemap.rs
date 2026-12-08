//! The tree map (right-click a folder → Tree map): a horizontal icicle of
//! the folder, children in proportion to their size (or file count),
//! colored by the type of file that fills them. Click a folder to zoom in,
//! the left column or the path at the top to go back out. The panel on the
//! right shows the selected block with what can be done about it: open,
//! show, estimate compression, recycle (asks first; Undo works).
//!
//! The data is the space scan's size tree: an existing scan that covers the
//! folder when there is one, else the folder is scanned (and that scan is
//! kept for the space screens too). Also here: compression estimates
//! (`compress.rs`) as a card and as a small window.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke};

use super::*;
use crate::compress;
use crate::folderinfo;
use crate::space::scan::{self, ScanJob, ScanResult};
use crate::space::view::SpaceState;
use crate::treemap::{self as tmap, MixCache, KINDS};

/// Columns shown at once, the shortest block drawn, and the most blocks.
const MAX_DEPTH: usize = 6;
const MIN_H: f32 = 2.0;
const MAX_BLOCKS: usize = 6000;

#[derive(Default)]
pub struct TreeMapUi {
    /// The folder the map was opened on.
    pub root: Option<PathBuf>,
    /// Zoomed into: names below `root`.
    pub zoom: Vec<String>,
    /// The selected block: names below `root` (None: the zoomed folder).
    pub sel: Option<Vec<String>>,
    pub by_count: bool,
    /// Our own scan, when no space scan covers the folder.
    pub job: Option<Arc<ScanJob>>,
    pub failed: bool,
    pub mixes: MixCache,
    /// The block a right-click menu is open for.
    pub menu: Option<Vec<String>>,
}

impl TreeMapUi {
    pub fn open(&mut self, p: PathBuf) {
        if self.root.as_ref() != Some(&p) {
            if let Some(j) = self.job.take() {
                j.cancel.store(true, Ordering::Relaxed);
            }
            *self = TreeMapUi { by_count: self.by_count, ..TreeMapUi::default() };
            self.root = Some(p);
        }
    }

    /// Recycled paths leave every scan tree (and the selection).
    pub fn forget(&mut self, paths: &[PathBuf], space: &mut SpaceState) {
        for p in paths {
            space.removed(p);
            for r in space.cache.values_mut() {
                if let Ok(rel) = p.strip_prefix(&r.root) {
                    let names = names_of(rel);
                    r.tree.remove(&names);
                }
            }
            if let Some(root) = &self.root {
                if let Ok(rel) = p.strip_prefix(root) {
                    let names = names_of(rel);
                    if self.sel.as_ref().is_some_and(|s| s.starts_with(&names)) {
                        self.sel = None;
                    }
                    if self.zoom.starts_with(&names) && !names.is_empty() {
                        self.zoom.truncate(names.len() - 1);
                    }
                }
            }
        }
        self.mixes.clear();
    }
}

fn names_of(rel: &Path) -> Vec<String> {
    rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()
}

/// A scan holding `root`, and the names from that scan's root down to it.
fn covering<'a>(space: &'a SpaceState, root: &Path) -> Option<(&'a ScanResult, Vec<String>)> {
    for r in space.result.iter().chain(space.cache.values()) {
        let Ok(rel) = root.strip_prefix(&r.root) else { continue };
        let names = names_of(rel);
        if r.tree.at(&names).is_some_and(|n| n.is_dir && !n.denied) {
            return Some((r, names));
        }
    }
    None
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn kind_name(k: crate::entries::Kind) -> &'static str {
    folderinfo::kind_label(k)
}

/// The selected block, copied out of the scan for the side panel.
struct SelInfo {
    full: PathBuf,
    name: String,
    size: u64,
    files: u64,
    newest: i64,
    is_dir: bool,
    /// A real file or folder (not "N smaller files", not the unreadable part).
    real: bool,
    /// Percent of its folder.
    share: Option<f64>,
    mix: tmap::Mix,
    /// Biggest children: (name, bytes, files, folder, lumped small files).
    kids: Vec<(String, u64, u64, bool, bool)>,
    junk_reason: Option<String>,
    junk_inside: usize,
    dupe: bool,
    /// The folder the map is zoomed to (can't be recycled from here).
    top: bool,
}

/// What a click or the menu asked for.
enum Ev {
    Zoom(Vec<String>),
    Select(Vec<String>),
    Up,
    Open(PathBuf),
    Reveal(PathBuf),
    Recycle(PathBuf, u64),
    Subtree(PathBuf),
    Ask(PathBuf),
    Estimate(PathBuf),
}

impl App {
    pub fn tree_map_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme;
        let Some(root) = self.tm.root.clone() else {
            self.tab().view = TabView::Files;
            return;
        };
        // Our own scan: pick it up when it's done.
        if let Some(j) = self.tm.job.clone() {
            if j.done.load(Ordering::Acquire) {
                self.tm.job = None;
                match j.result.lock().unwrap().take() {
                    Some(r) => {
                        let copy = r.clone();
                        std::thread::spawn(move || {
                            let _ = crate::space::view::save_scan(&copy);
                        });
                        self.space.cache.insert(r.root.clone(), r);
                        self.tm.mixes.clear();
                    }
                    None => self.tm.failed = true,
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        let have = covering(&self.space, &root).is_some();
        if !have && self.tm.job.is_none() && !self.tm.failed {
            // A saved scan of exactly this folder opens at once; else scan it.
            match crate::space::view::load_scan(&root) {
                Some(r) => {
                    self.space.cache.insert(r.root.clone(), r);
                }
                None => self.tm.job = Some(scan::start(root.clone(), None)),
            }
        }

        ui.add_space(6.0);
        let mut ev: Option<Ev> = None;
        let title = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string());
        // Header: the path you're zoomed to (click to go back out), the toggle, back.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tree map").size(19.0).strong().color(th.text));
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut crumbs = vec![(truncate(&title, 28), Vec::new())];
            for i in 0..self.tm.zoom.len() {
                crumbs.push((truncate(&self.tm.zoom[i], 24), self.tm.zoom[..=i].to_vec()));
            }
            // Long paths: keep the first and the last few.
            let skip = crumbs.len().saturating_sub(5);
            for (i, (label, names)) in crumbs.iter().enumerate() {
                if i > 0 && i <= skip {
                    if i == 1 {
                        ui.label(RichText::new("›  …").color(th.text_faint));
                    }
                    continue;
                }
                if i > 0 {
                    ui.label(RichText::new("›").color(th.text_faint));
                }
                let last = i + 1 == crumbs.len();
                let b = egui::Button::new(RichText::new(label).color(if last { th.text } else { th.text_weak })).frame(false);
                if ui.add(b).clicked() && !last {
                    ev = Some(Ev::Zoom(names.clone()));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui.button("Back to files").clicked() {
                    self.tab().view = TabView::Files;
                }
                let by_count = self.tm.by_count;
                if ui.selectable_label(by_count, "By count").on_hover_text("Blocks sized and colored by how many files").clicked() && !by_count {
                    self.tm.by_count = true;
                }
                if ui.selectable_label(!by_count, "By size").on_hover_text("Blocks sized and colored by how much space").clicked() && by_count {
                    self.tm.by_count = false;
                }
            });
        });
        ui.add_space(6.0);

        let Some((r, base)) = covering(&self.space, &root) else {
            // Scanning (or it failed).
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                if let Some(j) = &self.tm.job {
                    ui.spinner();
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("Measuring {title}…")).size(16.0).color(th.text));
                    ui.label(RichText::new(format!("{} files, {} so far", folderinfo::group(j.files.load(Ordering::Relaxed)), crate::entries::human_size(j.bytes.load(Ordering::Relaxed)))).color(th.text_weak));
                    ui.add_space(8.0);
                    if ui.button("Stop").clicked() {
                        j.cancel.store(true, Ordering::Relaxed);
                    }
                } else {
                    ui.label(RichText::new("Couldn't measure this folder.").size(16.0).color(th.text));
                    if ui.button("Try again").clicked() {
                        self.tm.failed = false;
                    }
                }
            });
            return;
        };
        let scan_root = r.root.clone();
        // Reclaim spots from the scan's analysis: build junk, caches, duplicates.
        let root_node = r.tree.at(&base).expect("covering checked it");
        let mut zoom_names = base.clone();
        zoom_names.extend(self.tm.zoom.iter().cloned());
        let (zoom_node, zoom) = match r.tree.at(&zoom_names) {
            Some(n) if n.is_dir => (n, self.tm.zoom.clone()),
            _ => (root_node, Vec::new()),
        };
        let zoom_path = self.tm.zoom.iter().fold(root.clone(), |p, n| p.join(n));
        let junk: Vec<(&Path, &str)> = r.analysis.junk.iter().filter(|j| j.path.starts_with(&zoom_path)).map(|j| (j.path.as_path(), j.reason.as_ref())).collect();
        let dupes: std::collections::HashSet<&Path> = r.analysis.dupes.iter().flat_map(|d| d.paths.iter()).filter(|p| p.starts_with(&zoom_path)).map(PathBuf::as_path).collect();

        // Map on the left, details on the right.
        let avail = ui.available_size();
        let side_w = (avail.x * 0.32).clamp(240.0, 320.0);
        let map_w = (avail.x - side_w - 12.0).max(200.0);
        let legend_h = 26.0;
        let map_h = (avail.y - legend_h - 8.0).max(120.0);
        let by_count = self.tm.by_count;
        let mut hovered: Option<(Vec<u32>, Rect)> = None;
        let mut side_rect: Option<Rect> = None;
        let mut info: Option<SelInfo> = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let (mr, resp) = ui.allocate_exact_size(vec2(map_w, map_h), Sense::click());
                let p = ui.painter_at(mr);
                p.rect_filled(mr, CornerRadius::same(10), th.card);
                let inner = mr.shrink(4.0);
                let l = tmap::layout(zoom_node, inner, by_count, MAX_DEPTH, MIN_H, MAX_BLOCKS);
                let pointer = resp.hover_pos();
                let sel_rel: Option<Vec<String>> = self.tm.sel.as_ref().and_then(|s| s.strip_prefix(zoom.as_slice()).map(<[String]>::to_vec));
                let fill_t: f32 = if th.dark { 0.62 } else { 0.55 };
                for b in &l.blocks {
                    let n = b.node;
                    let kind = tmap::file_kind(n).or_else(|| if n.is_dir { tmap::dominant(&self.tm.mixes.get(n), by_count) } else { None });
                    let base_col = match kind {
                        _ if n.unseen => th.line,
                        _ if n.aggregate => blend(th.card, th.text_faint, 0.35),
                        Some(k) => icons::kind_color(k),
                        None => th.folder,
                    };
                    let is_hover = pointer.is_some_and(|q| b.rect.contains(q));
                    let col = blend(th.card, base_col, if is_hover { (fill_t + 0.2).min(1.0) } else { fill_t });
                    let rr = if b.rect.height() > 3.0 { b.rect.shrink2(vec2(1.0, 0.5)) } else { b.rect };
                    p.rect_filled(rr, CornerRadius::same(if rr.height() > 10.0 { 4 } else { 1 }), col);
                    // Reclaim spots stand out.
                    let names_rel = tmap::names(zoom_node, &b.path);
                    let full = names_rel.iter().fold(zoom_path.clone(), |p, x| p.join(x));
                    let reclaim = junk.iter().any(|(j, _)| *j == full.as_path()) || dupes.contains(full.as_path());
                    if reclaim && rr.height() > 4.0 {
                        p.rect_stroke(rr.shrink(1.0), CornerRadius::same(3), Stroke::new(2.0_f32, th.warn), egui::StrokeKind::Inside);
                    }
                    if sel_rel.as_ref().is_some_and(|s| *s == names_rel) {
                        p.rect_stroke(rr, CornerRadius::same(4), Stroke::new(2.0_f32, th.accent), egui::StrokeKind::Inside);
                    }
                    if rr.height() >= 18.0 && rr.width() > 44.0 {
                        let chars = ((rr.width() - 12.0) / 7.2).max(3.0) as usize;
                        let name = if n.unseen { "Not readable".to_string() } else { n.name.clone() };
                        p.text(rr.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, truncate(&name, chars), FontId::proportional(13.0), th.text);
                        if rr.height() >= 36.0 {
                            let v = if by_count { format!("{} files", folderinfo::group(n.files)) } else { crate::entries::human_size(n.size) };
                            p.text(rr.left_top() + vec2(6.0, 20.0), Align2::LEFT_TOP, v, FontId::proportional(12.5), th.text_weak);
                        }
                    }
                    if is_hover {
                        hovered = Some((b.path.clone(), b.rect));
                    }
                }
                if l.blocks.len() <= 1 && zoom_node.children.is_empty() {
                    p.text(inner.center(), Align2::CENTER_CENTER, "Empty folder", FontId::proportional(15.0), th.text_faint);
                }
                // Clicks: a folder zooms in, the left column goes back out.
                if let Some((path, _)) = &hovered {
                    let node = tmap::at(zoom_node, path).unwrap_or(zoom_node);
                    let mut names = zoom.clone();
                    names.extend(tmap::names(zoom_node, path));
                    let full = names.iter().fold(root.clone(), |p, x| p.join(x));
                    if resp.clicked() {
                        ev = Some(if path.is_empty() {
                            Ev::Up
                        } else if node.is_dir && !node.aggregate && !node.unseen && !node.children.is_empty() {
                            Ev::Zoom(names.clone())
                        } else {
                            Ev::Select(names.clone())
                        });
                    }
                    if resp.double_clicked() && !node.is_dir && !node.aggregate {
                        ev = Some(Ev::Open(full.clone()));
                    }
                    if resp.secondary_clicked() {
                        self.tm.menu = Some(names.clone());
                        self.tm.sel = Some(names.clone());
                    }
                    // Hover details.
                    let parent_v = if path.is_empty() { tmap::value(node, by_count) } else { tmap::at(zoom_node, &path[..path.len() - 1]).map(|p| tmap::value(p, by_count)).unwrap_or(1) };
                    let share = tmap::value(node, by_count) as f64 * 100.0 / parent_v.max(1) as f64;
                    let est = self.estimates.get(&vec![full.clone()]).and_then(|j| j.result());
                    let kind = tmap::file_kind(node).or_else(|| tmap::dominant(&self.tm.mixes.get(node), by_count));
                    let junk_reason = junk.iter().find(|(j, _)| *j == full.as_path()).map(|(_, r)| r.to_string());
                    let is_dupe = dupes.contains(full.as_path());
                    resp.clone().on_hover_ui_at_pointer(|ui| {
                        ui.set_max_width(320.0);
                        let name = if node.unseen { "Not readable (system files, no access)".to_string() } else { node.name.clone() };
                        ui.label(RichText::new(truncate(&name, 48)).strong());
                        ui.label(format!("{}  ·  {} file{}", crate::entries::human_size(node.size), folderinfo::group(node.files), if node.files == 1 { "" } else { "s" }));
                        if !path.is_empty() {
                            ui.label(RichText::new(format!("{share:.1}% of its folder")).color(th.text_weak));
                        }
                        if let Some(k) = kind {
                            ui.label(RichText::new(format!("Mostly {}", kind_name(k).to_lowercase())).color(th.text_weak));
                        }
                        if node.newest > 0 {
                            ui.label(RichText::new(format!("Last change {}", folderinfo::ago(node.newest, folderinfo::now_secs()))).color(th.text_weak));
                        }
                        if let Some(r) = junk_reason {
                            ui.label(RichText::new(format!("Reclaimable: {r}")).color(th.warn));
                        }
                        if is_dupe {
                            ui.label(RichText::new("Likely a duplicate").color(th.warn));
                        }
                        if let Some(e) = est {
                            ui.label(RichText::new(format!("Compressed: {}", e.headline())).color(th.text_weak));
                        }
                        if node.is_dir && !node.aggregate && !path.is_empty() {
                            ui.label(RichText::new("Click to zoom in").color(th.text_faint).small());
                        } else if path.is_empty() && !zoom.is_empty() {
                            ui.label(RichText::new("Click to go back out").color(th.text_faint).small());
                        }
                    });
                }
                if l.capped {
                    p.text(inner.right_bottom() - vec2(6.0, 6.0), Align2::RIGHT_BOTTOM, "Showing the biggest parts", FontId::proportional(12.0), th.text_faint);
                }
                // Right-click menu for the block.
                let menu_names = self.tm.menu.clone();
                resp.context_menu(|ui| {
                    let Some(names) = &menu_names else { return };
                    let full = names.iter().fold(root.clone(), |p, x| p.join(x));
                    let mut scan_names = base.clone();
                    scan_names.extend(names.iter().cloned());
                    let node = r.tree.at(&scan_names);
                    let real = node.is_some_and(|n| !n.aggregate && !n.unseen);
                    let is_dir = node.is_some_and(|n| n.is_dir);
                    if ui.add_enabled(real, egui::Button::new("Open")).clicked() {
                        ev = Some(Ev::Open(full.clone()));
                        ui.close_menu();
                    }
                    if ui.add_enabled(real, egui::Button::new("Show in folder")).clicked() {
                        ev = Some(Ev::Reveal(full.clone()));
                        ui.close_menu();
                    }
                    if is_dir && real && ui.button("Open whole subtree").clicked() {
                        ev = Some(Ev::Subtree(full.clone()));
                        ui.close_menu();
                    }
                    if ui.add_enabled(real, egui::Button::new("Compression estimate")).clicked() {
                        ev = Some(Ev::Estimate(full.clone()));
                        ui.close_menu();
                    }
                    if ui.add_enabled(real, egui::Button::new("Ask Claude about this")).clicked() {
                        ev = Some(Ev::Ask(full.clone()));
                        ui.close_menu();
                    }
                    ui.separator();
                    let can_recycle = real && !names.is_empty();
                    if ui.add_enabled(can_recycle, egui::Button::new("Move to Recycle Bin…")).clicked() {
                        ev = Some(Ev::Recycle(full.clone(), node.map(|n| n.size).unwrap_or(0)));
                        ui.close_menu();
                    }
                });
                // Legend.
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for k in KINDS.iter().skip(1) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (dr, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(dr.center(), 4.5, blend(th.card, icons::kind_color(*k), fill_t + 0.15));
                            ui.label(RichText::new(kind_name(*k)).color(th.text_weak).small());
                        });
                    }
                    let (dr, _) = ui.allocate_exact_size(vec2(12.0, 10.0), Sense::hover());
                    ui.painter().rect_stroke(dr, CornerRadius::same(2), Stroke::new(2.0_f32, th.warn), egui::StrokeKind::Inside);
                    ui.label(RichText::new("Could go").color(th.text_weak).small());
                });
            });
            ui.add_space(8.0);
            // Room for the details of the selected block (or the folder
            // zoomed to), drawn below once the scan isn't borrowed.
            let (sr, _) = ui.allocate_exact_size(vec2(side_w, map_h + legend_h), Sense::hover());
            side_rect = Some(sr);
            let sel_names = self.tm.sel.clone().filter(|s| s.starts_with(&zoom)).unwrap_or_else(|| zoom.clone());
            let mut scan_names = base.clone();
            scan_names.extend(sel_names.iter().cloned());
            if let Some(node) = r.tree.at(&scan_names) {
                let full = sel_names.iter().fold(root.clone(), |p, x| p.join(x));
                let parent = scan_names.split_last().and_then(|(_, rest)| r.tree.at(rest)).filter(|_| !sel_names.is_empty());
                let name = if sel_names.is_empty() {
                    title.clone()
                } else if node.unseen {
                    "Not readable".to_string()
                } else {
                    node.name.clone()
                };
                info = Some(SelInfo {
                    name,
                    size: node.size,
                    files: node.files,
                    newest: node.newest,
                    is_dir: node.is_dir,
                    real: !node.aggregate && !node.unseen,
                    share: parent.map(|p| tmap::value(node, by_count) as f64 * 100.0 / tmap::value(p, by_count).max(1) as f64),
                    mix: self.tm.mixes.get(node),
                    kids: node.children.iter().take(20).map(|k| (k.name.clone(), k.size, k.files, k.is_dir, k.aggregate)).collect(),
                    junk_reason: junk.iter().find(|(j, _)| *j == full.as_path()).map(|(_, r)| r.to_string()),
                    junk_inside: junk.iter().filter(|(j, _)| j.starts_with(&full) && *j != full.as_path()).count(),
                    dupe: dupes.contains(full.as_path()),
                    top: sel_names.is_empty(),
                    full,
                });
            }
        });
        let _ = (scan_root, hovered);
        if let (Some(sr), Some(info)) = (side_rect, info) {
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(sr), |ui| {
                egui::ScrollArea::vertical().id_salt("tm-side").auto_shrink([false, false]).show(ui, |ui| {
                    if let Some(e) = self.tree_map_details(ui, &info, by_count) {
                        ev = Some(e);
                    }
                });
            });
        }

        match ev {
            Some(Ev::Zoom(names)) => {
                self.tm.sel = Some(names.clone());
                self.tm.zoom = names;
            }
            Some(Ev::Select(names)) => self.tm.sel = Some(names),
            Some(Ev::Up) => {
                if self.tm.zoom.pop().is_some() {
                    self.tm.sel = Some(self.tm.zoom.clone());
                }
            }
            Some(Ev::Open(p)) => self.actions.push(Action::Open(p)),
            Some(Ev::Reveal(p)) => self.actions.push(Action::Reveal(p)),
            Some(Ev::Subtree(p)) => self.actions.push(Action::Subtree(p)),
            Some(Ev::Ask(p)) => self.actions.push(Action::AskClaude(vec![p])),
            Some(Ev::Estimate(p)) => {
                self.estimate(std::slice::from_ref(&p));
            }
            Some(Ev::Recycle(p, bytes)) => self.confirm = Some(Confirm::Recycle(vec![p], bytes)),
            None => {}
        }
    }

    /// The side panel: one block, its numbers, what could go, and actions.
    fn tree_map_details(&mut self, ui: &mut egui::Ui, i: &SelInfo, by_count: bool) -> Option<Ev> {
        let th = self.theme;
        let mut ev = None;
        let real = i.real;
        let full = i.full.as_path();
        // Copy: the block and its biggest children.
        let text = {
            let mut s = format!("{}\n{} in {} files\n", full.display(), crate::entries::human_size(i.size), folderinfo::group(i.files));
            for k in &i.kids {
                s.push_str(&format!("  {:>10}  {}\n", crate::entries::human_size(k.1), k.0));
            }
            s
        };
        let json = serde_json::to_string_pretty(&serde_json::json!({
            "path": full.display().to_string(),
            "bytes": i.size,
            "files": i.files,
            "folder": i.is_dir,
            "newest_unix": i.newest,
            "children": i.kids.iter().map(|k| serde_json::json!({"name": k.0, "bytes": k.1, "files": k.2, "folder": k.3, "smaller_files_lumped": k.4})).collect::<Vec<_>>(),
        }))
        .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new(truncate(&i.name, 30)).size(16.0).strong().color(th.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.add(egui::Button::new(RichText::new("JSON").small().color(th.text_faint)).frame(false)).on_hover_text("Copy as JSON, for an agent").clicked() {
                    ui.ctx().copy_text(json.clone());
                    self.toast("Copied as JSON");
                }
                if ui.add(egui::Button::new(RichText::new("Copy").small().color(th.text_faint)).frame(false)).on_hover_text("Copy as text").clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.toast("Copied");
                }
            });
        });
        ui.label(RichText::new(truncate(&full.display().to_string(), 60)).color(th.text_faint).small()).on_hover_text(full.display().to_string());
        ui.add_space(6.0);
        ui.label(RichText::new(crate::entries::human_size(i.size)).size(22.0).color(th.text));
        let mut facts = vec![format!("{} file{}", folderinfo::group(i.files), if i.files == 1 { "" } else { "s" })];
        if let Some(sh) = i.share {
            facts.push(format!("{sh:.1}% of its folder"));
        }
        ui.label(RichText::new(facts.join("  ·  ")).color(th.text_weak).small());
        if i.newest > 0 {
            ui.label(RichText::new(format!("Last change {}", folderinfo::ago(i.newest, folderinfo::now_secs()))).color(th.text_weak).small());
        }
        // Type strip.
        let mix = i.mix;
        let total: u64 = mix.iter().map(|(b, f)| if by_count { *f } else { *b }).sum();
        if total > 0 {
            ui.add_space(6.0);
            let (sr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            let mut x = sr.left();
            let mut order: Vec<usize> = (0..KINDS.len()).collect();
            order.sort_by_key(|&k| std::cmp::Reverse(if by_count { mix[k].1 } else { mix[k].0 }));
            for &k in &order {
                let v = if by_count { mix[k].1 } else { mix[k].0 };
                let w = sr.width() * v as f32 / total as f32;
                if w > 0.5 {
                    ui.painter().rect_filled(Rect::from_min_size(pos2(x, sr.top()), vec2(w, sr.height())), CornerRadius::same(2), icons::kind_color(KINDS[k]));
                }
                x += w;
            }
            let tops: Vec<String> = order
                .iter()
                .take(3)
                .filter(|&&k| (if by_count { mix[k].1 } else { mix[k].0 }) > 0)
                .map(|&k| {
                    let v = if by_count { mix[k].1 } else { mix[k].0 };
                    format!("{} {:.0}%", kind_name(KINDS[k]), v as f64 * 100.0 / total as f64)
                })
                .collect();
            ui.label(RichText::new(tops.join("  ·  ")).color(th.text_weak).small());
        }
        // What could go.
        if let Some(reason) = &i.junk_reason {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Reclaimable: {reason}")).color(th.warn));
        } else if i.junk_inside > 0 {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} build or cache folder{} inside (outlined)", i.junk_inside, if i.junk_inside == 1 { "" } else { "s" })).color(th.warn).small());
        }
        if i.dupe {
            ui.label(RichText::new("Likely a duplicate: the same name and size elsewhere").color(th.warn).small());
        }

        // Compression estimate.
        if real {
            ui.add_space(8.0);
            egui::Frame::new().fill(th.card).corner_radius(10).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Compression estimate").color(th.text_weak).small().strong());
                self.estimate_body(ui, &[full.to_path_buf()], true);
            });
        }

        // Actions.
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(real, egui::Button::new("Open")).clicked() {
                ev = Some(Ev::Open(full.to_path_buf()));
            }
            if ui.add_enabled(real, egui::Button::new("Show in folder")).clicked() {
                ev = Some(Ev::Reveal(full.to_path_buf()));
            }
            if i.is_dir && real && ui.button("Open whole subtree").clicked() {
                ev = Some(Ev::Subtree(full.to_path_buf()));
            }
            if real && ui.button("Ask Claude").clicked() {
                ev = Some(Ev::Ask(full.to_path_buf()));
            }
        });
        if real && !i.top {
            ui.add_space(4.0);
            let b = egui::Button::new(RichText::new(format!("Move to Recycle Bin…  {}", crate::entries::human_size(i.size))).color(th.danger));
            if ui.add(b).on_hover_text("Asks first. Undo (Ctrl+Z) brings it back.").clicked() {
                ev = Some(Ev::Recycle(full.to_path_buf(), i.size));
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Click a folder to zoom in; click the left column or the path at the top to go back out. Right-click a block for more.").color(th.text_faint).small());
        ev
    }

    // ------------------------------------------------------------ compression estimates

    /// Start estimating `paths` (or keep the one running or done).
    pub fn estimate(&mut self, paths: &[PathBuf]) -> Arc<compress::Job> {
        if let Some(j) = self.estimates.get(paths) {
            return j.clone();
        }
        let c = (*self.repaint).clone();
        let j = compress::start(paths.to_vec(), move || c.request_repaint());
        self.estimates.insert(paths.to_vec(), j.clone());
        j
    }

    /// An estimate's progress or result, with a button to start one.
    pub fn estimate_body(&mut self, ui: &mut egui::Ui, paths: &[PathBuf], copies: bool) {
        let th = self.theme;
        let Some(j) = self.estimates.get(paths).cloned() else {
            ui.label(RichText::new("How much smaller would this be compressed? Samples a few files of each type; reads only, changes nothing.").color(th.text_weak).small());
            if ui.button("Estimate").clicked() {
                self.estimate(paths);
            }
            return;
        };
        if !j.is_done() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("Looking at {} files…", folderinfo::group(j.files.load(Ordering::Relaxed)))).color(th.text_weak).small());
                if ui.small_button("Cancel").clicked() {
                    j.cancel.store(true, Ordering::Relaxed);
                    self.estimates.remove(paths);
                }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            return;
        }
        let Some(e) = j.result() else {
            ui.label(RichText::new("Stopped.").color(th.text_weak).small());
            if ui.small_button("Estimate again").clicked() {
                self.estimates.remove(paths);
                self.estimate(paths);
            }
            return;
        };
        ui.label(RichText::new(e.headline()).color(th.text));
        if e.bytes > 0 {
            let (br, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(br, CornerRadius::same(3), th.line);
            ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(br.width() * e.share() as f32, br.height())), CornerRadius::same(3), th.good);
        }
        for g in e.top(3) {
            ui.label(RichText::new(format!("{}  saves {} of {}", compress::ext_label(&g.ext), crate::entries::human_size(g.saved()), crate::entries::human_size(g.bytes))).color(th.text_weak).small());
        }
        if e.skipped_bytes > 0 {
            ui.label(RichText::new(format!("{} is already compressed (video, photos, archives) and left as is.", crate::entries::human_size(e.skipped_bytes))).color(th.text_faint).small());
        }
        if e.partial {
            ui.label(RichText::new("Part of it was counted (very many files, or some couldn't be read).").color(th.text_faint).small());
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if copies && ui.add(egui::Button::new(RichText::new("Copy").small().color(th.text_faint)).frame(false)).on_hover_text("Copy as text").clicked() {
                ui.ctx().copy_text(e.to_text());
                self.toast("Copied");
            }
            if copies && ui.add(egui::Button::new(RichText::new("JSON").small().color(th.text_faint)).frame(false)).on_hover_text("Copy as JSON, for an agent").clicked() {
                ui.ctx().copy_text(serde_json::to_string_pretty(&e.to_json()).unwrap_or_default());
                self.toast("Copied as JSON");
            }
            if ui.add(egui::Button::new(RichText::new("Again").small().color(th.text_faint)).frame(false)).on_hover_text("Estimate again").clicked() {
                self.estimates.remove(paths);
                self.estimate(paths);
            }
        });
    }

    /// The small window for right-click → Compression estimate.
    pub fn estimate_window(&mut self, ctx: &egui::Context) {
        let Some(paths) = self.est_window.clone() else { return };
        let th = self.theme;
        let mut open = true;
        let screen = ctx.screen_rect();
        let title = if paths.len() == 1 { paths[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| paths[0].display().to_string()) } else { format!("{} items", paths.len()) };
        egui::Window::new("Compression estimate")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0_f32.min(screen.width() - 40.0))
            .max_width(screen.width() - 40.0)
            .max_height(screen.height() - 80.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(truncate(&title, 44)).strong().color(th.text));
                ui.add_space(4.0);
                self.estimate_body(ui, &paths, true);
                ui.add_space(4.0);
                ui.label(RichText::new("Estimated with a fast compressor; Windows' built-in compression usually saves somewhat less.").color(th.text_faint).small());
            });
        if !open {
            // Closing stops a running estimate.
            if let Some(j) = self.estimates.get(&paths) {
                if !j.is_done() {
                    j.cancel.store(true, Ordering::Relaxed);
                    self.estimates.remove(&paths);
                }
            }
            self.est_window = None;
        }
    }
}
