//! Tags, favourites and people from the toBe shared store (labels.rs), on
//! screen: the sidebar's Tags and People sections, the tag picker (right-click
//! → Tags…), and the chips under a file in the preview pane.
//!
//! scrub writes to the same `labels.db`, so the sidebar re-reads it whenever
//! `labels.db.changed` moves (checked every 2 s, a single stat).

use super::*;
use crate::labels::{self, Labels, Tag};
use std::time::SystemTime;

/// What the selected file carries, cached until the selection or the store changes.
pub struct SelLabels {
    path: PathBuf,
    modified: Option<SystemTime>,
    stamp: Option<SystemTime>,
    pub tags: Vec<Tag>,
    pub people: Vec<String>,
    pub favorite: bool,
}

/// The tag picker: one popup for any number of files and folders.
pub struct Picker {
    pos: egui::Pos2,
    /// (path, content hash for files; None for folders, which are tagged by path)
    items: Vec<(PathBuf, Option<String>)>,
    /// tag id → how many of `items` carry it.
    have: HashMap<i64, usize>,
    favs: usize,
    new_name: String,
    focus_new: bool,
}

#[derive(Default)]
pub struct LabelsUi {
    pub db: Option<Labels>,
    pub error: Option<String>,
    pub tags: Vec<(Tag, usize)>,
    pub people: Vec<(i64, String, usize)>,
    stamp: Option<SystemTime>,
    next_check: f64,
    opened: bool,
    pub sel: Option<SelLabels>,
    pub picker: Option<Picker>,
}

pub enum LabelQuery {
    Tag(i64, String),
    Person(i64, String),
    Favorites,
}

fn changed_stamp() -> Option<SystemTime> {
    std::fs::metadata(labels::changed_path()).and_then(|m| m.modified()).ok()
}

impl LabelsUi {
    /// Open the store on first use and re-read the lists when scrub (or we) changed it.
    pub fn poll(&mut self, now: f64) {
        if !self.opened {
            self.opened = true;
            match Labels::open() {
                Ok(db) => self.db = Some(db),
                Err(e) => self.error = Some(format!("{e:#}")),
            }
            self.reload();
            self.next_check = now + 2.0;
            return;
        }
        if now < self.next_check {
            return;
        }
        self.next_check = now + 2.0;
        if changed_stamp() != self.stamp {
            self.reload();
        }
    }

    fn reload(&mut self) {
        self.stamp = changed_stamp();
        let Some(db) = &self.db else { return };
        self.tags = db.tag_counts().unwrap_or_default();
        self.people = db.people_counts().unwrap_or_default();
        // Selected-file chips refresh on next look.
        if let Some(s) = &mut self.sel {
            s.stamp = None;
        }
    }

    /// Tags and people for `e`, read once per selection (and again when the store changes).
    pub fn for_entry(&mut self, e: &Entry) -> Option<&SelLabels> {
        let db = self.db.as_ref()?;
        let fresh = self.sel.as_ref().is_some_and(|s| s.path == e.path && s.modified == e.modified && s.stamp.is_some() && s.stamp == self.stamp);
        if !fresh {
            let (tags, people, favorite) = if e.is_dir {
                (db.path_tags_of(&e.path).unwrap_or_default(), Vec::new(), false)
            } else {
                match db.hash_for(&e.path) {
                    Ok(h) => (db.tags_of(&h).unwrap_or_default(), db.people_in(&h).unwrap_or_default(), db.is_favorite(&h).unwrap_or(false)),
                    Err(_) => (Vec::new(), Vec::new(), false),
                }
            };
            // A stamp of None (no changes file yet) still counts as read.
            let stamp = self.stamp.or(Some(SystemTime::UNIX_EPOCH));
            if self.stamp.is_none() {
                self.stamp = stamp;
            }
            self.sel = Some(SelLabels { path: e.path.clone(), modified: e.modified, stamp, tags, people, favorite });
        }
        self.sel.as_ref()
    }

    /// Files (and tagged folders) for a sidebar entry, as they are on disk now.
    pub fn files_for(&self, q: &LabelQuery) -> Vec<PathBuf> {
        let Some(db) = &self.db else { return Vec::new() };
        match q {
            LabelQuery::Tag(id, _) => {
                let mut v = db.existing_files(&db.hashes_with_tag(*id).unwrap_or_default());
                for p in db.paths_with_tag(*id).unwrap_or_default() {
                    if let Some(r) = labels::real_path(Path::new(&p)) {
                        if !v.contains(&r) {
                            v.push(r);
                        }
                    }
                }
                v
            }
            LabelQuery::Person(id, _) => db.existing_files(&db.hashes_with_person(*id).unwrap_or_default()),
            LabelQuery::Favorites => db.existing_files(&db.favorite_hashes().unwrap_or_default()),
        }
    }

    /// Open the picker for these paths at `pos`. Hashes each file (sampled, ~200 KB read).
    pub fn open_picker(&mut self, paths: &[PathBuf], pos: egui::Pos2) -> Result<(), String> {
        let Some(db) = &self.db else { return Err(self.error.clone().unwrap_or_else(|| "The shared labels store isn't open.".into())) };
        if db.read_only() {
            return Err("A newer scrub changed the labels store's format; update trees to edit tags.".into());
        }
        let mut items = Vec::new();
        let mut have: HashMap<i64, usize> = HashMap::new();
        let mut favs = 0;
        for p in paths {
            let (h, tags) = if p.is_dir() {
                (None, db.path_tags_of(p).unwrap_or_default())
            } else {
                let h = db.hash_for(p).map_err(|e| format!("Couldn't read {}: {e:#}", p.display()))?;
                if db.is_favorite(&h).unwrap_or(false) {
                    favs += 1;
                }
                let t = db.tags_of(&h).unwrap_or_default();
                (Some(h), t)
            };
            for t in tags {
                *have.entry(t.id).or_default() += 1;
            }
            items.push((p.clone(), h));
        }
        self.picker = Some(Picker { pos, items, have, favs, new_name: String::new(), focus_new: true });
        Ok(())
    }

    fn apply_tag(&mut self, tag_id: i64, on: bool) -> Result<(), String> {
        let (Some(db), Some(pk)) = (&self.db, &mut self.picker) else { return Ok(()) };
        for (p, h) in &pk.items {
            let r = match h {
                Some(h) => db.set_tag(h, tag_id, on),
                None => db.set_path_tag(p, tag_id, on),
            };
            r.map_err(|e| format!("{e:#}"))?;
        }
        pk.have.insert(tag_id, if on { pk.items.len() } else { 0 });
        Ok(())
    }

    fn apply_fav(&mut self, on: bool) -> Result<(), String> {
        let (Some(db), Some(pk)) = (&self.db, &mut self.picker) else { return Ok(()) };
        let mut n = 0;
        for h in pk.items.iter().filter_map(|(_, h)| h.as_ref()) {
            db.set_favorite(h, on).map_err(|e| format!("{e:#}"))?;
            n += 1;
        }
        pk.favs = if on { n } else { 0 };
        Ok(())
    }

    fn new_tag(&mut self, name: &str) -> Result<(), String> {
        let Some(db) = &self.db else { return Ok(()) };
        let id = db.ensure_tag(name).map_err(|e| format!("{e:#}"))?;
        self.apply_tag(id, true)
    }
}

/// A rounded label chip; returns the × button's response when `removable`.
pub fn chip(ui: &mut egui::Ui, th: &Theme, icon: Icon, text: &str, removable: bool) -> Option<egui::Response> {
    let mut x = None;
    egui::Frame::new().fill(th.hover).corner_radius(10).inner_margin(egui::Margin { left: 6, right: if removable { 2 } else { 8 }, top: 2, bottom: 2 }).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            icons::paint(ui.painter(), r, icon, th.text_weak);
            ui.label(RichText::new(text).color(th.text).size(13.0));
            if removable {
                x = Some(icons::button(ui, Icon::Close, 16.0, false, true, "Remove this tag"));
            }
        });
    });
    x
}

impl App {
    /// Tags, Favourites and People in the sidebar. Hidden while the store is empty.
    pub(crate) fn labels_section(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let has_favs = self.labels.db.as_ref().is_some_and(|d| d.favorite_count().unwrap_or(0) > 0);
        if self.labels.tags.is_empty() && self.labels.people.is_empty() && !has_favs {
            return;
        }
        let showing = self.tab_ref().search.as_ref().map(|s| s.query.clone());
        if !self.labels.tags.is_empty() || has_favs {
            ui.add_space(8.0);
            section(ui, th, "Tags");
            if has_favs {
                let title = "Favourites".to_string();
                if side_item(ui, th, Icon::Star, &title, showing.as_deref() == Some("Favourites"), None).on_hover_text("Files you or scrub marked as favourites").clicked() {
                    self.actions.push(Action::ShowLabel(LabelQuery::Favorites));
                }
            }
            for (t, n) in self.labels.tags.clone() {
                let title = format!("Tag: {}", t.name);
                let r = side_item(ui, th, Icon::Tag, &format!("{}  ({n})", t.name), showing.as_deref() == Some(title.as_str()), None);
                if r.clicked() {
                    self.actions.push(Action::ShowLabel(LabelQuery::Tag(t.id, t.name.clone())));
                }
                if let Some(p) = r.dnd_release_payload::<crate::browser::DragFiles>() {
                    self.actions.push(Action::TagFiles { paths: p.0.clone(), tag: t.id });
                }
                r.on_hover_text("Drop files here to tag them");
            }
        }
        if !self.labels.people.is_empty() {
            ui.add_space(8.0);
            section(ui, th, "People");
            for (id, name, n) in self.labels.people.clone() {
                let title = format!("Person: {name}");
                if side_item(ui, th, Icon::Person, &format!("{name}  ({n})"), showing.as_deref() == Some(title.as_str()), None).on_hover_text("Named in scrub").clicked() {
                    self.actions.push(Action::ShowLabel(LabelQuery::Person(id, name.clone())));
                }
            }
        }
    }

    /// Chips under the file name in the preview pane, with "+ Tag" to open the picker.
    pub(crate) fn label_chips(&mut self, ui: &mut egui::Ui, th: &Theme, e: &Entry) {
        let Some(sel) = self.labels.for_entry(e) else { return };
        let (tags, people, fav) = (sel.tags.clone(), sel.people.clone(), sel.favorite);
        let ro = self.labels.db.as_ref().is_some_and(|d| d.read_only());
        let mut remove = None;
        let mut add_at = None;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if fav {
                chip(ui, th, Icon::Star, "Favourite", false);
            }
            for t in &tags {
                if let Some(x) = chip(ui, th, Icon::Tag, &t.name, !ro) {
                    if x.clicked() {
                        remove = Some(t.id);
                    }
                }
            }
            for p in &people {
                chip(ui, th, Icon::Person, p, false);
            }
            if !ro {
                let r = ui.add(egui::Button::new(RichText::new("+ Tag").size(13.0)).small()).on_hover_text("Tag this (shared with scrub)");
                if r.clicked() {
                    add_at = Some(r.rect.left_bottom());
                }
            }
        });
        if let Some(id) = remove {
            self.actions.push(Action::Untag { paths: vec![e.path.clone()], tag: id });
        }
        if let Some(pos) = add_at {
            self.actions.push(Action::TagPicker { paths: vec![e.path.clone()], pos: Some(pos) });
        }
    }

    /// The picker popup: tick tags on or off for every chosen item, or type a new one.
    pub(crate) fn tag_picker(&mut self, ctx: &egui::Context) {
        let Some(pk) = &self.labels.picker else { return };
        let th = self.theme;
        let n = pk.items.len();
        let any_files = pk.items.iter().any(|(_, h)| h.is_some());
        let pos = pk.pos;
        let tags = self.labels.tags.clone();
        let mut toggle: Option<(i64, bool)> = None;
        let mut fav: Option<bool> = None;
        let mut create: Option<String> = None;
        let mut close = false;
        let screen = ctx.screen_rect();
        let w = 260.0;
        let pos = egui::pos2(pos.x.min(screen.right() - w - 30.0), pos.y.min(screen.bottom() - 120.0).max(screen.top()));
        let area = egui::Area::new(egui::Id::new("tag-picker")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::popup(&ctx.style()).fill(th.card).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(w);
                let pk = self.labels.picker.as_mut().unwrap();
                let what = if n == 1 { pk.items[0].0.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { format!("{n} items") };
                ui.label(RichText::new(format!("Tags for {}", truncate(&what, 34))).strong().color(th.text));
                ui.label(RichText::new("Shared with scrub").color(th.text_faint).size(12.0));
                ui.add_space(6.0);
                let r = ui.add(egui::TextEdit::singleline(&mut pk.new_name).hint_text("New tag, then Enter").desired_width(f32::INFINITY));
                if pk.focus_new {
                    r.request_focus();
                    pk.focus_new = false;
                }
                let typed = pk.new_name.trim().to_string();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !typed.is_empty() {
                    create = Some(typed.clone());
                }
                ui.add_space(4.0);
                // Matching tags first while typing.
                let q = typed.to_lowercase();
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    if any_files {
                        let all = pk.favs == pk.items.iter().filter(|(_, h)| h.is_some()).count() && pk.favs > 0;
                        let mut on = all;
                        let label = if pk.favs > 0 && !all { "Favourite (some)" } else { "Favourite" };
                        if ui.checkbox(&mut on, label).changed() {
                            fav = Some(on);
                        }
                        ui.separator();
                    }
                    for (t, _) in tags.iter().filter(|(t, _)| q.is_empty() || t.name.to_lowercase().contains(&q)) {
                        let have = pk.have.get(&t.id).copied().unwrap_or(0);
                        let mut on = have == n;
                        let label = if have > 0 && have < n { format!("{} (some)", t.name) } else { t.name.clone() };
                        if ui.checkbox(&mut on, label).changed() {
                            toggle = Some((t.id, on));
                        }
                    }
                    if tags.is_empty() {
                        ui.label(RichText::new("No tags yet. Type one above.").color(th.text_faint).size(13.0));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if !typed.is_empty() && !tags.iter().any(|(t, _)| t.name.eq_ignore_ascii_case(&typed)) && ui.button(format!("Add \"{}\"", truncate(&typed, 18))).clicked() {
                        create = Some(typed.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Done").clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
        let mut err = None;
        if let Some((id, on)) = toggle {
            err = self.labels.apply_tag(id, on).err();
        }
        if let Some(on) = fav {
            err = err.or(self.labels.apply_fav(on).err());
        }
        let created = create.is_some();
        if let Some(name) = create {
            err = err.or(self.labels.new_tag(&name).err());
            if let Some(pk) = &mut self.labels.picker {
                pk.new_name.clear();
                pk.focus_new = true;
            }
        }
        if toggle.is_some() || fav.is_some() || created {
            self.labels.reload_now();
        }
        if let Some(e) = err {
            self.toast(e);
        }
        let clicked_outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_latest_pos().is_some_and(|p| !area.response.rect.contains(p));
        if close || clicked_outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.labels.picker = None;
        }
    }
}

impl LabelsUi {
    pub fn reload_now(&mut self) {
        self.reload();
    }

    /// Tag or untag files (by content) and folders (by path), outside the picker.
    pub fn set_tag_on(&mut self, paths: &[PathBuf], tag_id: i64, on: bool) -> Result<(), String> {
        let Some(db) = &self.db else { return Err("The shared labels store isn't open.".into()) };
        for p in paths {
            let r = if p.is_dir() { db.set_path_tag(p, tag_id, on) } else { db.hash_for(p).and_then(|h| db.set_tag(&h, tag_id, on)) };
            r.map_err(|e| format!("{e:#}"))?;
        }
        self.reload();
        Ok(())
    }
}
