//! Easter egg themes: the plain folder icon survives only as a joke.
//!
//! Type a secret into the search box (`theme:win98`, `theme:noir`,
//! `theme:nes`, `theme:snes`; `theme:off` to leave) and every folder face
//! turns back into a "classic" folder, styled after an era, so the joke can
//! land: the old icon never told you anything. A banner says what this
//! folder's icon is hiding, with a way back.
//!
//! All of it is original: era palettes picked by eye and folder pixel art
//! drawn here, cell by cell, with egui shapes. No icons, logos, fonts or
//! sounds from any real OS or game. The secret found and the egg worn are
//! remembered in settings; normal themes are untouched.

use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, FontId, Painter, Rect, Shape, Stroke};

use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Egg {
    Win98,
    Noir,
    Nes,
    Snes,
}

/// What a secret typed into search asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Magic {
    Wear(Egg),
    Off,
}

impl Egg {
    pub const ALL: [Egg; 4] = [Egg::Win98, Egg::Noir, Egg::Nes, Egg::Snes];

    /// The id kept in settings.
    pub fn id(self) -> &'static str {
        match self {
            Egg::Win98 => "win98",
            Egg::Noir => "noir",
            Egg::Nes => "nes",
            Egg::Snes => "snes",
        }
    }

    pub fn from_id(id: &str) -> Option<Egg> {
        Egg::ALL.into_iter().find(|e| e.id() == id)
    }

    /// The name in menus (no trademarks).
    pub fn label(self) -> &'static str {
        match self {
            Egg::Win98 => "Beige '98",
            Egg::Noir => "Case Files (noir)",
            Egg::Nes => "8-bit",
            Egg::Snes => "16-bit",
        }
    }

    /// The affectionate jab when it's put on.
    pub fn toast(self) -> &'static str {
        match self {
            Egg::Win98 => "Folders. Just like 1998. Every one the same yellow box.",
            Egg::Noir => "Every folder's a closed case now. Purrcy Tracy would have questions.",
            Egg::Nes => "8-bit folders: four colors, zero idea what's inside.",
            Egg::Snes => "16-bit folders. More colors, same mystery.",
        }
    }

    /// The banner's line about what this folder's icon hides.
    pub fn banner(self, name: &str, size: Option<&str>) -> String {
        match (self, size) {
            (Egg::Noir, Some(s)) => format!("Case file \"{name}\": {s} inside, and the folder won't talk."),
            (Egg::Noir, None) => "Case closed: the folder icon never talks.".into(),
            (_, Some(s)) => format!("This folder is {s}. The old icon never told you that."),
            (_, None) => "A folder icon: it tells you it's a folder. That's all it ever did.".into(),
        }
    }

    /// The era palette, built on the normal themes' shape.
    pub fn theme(self) -> Theme {
        let rgb = Color32::from_rgb;
        let rgba = Color32::from_rgba_unmultiplied;
        match self {
            Egg::Win98 => {
                let mut t = Theme::light();
                t.name = "Beige '98";
                t.bg = rgb(52, 164, 164); // the teal desktop, a little lighter so black text reads
                t.sidebar = rgb(196, 196, 192);
                t.panel = rgb(200, 198, 192);
                t.card = rgb(214, 210, 200);
                t.hover = rgba(0, 0, 0, 22);
                t.selected = rgba(0, 0, 140, 70);
                t.selected_strong = rgb(0, 0, 140);
                t.text = rgb(0, 0, 0);
                t.text_weak = rgb(36, 36, 36);
                t.text_faint = rgb(60, 60, 60);
                t.line = rgba(0, 0, 0, 70);
                t.accent = rgb(0, 0, 140);
                t.danger = rgb(170, 0, 0);
                t.good = rgb(0, 110, 0);
                t.warn = rgb(140, 80, 0);
                t.folder = rgb(240, 204, 64);
                t.button = rgb(198, 196, 190);
                t.button_hover = rgb(214, 212, 206);
                t.extreme = rgb(255, 255, 255);
                t
            }
            Egg::Noir => {
                let mut t = Theme::dark();
                t.name = "Case Files";
                t.bg = rgb(14, 14, 14);
                t.sidebar = rgb(22, 22, 22);
                t.panel = rgb(18, 18, 18);
                t.card = rgb(32, 32, 31);
                t.hover = rgba(255, 255, 255, 16);
                t.selected = rgba(255, 255, 255, 34);
                t.selected_strong = rgb(220, 218, 212);
                t.text = rgb(234, 230, 222);
                t.text_weak = rgb(172, 168, 160);
                t.text_faint = rgb(126, 123, 118);
                t.line = rgba(255, 255, 255, 26);
                t.accent = rgb(170, 36, 32); // stamp ink: the one color in the picture
                t.danger = rgb(214, 64, 52);
                t.good = rgb(176, 196, 176);
                t.warn = rgb(222, 196, 140);
                t.folder = rgb(196, 178, 136);
                t.button = rgb(42, 42, 41);
                t.button_hover = rgb(58, 58, 56);
                t.extreme = rgb(8, 8, 8);
                t
            }
            Egg::Nes => {
                let mut t = Theme::dark();
                t.name = "8-bit";
                t.bg = rgb(12, 12, 30);
                t.sidebar = rgb(26, 24, 60);
                t.panel = rgb(18, 18, 44);
                t.card = rgb(44, 36, 100);
                t.hover = rgba(255, 255, 255, 20);
                t.selected = rgba(220, 48, 8, 80);
                t.selected_strong = rgb(220, 48, 8);
                t.text = rgb(252, 252, 252);
                t.text_weak = rgb(190, 190, 196);
                t.text_faint = rgb(136, 136, 150);
                t.line = rgba(255, 255, 255, 44);
                t.accent = rgb(204, 44, 8);
                t.good = rgb(60, 188, 60);
                t.warn = rgb(248, 184, 0);
                t.folder = rgb(228, 96, 20);
                t.button = rgb(62, 50, 124);
                t.button_hover = rgb(84, 68, 156);
                t.extreme = rgb(0, 0, 0);
                t
            }
            Egg::Snes => {
                let mut t = Theme::dark();
                t.name = "16-bit";
                t.bg = rgb(26, 22, 46);
                t.sidebar = rgb(38, 32, 66);
                t.panel = rgb(32, 27, 56);
                t.card = rgb(54, 46, 92);
                t.hover = rgba(255, 255, 255, 16);
                t.selected = rgba(132, 108, 240, 70);
                t.selected_strong = rgb(132, 108, 240);
                t.text = rgb(242, 238, 255);
                t.text_weak = rgb(180, 172, 212);
                t.text_faint = rgb(130, 122, 162);
                t.line = rgba(255, 255, 255, 26);
                t.accent = rgb(112, 88, 220);
                t.good = rgb(96, 208, 128);
                t.warn = rgb(248, 176, 72);
                t.folder = rgb(236, 172, 68);
                t.button = rgb(66, 56, 112);
                t.button_hover = rgb(84, 72, 136);
                t.extreme = rgb(16, 13, 30);
                t
            }
        }
    }

    /// Wear it: the palette, then the era's corners, bevels and shadows.
    pub fn apply(self, ctx: &egui::Context) {
        let th = self.theme();
        th.apply(ctx);
        let mut v = ctx.style().visuals.clone();
        let radius = match self {
            Egg::Win98 | Egg::Nes => 0,
            Egg::Noir => 2,
            Egg::Snes => 3,
        };
        let r = CornerRadius::same(radius);
        v.window_corner_radius = r;
        v.menu_corner_radius = r;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
        }
        match self {
            Egg::Win98 => {
                // Grey chunky buttons with a dark edge, hard drop shadows, no blur.
                let edge = Stroke::new(1.0_f32, Color32::from_rgb(80, 80, 80));
                v.widgets.inactive.bg_stroke = edge;
                v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::BLACK);
                v.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::BLACK);
                v.window_stroke = Stroke::new(1.0_f32, Color32::BLACK);
                v.window_shadow = egui::epaint::Shadow { offset: [3, 3], blur: 0, spread: 0, color: Color32::from_black_alpha(140) };
                v.popup_shadow = egui::epaint::Shadow { offset: [2, 2], blur: 0, spread: 0, color: Color32::from_black_alpha(140) };
            }
            Egg::Nes => {
                v.widgets.inactive.bg_stroke = Stroke::new(2.0_f32, Color32::from_rgb(10, 10, 10));
                v.window_stroke = Stroke::new(2.0_f32, Color32::from_rgb(252, 252, 252));
                v.window_shadow = egui::epaint::Shadow { offset: [4, 4], blur: 0, spread: 0, color: Color32::BLACK };
                v.popup_shadow = v.window_shadow;
            }
            Egg::Snes => {
                v.window_stroke = Stroke::new(2.0_f32, th.accent);
            }
            Egg::Noir => {}
        }
        ctx.set_visuals(v);
    }

    /// Draw this era's folder into `r` (kept in proportion, centered).
    pub fn folder(self, p: &Painter, r: Rect) {
        match self {
            Egg::Noir => case_file(p, r),
            _ => {
                let (rows, pal) = self.sprite();
                pixels(p, r, rows, pal);
            }
        }
    }

    /// The pixel art and its palette (`.` is see-through).
    fn sprite(self) -> (&'static [&'static str], &'static [(char, [u8; 3])]) {
        match self {
            Egg::Win98 => (WIN98, WIN98_PAL),
            Egg::Nes => (NES, NES_PAL),
            Egg::Snes | Egg::Noir => (SNES, SNES_PAL),
        }
    }
}

/// A secret typed into search (the whole box, any case, spaces around ok).
pub fn magic(text: &str) -> Option<Magic> {
    let t = text.trim().to_ascii_lowercase();
    let word = t.strip_prefix("theme:")?.trim();
    Some(match word {
        "off" | "normal" | "back" => Magic::Off,
        "win98" | "98" | "beige" => Magic::Wear(Egg::Win98),
        "noir" | "classified" | "purrcy" => Magic::Wear(Egg::Noir),
        "nes" | "8bit" | "8-bit" => Magic::Wear(Egg::Nes),
        "snes" | "16bit" | "16-bit" => Magic::Wear(Egg::Snes),
        _ => return None,
    })
}

static ACTIVE: AtomicU8 = AtomicU8::new(0);

/// The egg being worn, if any (icons::folder and the faces ask).
pub fn active() -> Option<Egg> {
    match ACTIVE.load(Ordering::Relaxed) {
        0 => None,
        n => Egg::ALL.get(n as usize - 1).copied(),
    }
}

pub fn set_active(e: Option<Egg>) {
    let n = e.and_then(|e| Egg::ALL.iter().position(|x| *x == e)).map(|i| i as u8 + 1).unwrap_or(0);
    ACTIVE.store(n, Ordering::Relaxed);
}

// ------------------------------------------------------------ the art

// A chunky yellow folder with a slanted front flap, a white highlight down
// the left and a shadow along the bottom (16 × 13).
const WIN98: &[&str] = &[
    ".kkkkk..........",
    "kwyyyyk.........",
    "kwyyyyykkkkkkkkk",
    "kwyyyyyyyyyyyyyk",
    "kwyykkkkkkkkkkkk",
    "kwykwwwwwwwwwwwk",
    "kwkwyyyyyyyyyydk",
    "kwkwyyyyyyyyyydk",
    "kkwyyyyyyyyyyydk",
    "kkwyyyyyyyyyyydk",
    "kwyyyyyyyyyyyydk",
    "kddddddddddddddk",
    "kkkkkkkkkkkkkkkk",
];
const WIN98_PAL: &[(char, [u8; 3])] = &[('k', [0, 0, 0]), ('w', [255, 250, 220]), ('y', [242, 206, 70]), ('d', [176, 136, 24])];

// Three colors and an outline, very chunky (12 × 10).
const NES: &[&str] = &[
    ".kkkk.......",
    "kyyyyk......",
    "kyyyyykkkkkk",
    "kyyyyyyyyyyk",
    "kkkkkkkkkkkk",
    "kyoooooooook",
    "kyoooooooook",
    "kyoooooooook",
    "kooooooooook",
    "kkkkkkkkkkkk",
];
const NES_PAL: &[(char, [u8; 3])] = &[('k', [16, 8, 8]), ('y', [252, 220, 160]), ('o', [228, 96, 20])];

// More shades, a soft highlight and a two-step shadow (16 × 13).
const SNES: &[&str] = &[
    "..kkkkkk........",
    ".kaabbbbk.......",
    "kabbbbbbbkkkkkk.",
    "kabbbbbbbbbbbbck",
    "kbbbbbbbbbbbbbck",
    "kkkkkkkkkkkkkkkk",
    "kaaaaaaaaaaaaack",
    "kabbbbbbbbbbbbdk",
    "kbbbbbbbbbbbbbdk",
    "kbccccccccccccdk",
    "kccccccccccccddk",
    "kdddddddddddddek",
    ".kkkkkkkkkkkkkk.",
];
const SNES_PAL: &[(char, [u8; 3])] = &[('k', [44, 26, 70]), ('a', [255, 242, 204]), ('b', [248, 210, 120]), ('c', [232, 168, 64]), ('d', [194, 122, 40]), ('e', [138, 80, 30])];

/// Paint pixel art into `r`: whole-point cells when they're big enough
/// (crisp), runs of one color merged into one rectangle.
fn pixels(p: &Painter, r: Rect, rows: &[&str], pal: &[(char, [u8; 3])]) {
    let h = rows.len() as f32;
    let w = rows.first().map(|s| s.len()).unwrap_or(1) as f32;
    let mut cell = (r.width() / w).min(r.height() / h);
    if cell >= 2.0 {
        cell = cell.floor();
    }
    if cell <= 0.0 {
        return;
    }
    let origin = pos2((r.center().x - cell * w / 2.0).round(), (r.center().y - cell * h / 2.0).round());
    let color = |c: char| pal.iter().find(|(k, _)| *k == c).map(|(_, [r, g, b])| Color32::from_rgb(*r, *g, *b));
    for (y, row) in rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        let mut x = 0;
        while x < chars.len() {
            let c = chars[x];
            let mut end = x + 1;
            while end < chars.len() && chars[end] == c {
                end += 1;
            }
            if let Some(col) = color(c) {
                let rr = Rect::from_min_size(pos2(origin.x + x as f32 * cell, origin.y + y as f32 * cell), vec2((end - x) as f32 * cell, cell));
                p.rect_filled(rr, CornerRadius::ZERO, col);
            }
            x = end;
        }
    }
}

/// A manila case file in a black-and-white world, stamped CLASSIFIED in
/// red: a nod to scrub's cat detective, Purrcy Tracy.
fn case_file(p: &Painter, r: Rect) {
    let w = r.width().min(r.height() * 1.3);
    let h = w * 0.76;
    let f = Rect::from_center_size(r.center(), vec2(w, h));
    let ink = Color32::from_rgb(28, 26, 24);
    let manila = Color32::from_rgb(204, 186, 142);
    let manila_dark = Color32::from_rgb(170, 152, 110);
    let edge = Stroke::new((w / 70.0).max(1.0), ink);
    // The tab, on the right like a filing cabinet's.
    let tab = Rect::from_min_size(pos2(f.left() + w * 0.56, f.top()), vec2(w * 0.34, h * 0.16));
    p.rect(tab, CornerRadius::same((w * 0.03) as u8), manila_dark, edge, egui::StrokeKind::Inside);
    // The back, a sheet of paper peeking out, the front.
    let back = Rect::from_min_max(pos2(f.left(), f.top() + h * 0.12), f.max);
    p.rect(back, CornerRadius::same((w * 0.02) as u8), manila_dark, edge, egui::StrokeKind::Inside);
    let paper = Rect::from_min_max(pos2(f.left() + w * 0.07, f.top() + h * 0.18), pos2(f.right() - w * 0.1, f.bottom() - h * 0.2));
    p.rect_filled(paper, CornerRadius::ZERO, Color32::from_rgb(244, 240, 230));
    let front = Rect::from_min_max(pos2(f.left(), f.top() + h * 0.27), f.max);
    p.rect(front, CornerRadius::same((w * 0.02) as u8), manila, edge, egui::StrokeKind::Inside);
    // Typed label lines.
    if w >= 30.0 {
        for i in 0..2 {
            let y = front.top() + h * (0.14 + 0.1 * i as f32);
            p.line_segment([pos2(front.left() + w * 0.08, y), pos2(front.left() + w * (0.42 - 0.12 * i as f32), y)], Stroke::new((w / 60.0).max(1.0), ink.gamma_multiply(0.7)));
        }
    }
    // The stamp: a tilted red box with the word, or a red bar when small.
    let red = Color32::from_rgb(178, 34, 30);
    let c = pos2(front.center().x + w * 0.04, front.center().y + h * 0.1);
    if w >= 56.0 {
        let size = (w * 0.11).clamp(8.0, 28.0);
        let galley = p.layout_no_wrap("CLASSIFIED".to_string(), FontId::monospace(size), red);
        let gs = galley.size();
        let angle = -0.18_f32;
        let (s, co) = angle.sin_cos();
        let rot = |v: egui::Vec2| vec2(v.x * co - v.y * s, v.x * s + v.y * co);
        let half = gs / 2.0 + vec2(size * 0.35, size * 0.2);
        let corners: Vec<egui::Pos2> = [vec2(-half.x, -half.y), vec2(half.x, -half.y), vec2(half.x, half.y), vec2(-half.x, half.y)].iter().map(|v| c + rot(*v)).collect();
        p.add(Shape::closed_line(corners, Stroke::new((size / 7.0).max(1.0), red)));
        let top_left = c + rot(-gs / 2.0);
        p.add(egui::epaint::TextShape::new(top_left, galley, red).with_angle(angle));
    } else {
        let bar = Rect::from_center_size(c, vec2(w * 0.5, (h * 0.12).max(2.0)));
        p.rect_filled(bar, CornerRadius::ZERO, red);
    }
}

/// The banner across the top while an egg is worn: (leave, hide note).
pub fn banner(ui: &mut egui::Ui, egg: Egg, th: &Theme, line: &str) -> (bool, bool) {
    let mut leave = false;
    let mut hide = false;
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(vec2(30.0, 24.0), egui::Sense::hover());
        egg.folder(ui.painter(), ir);
        ui.label(egui::RichText::new(line).color(th.text).size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("✕").on_hover_text("Hide this note (the theme stays; type theme:off to leave)").clicked() {
                hide = true;
            }
            if ui.button("Back to the future").on_hover_text("Folders with faces again").clicked() {
                leave = true;
            }
        });
    });
    (leave, hide)
}

/// A sprite's size in cells (width, height).
pub fn sprite_size(e: Egg) -> (usize, usize) {
    let (rows, _) = e.sprite();
    (rows.first().map(|r| r.len()).unwrap_or(0), rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_parse() {
        assert_eq!(magic("theme:win98"), Some(Magic::Wear(Egg::Win98)));
        assert_eq!(magic("  THEME:Noir "), Some(Magic::Wear(Egg::Noir)));
        assert_eq!(magic("theme:8bit"), Some(Magic::Wear(Egg::Nes)));
        assert_eq!(magic("theme:16bit"), Some(Magic::Wear(Egg::Snes)));
        assert_eq!(magic("theme:off"), Some(Magic::Off));
        // Ordinary searches are left alone, even ones that mention an era.
        assert_eq!(magic("noir"), None);
        assert_eq!(magic("theme:"), None);
        assert_eq!(magic("theme:nope"), None);
        assert_eq!(magic("theme:noir trailer"), None);
    }

    #[test]
    fn ids_round_trip() {
        for e in Egg::ALL {
            assert_eq!(Egg::from_id(e.id()), Some(e));
            assert!(!e.toast().is_empty() && !e.label().is_empty());
        }
        assert_eq!(Egg::from_id(""), None);
    }

    #[test]
    fn sprites_are_rectangular_and_use_their_palette() {
        for e in [Egg::Win98, Egg::Nes, Egg::Snes] {
            let (rows, pal) = e.sprite();
            let w = rows[0].len();
            for r in rows {
                assert_eq!(r.len(), w, "{e:?}: {r}");
                for c in r.chars() {
                    assert!(c == '.' || pal.iter().any(|(k, _)| *k == c), "{e:?}: {c} not in palette");
                }
            }
        }
        assert_eq!(sprite_size(Egg::Nes), (12, 10));
    }

    #[test]
    fn active_egg_is_global() {
        set_active(Some(Egg::Snes));
        assert_eq!(active(), Some(Egg::Snes));
        set_active(None);
        assert_eq!(active(), None);
    }

    #[test]
    fn egg_themes_keep_text_readable() {
        // Contrast of text on its background stays at least 4.5:1.
        fn lum(c: Color32) -> f64 {
            let f = |v: u8| {
                let s = v as f64 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        }
        fn contrast(a: Color32, b: Color32) -> f64 {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for e in Egg::ALL {
            let t = e.theme();
            for bg in [t.bg, t.card, t.sidebar] {
                assert!(contrast(t.text, bg) >= 4.5, "{e:?}: text on {bg:?} is {:.1}", contrast(t.text, bg));
            }
        }
    }
}
