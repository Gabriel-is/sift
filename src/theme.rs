//! Look and feel: a calm, Apple-like palette in dark (default) and light,
//! system fonts where we can find them, roomy rounded controls.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub selected_strong: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub text_faint: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub danger: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub folder: Color32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: Color32::from_rgb(28, 28, 30),
            sidebar: Color32::from_rgb(36, 36, 39),
            panel: Color32::from_rgb(32, 32, 35),
            card: Color32::from_rgb(44, 44, 48),
            hover: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            selected: Color32::from_rgba_unmultiplied(10, 132, 255, 56),
            selected_strong: Color32::from_rgb(10, 132, 255),
            text: Color32::from_rgb(242, 242, 247),
            text_weak: Color32::from_rgb(174, 174, 178),
            text_faint: Color32::from_rgb(110, 110, 115),
            line: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            accent: Color32::from_rgb(10, 132, 255),
            danger: Color32::from_rgb(255, 69, 58),
            good: Color32::from_rgb(48, 209, 88),
            warn: Color32::from_rgb(255, 159, 10),
            folder: Color32::from_rgb(100, 170, 255),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            bg: Color32::from_rgb(255, 255, 255),
            sidebar: Color32::from_rgb(242, 242, 245),
            panel: Color32::from_rgb(248, 248, 250),
            card: Color32::from_rgb(244, 244, 247),
            hover: Color32::from_rgba_unmultiplied(0, 0, 0, 12),
            selected: Color32::from_rgba_unmultiplied(0, 110, 245, 46),
            selected_strong: Color32::from_rgb(0, 122, 255),
            text: Color32::from_rgb(28, 28, 30),
            text_weak: Color32::from_rgb(99, 99, 102),
            text_faint: Color32::from_rgb(160, 160, 165),
            line: Color32::from_rgba_unmultiplied(0, 0, 0, 22),
            accent: Color32::from_rgb(0, 122, 255),
            danger: Color32::from_rgb(255, 59, 48),
            good: Color32::from_rgb(40, 180, 80),
            warn: Color32::from_rgb(230, 140, 0),
            folder: Color32::from_rgb(64, 150, 245),
        }
    }

    pub fn get(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.panel_fill = self.bg;
        v.window_fill = self.card;
        v.extreme_bg_color = if self.dark { Color32::from_rgb(22, 22, 24) } else { Color32::from_rgb(236, 236, 240) };
        v.faint_bg_color = self.panel;
        v.override_text_color = Some(self.text);
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.selected_strong.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0_f32, self.text);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_stroke = Stroke::new(1.0_f32, self.line);
        v.window_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if self.dark { 120 } else { 40 }) };
        v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(if self.dark { 110 } else { 36 }) };
        let r = CornerRadius::same(7);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_weak);
        // Buttons get a soft fill so they read as buttons in both themes.
        v.widgets.inactive.weak_bg_fill = if self.dark { Color32::from_rgb(52, 52, 57) } else { Color32::from_rgb(232, 232, 237) };
        v.widgets.inactive.bg_fill = self.card;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.hovered.weak_bg_fill = if self.dark { Color32::from_rgb(64, 64, 70) } else { Color32::from_rgb(220, 220, 226) };
        v.widgets.hovered.bg_fill = self.hover;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.active.weak_bg_fill = self.selected;
        v.widgets.active.bg_fill = self.selected;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.open.weak_bg_fill = self.hover;
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.interact_size.y = 26.0;
            s.spacing.scroll = egui::style::ScrollStyle::floating();
            s.spacing.scroll.floating_width = 8.0;
            s.interaction.selectable_labels = false;
            use egui::{FontId, TextStyle};
            s.text_styles = [
                (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
                (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
                (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
                (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
            ]
            .into();
        });
    }
}

/// Use the system's UI font: Segoe UI Variable / Segoe UI on Windows,
/// Ubuntu / Cantarell / Inter on Linux. egui's own fonts stay as fallbacks
/// (they carry the symbols and emoji).
pub fn install_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = if cfg!(windows) {
        &[r"C:\Windows\Fonts\SegUIVar.ttf", r"C:\Windows\Fonts\segoeui.ttf"]
    } else if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc"]
    } else {
        &[
            "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
            "/usr/share/fonts/cantarell/Cantarell-VF.otf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
    };
    let mut fonts = FontDefinitions::default();
    let mut added = false;
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("system".into(), std::sync::Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system".into());
            added = true;
            break;
        }
    }
    // CJK and other scripts in file names: Windows' own fonts as fallbacks.
    if cfg!(windows) {
        for (key, path) in [("cjk", r"C:\Windows\Fonts\YuGothM.ttc"), ("symbols", r"C:\Windows\Fonts\seguisym.ttf")] {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(key.into(), std::sync::Arc::new(FontData::from_owned(bytes)));
                fonts.families.entry(FontFamily::Proportional).or_default().push(key.into());
            }
        }
    }
    if added || cfg!(windows) {
        ctx.set_fonts(fonts);
    }
}

/// Category colors for charts (stable per category id).
pub fn category_color(id: &str, dark: bool) -> Color32 {
    let (r, g, b) = match id {
        "movies" => (255, 69, 58),
        "tv" => (255, 125, 70),
        "private" => (200, 90, 160),
        "video" => (255, 159, 10),
        "games" => (191, 90, 242),
        "code" => (100, 210, 255),
        "buildjunk" => (120, 140, 160),
        "photos" => (48, 209, 88),
        "music" => (255, 55, 95),
        "docs" => (10, 132, 255),
        "archives" => (172, 142, 104),
        "apps" => (94, 92, 230),
        "junk" => (142, 142, 147),
        "system" => (90, 90, 96),
        _ => (99, 210, 190),
    };
    let c = Color32::from_rgb(r, g, b);
    if dark { c } else { c.gamma_multiply(0.92) }
}

/// Distinct hues for the sunburst's top-level slices.
pub fn ring_color(i: usize, depth: usize, dark: bool) -> Color32 {
    const HUES: [(u8, u8, u8); 10] = [
        (10, 132, 255),
        (48, 209, 88),
        (255, 159, 10),
        (191, 90, 242),
        (255, 69, 58),
        (100, 210, 255),
        (255, 214, 10),
        (255, 55, 95),
        (94, 92, 230),
        (99, 230, 190),
    ];
    let (r, g, b) = HUES[i % HUES.len()];
    // Deeper rings get lighter (dark mode) or paler (light mode).
    let t = (depth as f32 * if dark { 0.13 } else { 0.16 }).min(0.6);
    let mix = |c: u8| -> u8 {
        let target = 255.0;
        (c as f32 * (1.0 - t) + target * t) as u8
    };
    Color32::from_rgb(mix(r), mix(g), mix(b))
}
