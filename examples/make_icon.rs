//! Rebuilds assets/trees.ico and assets/trees.png from docs/icon/*.svg
//! (drawn by docs/icon/render.js from docs/icon/settings.json).
//! `cargo run --example make_icon`
use std::path::Path;

fn render(svg: &Path, px: u32) -> Vec<u8> {
    let data = std::fs::read(svg).unwrap();
    let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).unwrap();
    let mut pm = resvg::tiny_skia::Pixmap::new(px, px).unwrap();
    let s = px as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    pm.encode_png().unwrap()
}

fn main() {
    let d = Path::new("docs/icon");
    // Each size uses the drawing made for it (fewer levels, heavier lines when small).
    let sizes: [(u32, &str); 7] = [(256, "trees-256.svg"), (128, "trees-256.svg"), (64, "trees-64.svg"), (48, "trees-64.svg"), (32, "trees-32.svg"), (24, "trees-32.svg"), (16, "trees-16.svg")];
    let pngs: Vec<(u32, Vec<u8>)> = sizes.iter().map(|(px, f)| (*px, render(&d.join(f), *px))).collect();
    std::fs::write("assets/trees.png", &pngs[0].1).unwrap();
    // ICO with PNG entries.
    let mut ico = vec![0u8, 0, 1, 0];
    ico.extend((pngs.len() as u16).to_le_bytes());
    let mut off = 6 + 16 * pngs.len() as u32;
    for (px, png) in &pngs {
        let b = if *px >= 256 { 0 } else { *px as u8 };
        ico.extend([b, b, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(off.to_le_bytes());
        off += png.len() as u32;
    }
    for (_, png) in &pngs {
        ico.extend(png);
    }
    std::fs::write("assets/trees.ico", ico).unwrap();
    println!("wrote assets/trees.ico ({} sizes) and assets/trees.png", pngs.len());
}
