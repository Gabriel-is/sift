//! Small vector icons drawn with egui's painter, so they're crisp at any
//! scale and follow the theme's colors. Each draws into a square `r`.

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use crate::entries::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Forward,
    Up,
    Refresh,
    Search,
    Grid,
    List,
    Eye,
    Sun,
    Moon,
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Drive,
    Pie,
    Trash,
    SoundOn,
    SoundOff,
    Info,
    Plus,
    Close,
    Star,
    Pane,
    Folder,
    Terminal,
    Play,
    Pause,
    Sort,
    Tag,
    Person,
}

fn line(p: &Painter, pts: &[Pos2], s: Stroke) {
    p.add(Shape::line(pts.to_vec(), s));
}

pub fn paint(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let s = Stroke::new((r.width() / 11.0).clamp(1.2, 2.2), c);
    let w = r.width();
    let at = |x: f32, y: f32| pos2(r.left() + x * w, r.top() + y * r.height());
    match icon {
        Icon::Back => line(p, &[at(0.62, 0.22), at(0.34, 0.5), at(0.62, 0.78)], s),
        Icon::Forward => line(p, &[at(0.38, 0.22), at(0.66, 0.5), at(0.38, 0.78)], s),
        Icon::Up => {
            line(p, &[at(0.22, 0.56), at(0.5, 0.28), at(0.78, 0.56)], s);
            line(p, &[at(0.5, 0.3), at(0.5, 0.8)], s);
        }
        Icon::Refresh => {
            let c0 = r.center();
            let rad = w * 0.3;
            let pts: Vec<Pos2> = (0..=22).map(|i| {
                let a = -0.6 + i as f32 / 22.0 * 5.0;
                c0 + vec2(a.cos(), a.sin()) * rad
            }).collect();
            let end = *pts.last().unwrap();
            line(p, &pts, s);
            line(p, &[end + vec2(-w * 0.16, -w * 0.02), end, end + vec2(-w * 0.02, -w * 0.17)], s);
        }
        Icon::Search => {
            p.circle_stroke(at(0.44, 0.44), w * 0.22, s);
            line(p, &[at(0.6, 0.6), at(0.8, 0.8)], s);
        }
        Icon::Grid => {
            for (x, y) in [(0.2, 0.2), (0.55, 0.2), (0.2, 0.55), (0.55, 0.55)] {
                p.rect_stroke(Rect::from_min_size(at(x, y), vec2(w * 0.25, w * 0.25)), CornerRadius::same(2), s, StrokeKind::Middle);
            }
        }
        Icon::List => {
            for y in [0.28, 0.5, 0.72] {
                p.circle_filled(at(0.22, y), w * 0.05, c);
                line(p, &[at(0.36, y), at(0.82, y)], s);
            }
        }
        Icon::Eye => {
            let pts: Vec<Pos2> = (0..=20).map(|i| { let t = i as f32 / 20.0; at(0.12 + 0.76 * t, 0.5 - 0.26 * (t * std::f32::consts::PI).sin()) }).collect();
            let pts2: Vec<Pos2> = (0..=20).map(|i| { let t = i as f32 / 20.0; at(0.12 + 0.76 * t, 0.5 + 0.26 * (t * std::f32::consts::PI).sin()) }).collect();
            line(p, &pts, s);
            line(p, &pts2, s);
            p.circle_filled(r.center(), w * 0.1, c);
        }
        Icon::Sun => {
            p.circle_stroke(r.center(), w * 0.16, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                line(p, &[r.center() + d * w * 0.27, r.center() + d * w * 0.38], s);
            }
        }
        Icon::Moon => {
            // A crescent: the outer circle's arc outside the cut-out circle,
            // then the cut-out's arc back inside it.
            let c0 = r.center();
            let ro = w * 0.34;
            let ci = c0 + vec2(w * 0.17, -w * 0.13);
            let ri = w * 0.28;
            let dv = ci - c0;
            let d = dv.length();
            let tc = dv.y.atan2(dv.x);
            let delta = ((d * d + ro * ro - ri * ri) / (2.0 * d * ro)).clamp(-1.0, 1.0).acos();
            let eps = ((d * d + ri * ri - ro * ro) / (2.0 * d * ri)).clamp(-1.0, 1.0).acos();
            let n = 28;
            let mut pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = tc + delta + (std::f32::consts::TAU - 2.0 * delta) * i as f32 / n as f32;
                    c0 + vec2(a.cos(), a.sin()) * ro
                })
                .collect();
            let back = tc + std::f32::consts::PI;
            pts.extend((1..n).map(|i| {
                let a = back - eps + 2.0 * eps * i as f32 / n as f32;
                ci + vec2(a.cos(), a.sin()) * ri
            }));
            p.add(Shape::closed_line(pts, s));
        }
        Icon::Home => {
            line(p, &[at(0.16, 0.5), at(0.5, 0.2), at(0.84, 0.5)], s);
            line(p, &[at(0.26, 0.42), at(0.26, 0.8), at(0.74, 0.8), at(0.74, 0.42)], s);
        }
        Icon::Desktop => {
            p.rect_stroke(Rect::from_min_max(at(0.14, 0.2), at(0.86, 0.66)), CornerRadius::same(2), s, StrokeKind::Middle);
            line(p, &[at(0.5, 0.66), at(0.5, 0.8)], s);
            line(p, &[at(0.34, 0.8), at(0.66, 0.8)], s);
        }
        Icon::Documents => {
            line(p, &[at(0.26, 0.14), at(0.6, 0.14), at(0.76, 0.3), at(0.76, 0.86), at(0.26, 0.86), at(0.26, 0.14)], s);
            for y in [0.46, 0.6, 0.74] {
                line(p, &[at(0.36, y), at(0.66, y)], Stroke::new(s.width * 0.8, c));
            }
        }
        Icon::Downloads => {
            line(p, &[at(0.5, 0.16), at(0.5, 0.62)], s);
            line(p, &[at(0.3, 0.44), at(0.5, 0.64), at(0.7, 0.44)], s);
            line(p, &[at(0.2, 0.82), at(0.8, 0.82)], s);
        }
        Icon::Pictures => {
            p.rect_stroke(Rect::from_min_max(at(0.14, 0.22), at(0.86, 0.78)), CornerRadius::same(3), s, StrokeKind::Middle);
            line(p, &[at(0.2, 0.72), at(0.42, 0.48), at(0.58, 0.62), at(0.68, 0.54), at(0.8, 0.7)], s);
            p.circle_filled(at(0.66, 0.36), w * 0.06, c);
        }
        Icon::Music => {
            line(p, &[at(0.4, 0.72), at(0.4, 0.2), at(0.78, 0.14), at(0.78, 0.64)], s);
            p.circle_filled(at(0.32, 0.74), w * 0.1, c);
            p.circle_filled(at(0.7, 0.66), w * 0.1, c);
        }
        Icon::Videos | Icon::Play => {
            if icon == Icon::Videos {
                p.rect_stroke(Rect::from_min_max(at(0.12, 0.22), at(0.88, 0.78)), CornerRadius::same(3), s, StrokeKind::Middle);
            }
            let (a, b, cc) = if icon == Icon::Videos { (at(0.42, 0.36), at(0.42, 0.64), at(0.64, 0.5)) } else { (at(0.3, 0.2), at(0.3, 0.8), at(0.8, 0.5)) };
            p.add(Shape::convex_polygon(vec![a, cc, b], c, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(at(0.26, 0.2), at(0.42, 0.8)), CornerRadius::same(1), c);
            p.rect_filled(Rect::from_min_max(at(0.58, 0.2), at(0.74, 0.8)), CornerRadius::same(1), c);
        }
        Icon::Drive => {
            p.rect_stroke(Rect::from_min_max(at(0.12, 0.34), at(0.88, 0.7)), CornerRadius::same(3), s, StrokeKind::Middle);
            p.circle_filled(at(0.74, 0.52), w * 0.05, c);
            line(p, &[at(0.24, 0.52), at(0.5, 0.52)], Stroke::new(s.width * 0.8, c));
        }
        Icon::Pie => {
            p.circle_stroke(r.center(), w * 0.32, s);
            line(p, &[r.center(), at(0.5, 0.18)], s);
            line(p, &[r.center(), at(0.78, 0.66)], s);
            let pts: Vec<Pos2> = std::iter::once(r.center()).chain((0..=10).map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 10.0 * 2.1;
                r.center() + vec2(a.cos(), a.sin()) * w * 0.32
            })).collect();
            p.add(Shape::convex_polygon(pts, c.gamma_multiply(0.5), Stroke::NONE));
        }
        Icon::Trash => {
            line(p, &[at(0.18, 0.28), at(0.82, 0.28)], s);
            line(p, &[at(0.4, 0.28), at(0.42, 0.18), at(0.58, 0.18), at(0.6, 0.28)], s);
            line(p, &[at(0.26, 0.28), at(0.3, 0.84), at(0.7, 0.84), at(0.74, 0.28)], s);
        }
        Icon::SoundOn | Icon::SoundOff => {
            p.add(Shape::convex_polygon(vec![at(0.14, 0.4), at(0.3, 0.4), at(0.48, 0.22), at(0.48, 0.78), at(0.3, 0.6), at(0.14, 0.6)], c, Stroke::NONE));
            if icon == Icon::SoundOn {
                for (rad, i) in [(0.16f32, 0), (0.28, 1)] {
                    let pts: Vec<Pos2> = (0..=10).map(|k| {
                        let a = -0.8 + k as f32 / 10.0 * 1.6;
                        at(0.5, 0.5) + vec2(a.cos(), a.sin()) * w * rad
                    }).collect();
                    let _ = i;
                    line(p, &pts, s);
                }
            } else {
                line(p, &[at(0.6, 0.38), at(0.84, 0.62)], s);
                line(p, &[at(0.84, 0.38), at(0.6, 0.62)], s);
            }
        }
        Icon::Info => {
            p.circle_stroke(r.center(), w * 0.34, s);
            p.circle_filled(at(0.5, 0.32), w * 0.05, c);
            line(p, &[at(0.5, 0.44), at(0.5, 0.7)], s);
        }
        Icon::Plus => {
            line(p, &[at(0.5, 0.22), at(0.5, 0.78)], s);
            line(p, &[at(0.22, 0.5), at(0.78, 0.5)], s);
        }
        Icon::Close => {
            line(p, &[at(0.28, 0.28), at(0.72, 0.72)], s);
            line(p, &[at(0.72, 0.28), at(0.28, 0.72)], s);
        }
        Icon::Tag => {
            // A luggage tag: pointed left end, hole near the point.
            let pts = [at(0.14, 0.5), at(0.36, 0.24), at(0.86, 0.24), at(0.86, 0.76), at(0.36, 0.76), at(0.14, 0.5)];
            line(p, &pts, s);
            p.circle_stroke(at(0.36, 0.5), w * 0.06, s);
        }
        Icon::Person => {
            p.circle_stroke(at(0.5, 0.34), w * 0.15, s);
            line(p, &[at(0.22, 0.84), at(0.26, 0.68), at(0.38, 0.58), at(0.62, 0.58), at(0.74, 0.68), at(0.78, 0.84)], s);
        }
        Icon::Star => {
            let pts: Vec<Pos2> = (0..10).map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rad = if i % 2 == 0 { w * 0.36 } else { w * 0.15 };
                r.center() + vec2(a.cos(), a.sin()) * rad
            }).collect();
            let mut closed = pts.clone();
            closed.push(pts[0]);
            line(p, &closed, s);
        }
        Icon::Pane => {
            p.rect_stroke(Rect::from_min_max(at(0.14, 0.2), at(0.86, 0.8)), CornerRadius::same(2), s, StrokeKind::Middle);
            line(p, &[at(0.6, 0.2), at(0.6, 0.8)], s);
        }
        Icon::Folder => folder(p, r, c),
        Icon::Terminal => {
            p.rect_stroke(Rect::from_min_max(at(0.12, 0.2), at(0.88, 0.8)), CornerRadius::same(3), s, StrokeKind::Middle);
            line(p, &[at(0.26, 0.4), at(0.4, 0.52), at(0.26, 0.64)], s);
            line(p, &[at(0.48, 0.66), at(0.7, 0.66)], s);
        }
        Icon::Sort => {
            line(p, &[at(0.32, 0.2), at(0.32, 0.8)], s);
            line(p, &[at(0.18, 0.66), at(0.32, 0.8), at(0.46, 0.66)], s);
            line(p, &[at(0.68, 0.8), at(0.68, 0.2)], s);
            line(p, &[at(0.54, 0.34), at(0.68, 0.2), at(0.82, 0.34)], s);
        }
    }
}

/// A filled folder: a back panel with a tab, and a lighter front panel.
pub fn folder(p: &Painter, r: Rect, c: Color32) {
    // An Easter egg theme: every folder becomes that era's folder.
    if let Some(e) = crate::eggs::active() {
        return e.folder(p, r);
    }
    let w = r.width();
    let h = w * 0.78;
    let top = r.center().y - h / 2.0;
    let back = Rect::from_min_size(pos2(r.left(), top + h * 0.08), vec2(w, h * 0.92));
    let rr = (w * 0.07) as u8;
    p.rect_filled(Rect::from_min_size(pos2(r.left(), top), vec2(w * 0.42, h * 0.2)), CornerRadius::same(rr), c.gamma_multiply(0.82));
    p.rect_filled(back, CornerRadius::same(rr), c.gamma_multiply(0.82));
    let front = Rect::from_min_max(pos2(r.left(), top + h * 0.24), back.max);
    p.rect_filled(front, CornerRadius::same(rr), c);
    p.line_segment([front.left_top() + vec2(w * 0.04, h * 0.01), front.right_top() + vec2(-w * 0.04, h * 0.01)], Stroke::new((w / 60.0).max(1.0), Color32::from_white_alpha(70)));
}

/// A document with a folded corner and its extension on it, tinted by kind.
pub fn file(p: &Painter, r: Rect, kind: Kind, ext: &str, dark: bool) {
    let w = r.width();
    let doc = Rect::from_center_size(r.center(), vec2(w * 0.72, w * 0.9));
    let fold = w * 0.2;
    let base = if dark { Color32::from_rgb(58, 58, 62) } else { Color32::from_rgb(246, 246, 248) };
    let edge = if dark { Color32::from_rgb(86, 86, 92) } else { Color32::from_rgb(205, 205, 212) };
    let pts = vec![
        doc.left_top(),
        doc.right_top() - vec2(fold, 0.0),
        doc.right_top() + vec2(0.0, fold),
        doc.right_bottom(),
        doc.left_bottom(),
    ];
    p.add(Shape::convex_polygon(pts.clone(), base, Stroke::new(1.0_f32, edge)));
    p.add(Shape::convex_polygon(vec![doc.right_top() - vec2(fold, 0.0), doc.right_top() - vec2(fold, -fold), doc.right_top() + vec2(0.0, fold)], edge, Stroke::NONE));
    let tint = kind_color(kind);
    let band = Rect::from_min_max(pos2(doc.left(), doc.bottom() - w * 0.3), pos2(doc.right(), doc.bottom() - w * 0.12));
    if !ext.is_empty() && w >= 28.0 {
        p.rect_filled(band.shrink2(vec2(w * 0.06, 0.0)), CornerRadius::same(2), tint);
        let label: String = ext.to_uppercase().chars().take(4).collect();
        p.text(band.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional((w * 0.13).clamp(7.0, 16.0)), Color32::WHITE);
    } else {
        p.rect_filled(Rect::from_center_size(band.center(), vec2(doc.width() * 0.5, (w * 0.06).max(2.0))), CornerRadius::same(1), tint);
    }
}

pub fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Video => Color32::from_rgb(255, 120, 60),
        Kind::Image => Color32::from_rgb(48, 190, 88),
        Kind::Audio => Color32::from_rgb(255, 55, 95),
        Kind::Document => Color32::from_rgb(10, 132, 255),
        Kind::Code => Color32::from_rgb(90, 160, 220),
        Kind::Archive => Color32::from_rgb(172, 132, 84),
        Kind::App => Color32::from_rgb(120, 110, 240),
        Kind::Folder => Color32::from_rgb(100, 170, 255),
        Kind::Other => Color32::from_rgb(142, 142, 147),
    }
}

/// An icon button: a rounded hover background with the icon in it.
pub fn button(ui: &mut egui::Ui, icon: Icon, size: f32, on: bool, enabled: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let v = ui.visuals();
    let fg = if !enabled { v.weak_text_color().gamma_multiply(0.5) } else if on { v.selection.stroke.color } else { v.text_color() };
    if enabled && (resp.hovered() || on) {
        let bg = if on { v.widgets.active.bg_fill } else { v.widgets.hovered.bg_fill };
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
    }
    paint(ui.painter(), rect.shrink(size * 0.2), icon, fg);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}
