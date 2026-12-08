//! sift: a file explorer with Scrub-style video previews (hover to play,
//! Shift+wheel to skim, Shift+right-click for info) and an Apple-like view
//! of what's using your disk space.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Some helpers (mpv events, drive flags, scan fields) are kept for features
// that are planned but not wired up yet.
#![allow(dead_code)]

mod app;
mod browser;
mod claude;
mod entries;
mod feedback;
mod fileops;
mod gl_procs;
mod icons;
#[allow(dead_code)] // wired into the UI next; see labels.rs
mod labels;
mod mcp;
mod mpv;
mod preview;
mod search;
mod settings;
mod shell;
mod space;
mod surface;
mod tab;
mod update;
mod theme;
mod thumbs;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // The updater's helper (a temp copy of sift.exe): install, then exit.
    if update::helper_main() {
        return Ok(());
    }
    // `sift --mcp`: no window, an MCP server on stdin/stdout for Claude (mcp.rs).
    if std::env::args().any(|a| a == "--mcp") {
        mcp::serve();
        return Ok(());
    }
    // `sift <folder>` opens that folder; a file opens its folder with it selected.
    let start = std::env::args_os().nth(1).map(PathBuf::from).and_then(|p| {
        let p = std::fs::canonicalize(&p).unwrap_or(p);
        if p.is_dir() { Some(p) } else { p.parent().map(|d| d.to_path_buf()) }
    });
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/sift.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default().with_title("sift").with_inner_size([1320.0, 840.0]).with_min_inner_size([720.0, 420.0]).with_drag_and_drop(true);
    if let Some(i) = icon {
        viewport = viewport.with_icon(i);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        // No GL vsync on Windows: with it, NVIDIA shows clear-only (blank)
        // frames when a video frame is drawn while other textures upload
        // (thumbnails), which reads as flicker. scrub hit the same wall; frames
        // are paced to the display by `surface::pace` instead. SIFT_VSYNC=1
        // restores GL vsync.
        vsync: std::env::var_os("SIFT_VSYNC").is_some() || !cfg!(windows),
        ..Default::default()
    };
    eframe::run_native("sift", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, start)))))
}
