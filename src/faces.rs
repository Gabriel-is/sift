//! Folder faces: a folder tile shows what's in it instead of a plain folder
//! icon. Each folder has a deck of faces (peek inside, how heavy, what kind
//! of stuff, alive or cold, what it is, badges); Shift+wheel or Shift+click
//! on the face flips through them.
//!
//! Decks are smart by default (by folder kind), can be changed per kind,
//! and path rules override them "from here down" (a folder and everything
//! below it), "from here up" (a folder and its parents) or for one folder
//! only. The nearest rule wins.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Rect, Stroke, TextureId, Vec2};
use serde::{Deserialize, Serialize};

use crate::entries::human_size;
use crate::folderinfo::{self, FolderKind, Summary};
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Face {
    /// The first thumbnails and a count of the rest.
    Peek,
    /// Size, counts and the share of the parent.
    Heavy,
    /// A strip of file types.
    Types,
    /// Last change and a year of activity.
    Activity,
    /// What it is: repo (with branch), photos, videos...
    Identity,
    /// Small facts worth a glance.
    Badges,
}

impl Face {
    pub const ALL: [Face; 6] = [Face::Peek, Face::Heavy, Face::Types, Face::Activity, Face::Identity, Face::Badges];

    pub fn label(self) -> &'static str {
        match self {
            Face::Peek => "Peek inside",
            Face::Heavy => "How heavy",
            Face::Types => "What kind of stuff",
            Face::Activity => "Alive or cold",
            Face::Identity => "What it is",
            Face::Badges => "Badges",
        }
    }
}

/// The smart deck for a kind of folder.
pub fn default_deck(kind: FolderKind) -> Vec<Face> {
    use Face::*;
    match kind {
        FolderKind::Repo => vec![Identity, Activity, Heavy, Types],
        FolderKind::Code => vec![Identity, Types, Activity, Heavy],
        FolderKind::Videos | FolderKind::Photos => vec![Peek, Heavy, Activity, Types],
        FolderKind::Music => vec![Identity, Heavy, Types, Activity],
        FolderKind::Docs => vec![Types, Activity, Heavy],
        FolderKind::Downloads => vec![Heavy, Activity, Types, Peek],
        FolderKind::Generic => vec![Heavy, Types, Peek, Activity, Badges],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    /// Only this folder.
    Here,
    /// This folder and everything below it.
    Down,
    /// This folder and its parents.
    Up,
}

impl Reach {
    pub const ALL: [Reach; 3] = [Reach::Down, Reach::Here, Reach::Up];

    pub fn label(self) -> &'static str {
        match self {
            Reach::Here => "Just this folder",
            Reach::Down => "From here down",
            Reach::Up => "From here up",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckRule {
    pub path: PathBuf,
    pub reach: Reach,
    pub faces: Vec<Face>,
}

/// What's in settings.json: per-kind decks the user changed, and path rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decks {
    pub by_kind: BTreeMap<FolderKind, Vec<Face>>,
    pub rules: Vec<DeckRule>,
}

/// Path components compared without case on Windows (C:\Users = c:\users).
fn comps(p: &Path) -> Vec<String> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            let s = s.trim_end_matches(['\\', '/']);
            if cfg!(windows) { s.to_lowercase() } else { s.to_string() }
        })
        .collect()
}

impl Decks {
    /// The rule that decides `path`'s deck: the nearest one that reaches it.
    /// On a tie, a rule for exactly this folder beats "from here down",
    /// which beats "from here up".
    pub fn rule_for(&self, path: &Path) -> Option<&DeckRule> {
        let pc = comps(path);
        self.rules
            .iter()
            .filter(|r| !r.faces.is_empty())
            .filter_map(|r| {
                let rc = comps(&r.path);
                let dist = match r.reach {
                    Reach::Here => (rc == pc).then_some(0),
                    Reach::Down => pc.starts_with(&rc).then(|| pc.len() - rc.len()),
                    Reach::Up => rc.starts_with(&pc).then(|| rc.len() - pc.len()),
                }?;
                let tie = match r.reach {
                    Reach::Here => 0,
                    Reach::Down => 1,
                    Reach::Up => 2,
                };
                Some(((dist, tie), r))
            })
            .min_by_key(|(k, _)| *k)
            .map(|(_, r)| r)
    }

    /// The deck for a folder of this kind at `path`.
    pub fn deck_for(&self, path: &Path, kind: FolderKind) -> Vec<Face> {
        if let Some(r) = self.rule_for(path) {
            return r.faces.clone();
        }
        self.kind_deck(kind)
    }

    pub fn kind_deck(&self, kind: FolderKind) -> Vec<Face> {
        match self.by_kind.get(&kind) {
            Some(v) if !v.is_empty() => v.clone(),
            _ => default_deck(kind),
        }
    }

    /// Set (or replace) the rule for exactly this path and reach.
    pub fn set_rule(&mut self, path: PathBuf, reach: Reach, faces: Vec<Face>) {
        let pc = comps(&path);
        self.rules.retain(|r| !(comps(&r.path) == pc && r.reach == reach));
        self.rules.push(DeckRule { path, reach, faces });
    }
}

/// Step `cur` by `delta` through a deck of `n`, wrapping.
pub fn step(cur: usize, delta: i32, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    (cur as i64 + delta as i64).rem_euclid(n as i64) as usize
}

/// Folders whose insides aren't shown as thumbnails: anything hidden or
/// with a "private" folder in its path.
pub fn is_private(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().to_string_lossy().to_lowercase().contains("private"))
}

// ------------------------------------------------------------ painting

/// What a face needs besides the summary.
pub struct FaceCtx<'a> {
    pub th: &'a Theme,
    pub summary: &'a Summary,
    /// The parent folder's size, for "share of parent".
    pub parent_bytes: Option<u64>,
    /// Thumbnails of `summary.media`, ready to draw.
    pub thumbs: Vec<(TextureId, Vec2)>,
    pub private: bool,
    pub now: i64,
}

fn text(p: &Painter, at: egui::Pos2, align: Align2, s: impl ToString, size: f32, c: Color32) -> Rect {
    p.text(at, align, s.to_string(), FontId::proportional(size), c)
}

fn fit_chars(s: &str, w: f32, size: f32) -> String {
    let max = ((w / (size * 0.55)).floor() as usize).max(3);
    crate::app::truncate(s, max)
}

/// A card with a folder tab, so a face still reads as a folder.
pub fn card(p: &Painter, r: Rect, th: &Theme) -> Rect {
    let tab = Rect::from_min_size(r.min, vec2((r.width() * 0.36).min(60.0), 9.0));
    p.rect_filled(tab, CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, th.folder.gamma_multiply(0.75));
    let body = Rect::from_min_max(pos2(r.left(), r.top() + 6.0), r.max);
    p.rect_filled(body, CornerRadius::same(8), th.card);
    p.rect_stroke(body, CornerRadius::same(8), Stroke::new(1.0_f32, th.folder.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    body.shrink2(vec2(8.0, 6.0))
}

/// A horizontal strip of type colors, `by_size` or by count.
pub fn type_strip(p: &Painter, r: Rect, s: &Summary, by_size: bool, th: &Theme) {
    p.rect_filled(r, CornerRadius::same(3), th.line);
    let total: u64 = s.types.iter().map(|t| if by_size { t.bytes } else { t.files }).sum();
    if total == 0 {
        return;
    }
    let types = if by_size { s.top_by_size(8) } else { s.top_by_count(8) };
    let mut x = r.left();
    for t in types {
        let v = if by_size { t.bytes } else { t.files };
        let w = r.width() * v as f32 / total as f32;
        if w < 0.5 {
            continue;
        }
        p.rect_filled(Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())), CornerRadius::ZERO, crate::icons::kind_color(t.kind));
        x += w;
    }
}

/// Twelve little bars, one per month, this month on the right.
pub fn activity_bars(p: &Painter, r: Rect, s: &Summary, th: &Theme) {
    let max = s.activity.iter().copied().max().unwrap_or(0).max(1) as f32;
    let bw = r.width() / 12.0;
    for (i, n) in s.activity.iter().enumerate() {
        let h = if *n == 0 { 1.5 } else { (r.height() * (*n as f32 / max)).max(2.0) };
        let br = Rect::from_min_max(pos2(r.left() + i as f32 * bw + 1.0, r.bottom() - h), pos2(r.left() + (i + 1) as f32 * bw - 1.0, r.bottom()));
        p.rect_filled(br, CornerRadius::same(1), if *n == 0 { th.line } else { th.accent.gamma_multiply(0.45 + 0.55 * (i as f32 / 11.0)) });
    }
}

/// Badges a folder earns: short words worth a glance.
pub fn badges(s: &Summary, now: i64) -> Vec<&'static str> {
    let mut v = Vec::new();
    if s.git.is_some() {
        v.push("git");
    }
    if s.files == 0 && s.dirs == 0 && !s.denied {
        v.push("empty");
    }
    if s.denied {
        v.push("no access");
    }
    if s.bytes >= 10 * 1024 * 1024 * 1024 {
        v.push("huge");
    }
    if s.newest > 0 && now - s.newest < 86_400 {
        v.push("changed today");
    } else if s.newest > 0 && now - s.newest > 2 * 31_536_000 {
        v.push("cold");
    }
    if s.media_count > 0 {
        v.push("media");
    }
    if s.partial && !s.from_scan {
        v.push("big tree");
    }
    v
}

pub fn paint_face(p: &Painter, r: Rect, face: Face, cx: &FaceCtx) {
    let th = cx.th;
    let s = cx.summary;
    let inner = card(p, r, th);
    let small = 11.5;
    if s.denied {
        text(p, inner.center(), Align2::CENTER_CENTER, "Can't look inside", 12.0, th.text_weak);
        return;
    }
    if s.files == 0 && s.dirs == 0 {
        text(p, inner.center(), Align2::CENTER_CENTER, "Empty", 13.0, th.text_faint);
        return;
    }
    match face {
        Face::Heavy => {
            let big = (inner.height() * 0.3).clamp(13.0, 22.0);
            text(p, pos2(inner.center().x, inner.top() + inner.height() * 0.3), Align2::CENTER_CENTER, s.size_label(), big, th.text);
            let counts = format!("{}  ·  {} folders", s.files_label(), folderinfo::group(s.dirs));
            text(p, pos2(inner.center().x, inner.top() + inner.height() * 0.58), Align2::CENTER_CENTER, fit_chars(&counts, inner.width(), small), small, th.text_weak);
            if let Some(pb) = cx.parent_bytes.filter(|b| *b > 0) {
                let f = (s.bytes as f32 / pb as f32).clamp(0.0, 1.0);
                let bar = Rect::from_min_size(pos2(inner.left(), inner.bottom() - 5.0), vec2(inner.width(), 5.0));
                p.rect_filled(bar, CornerRadius::same(3), th.line);
                p.rect_filled(Rect::from_min_size(bar.min, vec2((bar.width() * f).max(2.0), 5.0)), CornerRadius::same(3), th.accent);
                text(p, pos2(inner.center().x, bar.top() - 9.0), Align2::CENTER_CENTER, format!("{:.0}% of this folder", f * 100.0), small, th.text_faint);
            }
        }
        Face::Types => {
            let strip = Rect::from_min_size(pos2(inner.left(), inner.top() + 2.0), vec2(inner.width(), 10.0));
            type_strip(p, strip, s, true, th);
            let total = s.bytes.max(1);
            let mut y = strip.bottom() + 12.0;
            for t in s.top_by_size(3) {
                if y > inner.bottom() - 4.0 {
                    break;
                }
                p.circle_filled(pos2(inner.left() + 4.0, y), 4.0, crate::icons::kind_color(t.kind));
                text(p, pos2(inner.left() + 13.0, y), Align2::LEFT_CENTER, folderinfo::kind_label(t.kind), small, th.text);
                text(p, pos2(inner.right(), y), Align2::RIGHT_CENTER, format!("{:.0}%", t.bytes as f64 * 100.0 / total as f64), small, th.text_weak);
                y += 16.0;
            }
        }
        Face::Peek => {
            if cx.private {
                text(p, inner.center(), Align2::CENTER_CENTER, "Private", 13.0, th.text_faint);
                return;
            }
            if cx.thumbs.is_empty() {
                // No pictures: the first names instead.
                let mut y = inner.top() + 7.0;
                for (name, dir) in &s.first {
                    if y > inner.bottom() - 6.0 {
                        break;
                    }
                    let c = if *dir { th.folder } else { th.text_faint };
                    p.rect_filled(Rect::from_center_size(pos2(inner.left() + 4.0, y), vec2(7.0, 7.0)), CornerRadius::same(2), c);
                    text(p, pos2(inner.left() + 13.0, y), Align2::LEFT_CENTER, fit_chars(name, inner.width() - 14.0, small), small, th.text);
                    y += 15.0;
                }
                return;
            }
            let n = cx.thumbs.len();
            let (cols, rows) = if n == 1 { (1, 1) } else if n == 2 { (2, 1) } else { (2, 2) };
            let cw = inner.width() / cols as f32;
            let ch = inner.height() / rows as f32;
            for (i, (tex, size)) in cx.thumbs.iter().take(cols * rows).enumerate() {
                let cell = Rect::from_min_size(pos2(inner.left() + (i % cols) as f32 * cw, inner.top() + (i / cols) as f32 * ch), vec2(cw, ch)).shrink(1.5);
                // Cover the cell: crop the texture to the cell's aspect.
                let ar = size.x / size.y.max(1.0);
                let car = cell.width() / cell.height().max(1.0);
                let uv = if ar > car {
                    let w = car / ar;
                    Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
                } else {
                    let h = ar / car;
                    Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
                };
                p.image(*tex, cell, uv, Color32::WHITE);
            }
            let rest = s.files.saturating_sub(n as u64);
            if rest > 0 {
                let t = format!("+{}", folderinfo::group(rest));
                let w = t.len() as f32 * 7.0 + 10.0;
                let br = Rect::from_min_size(pos2(inner.right() - w - 2.0, inner.bottom() - 18.0), vec2(w, 16.0));
                p.rect_filled(br, CornerRadius::same(4), Color32::from_black_alpha(170));
                text(p, br.center(), Align2::CENTER_CENTER, t, small, Color32::WHITE);
            }
        }
        Face::Activity => {
            let when = if s.newest > 0 { format!("Changed {}", folderinfo::ago(s.newest, cx.now)) } else { "No changes seen".into() };
            text(p, pos2(inner.center().x, inner.top() + 8.0), Align2::CENTER_CENTER, fit_chars(&when, inner.width(), 12.0), 12.0, th.text);
            let year: u32 = s.activity.iter().sum();
            text(p, pos2(inner.center().x, inner.top() + 24.0), Align2::CENTER_CENTER, format!("{} changed this year", folderinfo::group(year as u64)), small, th.text_weak);
            let bars = Rect::from_min_max(pos2(inner.left(), inner.top() + 36.0), inner.max);
            if bars.height() > 6.0 {
                activity_bars(p, bars, s, th);
            }
        }
        Face::Identity => {
            let title = match (&s.git, s.kind) {
                (Some(_), _) => "Git repo".to_string(),
                (None, k) => k.label().to_string(),
            };
            let big = (inner.height() * 0.24).clamp(13.0, 18.0);
            text(p, pos2(inner.center().x, inner.top() + inner.height() * 0.3), Align2::CENTER_CENTER, title, big, th.text);
            let sub = match (&s.git, s.kind) {
                (Some(b), _) => format!("on {b}"),
                (None, FolderKind::Code) => s.exts.first().map(|(e, n, _)| format!("mostly .{e} ({n})")).unwrap_or_default(),
                (None, FolderKind::Videos | FolderKind::Photos | FolderKind::Music) => format!("{} files, {}", folderinfo::group(s.files), human_size(s.bytes)),
                _ => s.exts.first().map(|(e, _, b)| format!("most space: .{e} ({})", human_size(*b))).unwrap_or_default(),
            };
            text(p, pos2(inner.center().x, inner.top() + inner.height() * 0.58), Align2::CENTER_CENTER, fit_chars(&sub, inner.width(), small), small, th.accent);
            let strip = Rect::from_min_size(pos2(inner.left(), inner.bottom() - 4.0), vec2(inner.width(), 4.0));
            type_strip(p, strip, s, false, th);
        }
        Face::Badges => {
            let mut x = inner.left();
            let mut y = inner.top() + 9.0;
            for b in badges(s, cx.now) {
                let w = b.len() as f32 * 6.6 + 12.0;
                if x + w > inner.right() {
                    x = inner.left();
                    y += 20.0;
                }
                if y > inner.bottom() - 6.0 {
                    break;
                }
                let br = Rect::from_min_size(pos2(x, y - 8.0), vec2(w, 17.0));
                p.rect_filled(br, CornerRadius::same(8), th.accent.gamma_multiply(0.22));
                text(p, br.center(), Align2::CENTER_CENTER, b, small, th.text);
                x += w + 4.0;
            }
        }
    }
}

/// Little dots under a face: which of the deck is showing.
pub fn deck_dots(p: &Painter, center_bottom: egui::Pos2, n: usize, cur: usize, th: &Theme) {
    if n < 2 {
        return;
    }
    let gap = 7.0;
    let x0 = center_bottom.x - gap * (n - 1) as f32 / 2.0;
    for i in 0..n {
        let c = if i == cur { th.accent } else { th.text_faint.gamma_multiply(0.6) };
        p.circle_filled(pos2(x0 + i as f32 * gap, center_bottom.y), if i == cur { 2.6 } else { 2.0 }, c);
    }
}

/// The deck editor: add, remove and reorder faces. Returns true on change.
pub fn deck_editor(ui: &mut egui::Ui, id: impl std::hash::Hash, deck: &mut Vec<Face>) -> bool {
    let mut changed = false;
    let mut action: Option<(usize, i32)> = None; // (index, -1 up / +1 down / 0 remove)
    ui.horizontal_wrapped(|ui| {
        for (i, f) in deck.iter().enumerate() {
            ui.group(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.label(f.label());
                if i > 0 && ui.small_button("◀").on_hover_text("Earlier in the deck").clicked() {
                    action = Some((i, -1));
                }
                if i + 1 < deck.len() && ui.small_button("▶").on_hover_text("Later in the deck").clicked() {
                    action = Some((i, 1));
                }
                if deck.len() > 1 && ui.small_button("×").on_hover_text("Take out of the deck").clicked() {
                    action = Some((i, 0));
                }
            });
        }
        let missing: Vec<Face> = Face::ALL.iter().copied().filter(|f| !deck.contains(f)).collect();
        if !missing.is_empty() {
            egui::ComboBox::from_id_salt(("add-face", id)).selected_text("Add face…").show_ui(ui, |ui| {
                for f in missing {
                    if ui.selectable_label(false, f.label()).clicked() {
                        deck.push(f);
                        changed = true;
                    }
                }
            });
        }
    });
    if let Some((i, d)) = action {
        match d {
            0 => {
                deck.remove(i);
            }
            -1 => deck.swap(i, i - 1),
            _ => deck.swap(i, i + 1),
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entries::Kind;

    fn rule(p: &str, reach: Reach, faces: &[Face]) -> DeckRule {
        DeckRule { path: PathBuf::from(p), reach, faces: faces.to_vec() }
    }

    #[test]
    fn smart_decks_by_kind() {
        let d = Decks::default();
        assert_eq!(d.deck_for(Path::new("/code/x"), FolderKind::Repo)[0], Face::Identity);
        assert_eq!(d.deck_for(Path::new("/pics"), FolderKind::Photos)[0], Face::Peek);
        for k in FolderKind::ALL {
            assert!(!default_deck(k).is_empty());
        }
        let mut d = Decks::default();
        d.by_kind.insert(FolderKind::Photos, vec![Face::Types]);
        assert_eq!(d.deck_for(Path::new("/pics"), FolderKind::Photos), vec![Face::Types]);
        // An emptied kind deck falls back to the smart one.
        d.by_kind.insert(FolderKind::Photos, vec![]);
        assert_eq!(d.deck_for(Path::new("/pics"), FolderKind::Photos), default_deck(FolderKind::Photos));
    }

    #[test]
    fn rules_reach_down_up_and_here() {
        let mut d = Decks::default();
        d.rules.push(rule("/media", Reach::Down, &[Face::Peek]));
        d.rules.push(rule("/media/tv/show", Reach::Up, &[Face::Heavy]));
        d.rules.push(rule("/work", Reach::Here, &[Face::Badges]));
        // Down reaches the folder and everything below.
        assert_eq!(d.deck_for(Path::new("/media"), FolderKind::Generic), vec![Face::Peek]);
        assert_eq!(d.deck_for(Path::new("/media/films/a"), FolderKind::Generic), vec![Face::Peek]);
        // Up reaches the folder and its parents.
        assert_eq!(d.deck_for(Path::new("/media/tv/show"), FolderKind::Generic), vec![Face::Heavy]);
        // /media/tv is 1 away from both rules: a tie, and Down beats Up.
        assert_eq!(d.deck_for(Path::new("/media/tv"), FolderKind::Generic), vec![Face::Peek]);
        d.rules.push(rule("/x/y/z", Reach::Up, &[Face::Heavy]));
        assert_eq!(d.deck_for(Path::new("/x"), FolderKind::Generic), vec![Face::Heavy]);
        // Up doesn't reach below its folder.
        assert_eq!(d.deck_for(Path::new("/media/tv/show/s1"), FolderKind::Generic), vec![Face::Peek]);
        // Here is just the one folder.
        assert_eq!(d.deck_for(Path::new("/work"), FolderKind::Generic), vec![Face::Badges]);
        assert_eq!(d.deck_for(Path::new("/work/a"), FolderKind::Repo), default_deck(FolderKind::Repo));
        // Unrelated paths keep the kind deck.
        assert_eq!(d.deck_for(Path::new("/other"), FolderKind::Videos), default_deck(FolderKind::Videos));
        // "/med" isn't a parent of "/media" (components, not text).
        d.rules.push(rule("/med", Reach::Down, &[Face::Types]));
        assert_eq!(d.deck_for(Path::new("/media"), FolderKind::Generic), vec![Face::Peek]);
    }

    #[test]
    fn nearest_rule_wins_and_ties_prefer_here() {
        let mut d = Decks::default();
        d.rules.push(rule("/a", Reach::Down, &[Face::Peek]));
        d.rules.push(rule("/a/b", Reach::Down, &[Face::Heavy]));
        assert_eq!(d.deck_for(Path::new("/a/b/c"), FolderKind::Generic), vec![Face::Heavy]);
        d.rules.push(rule("/a/b", Reach::Here, &[Face::Types]));
        d.rules.push(rule("/a/b", Reach::Up, &[Face::Badges]));
        assert_eq!(d.deck_for(Path::new("/a/b"), FolderKind::Generic), vec![Face::Types]);
        // Empty rules are ignored.
        d.rules.push(rule("/a/b/c", Reach::Here, &[]));
        assert_eq!(d.deck_for(Path::new("/a/b/c"), FolderKind::Generic), vec![Face::Heavy]);
        // set_rule replaces the same path+reach.
        d.set_rule(PathBuf::from("/a/b"), Reach::Here, vec![Face::Activity]);
        assert_eq!(d.rules.iter().filter(|r| r.path == Path::new("/a/b") && r.reach == Reach::Here).count(), 1);
        assert_eq!(d.deck_for(Path::new("/a/b"), FolderKind::Generic), vec![Face::Activity]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_ignore_case() {
        let mut d = Decks::default();
        d.rules.push(rule(r"C:\Users\G\Videos", Reach::Down, &[Face::Peek]));
        assert_eq!(d.deck_for(Path::new(r"c:\users\g\videos\x"), FolderKind::Generic), vec![Face::Peek]);
    }

    #[test]
    fn decks_survive_json() {
        let mut d = Decks::default();
        d.by_kind.insert(FolderKind::Music, vec![Face::Peek, Face::Heavy]);
        d.rules.push(rule("/m", Reach::Up, &[Face::Badges]));
        let back: Decks = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
        let empty: Decks = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Decks::default());
    }

    #[test]
    fn stepping_wraps() {
        assert_eq!(step(0, 1, 3), 1);
        assert_eq!(step(2, 1, 3), 0);
        assert_eq!(step(0, -1, 3), 2);
        assert_eq!(step(5, 0, 3), 2);
        assert_eq!(step(0, 1, 0), 0);
    }

    #[test]
    fn privacy_and_badges() {
        assert!(is_private(Path::new("/e/Private/clips")));
        assert!(!is_private(Path::new("/e/clips")));
        let s = Summary { git: Some("main".into()), bytes: 11 * 1024 * 1024 * 1024, files: 3, newest: 1000, media_count: 2, ..Default::default() };
        let b = badges(&s, 1000 + 3 * 31_536_000);
        assert!(b.contains(&"git") && b.contains(&"huge") && b.contains(&"cold") && b.contains(&"media"));
        assert!(badges(&Summary::default(), 0).contains(&"empty"));
    }

    #[test]
    fn kind_colors_cover_strip_types() {
        // Every kind the strip can show has a label.
        for k in [Kind::Video, Kind::Image, Kind::Audio, Kind::Document, Kind::Code, Kind::Archive, Kind::App, Kind::Other] {
            assert!(!folderinfo::kind_label(k).is_empty());
        }
    }
}
