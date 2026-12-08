# sift

A file explorer for Windows with live video previews and a disk-space map.

sift does the everyday Explorer jobs (browse, tabs, copy/move/rename/delete
with undo, the real right-click menu with every shell extension, Properties,
Open with, search, drag and drop with Explorer) and adds:

- **Video previews like Scrub**: rest the mouse on a video and it plays,
  hopping through the file; Shift+wheel skims, a speaker button turns sound
  on, a thin bar seeks. The preview pane plays the selected video with full
  controls. Shift+right-click shows an info card with length, resolution,
  codecs, HDR, audio and subtitle tracks.
- **What's using space**: scan a drive or folder and get a sunburst map you
  can drill into, space by type (movies, TV, games, code, photos, build
  junk...), space added per month and what changed since the last scan, a
  used-space history for every drive, cleanup suggestions (build folders,
  caches, duplicates, old installers, re-encode candidates, the Recycle Bin)
  and the largest files, with recycling straight from those screens.
- **Test & feedback** (F1): a built-in checklist and notes, exported as a
  Markdown report. See [docs/TESTING.md](docs/TESTING.md).

Dark by default, with a light theme.

## Build

```
cargo run                                  # Linux/Windows, debug
scripts\fetch-libmpv.ps1                   # Windows: libmpv for video previews (vendor\mpv)
scripts/package-windows.sh                 # Linux: cross-build + zip for Windows (dist/)
cargo test
```

Rust + [egui](https://github.com/emilk/egui) (OpenGL). Video comes from
[libmpv](https://mpv.io), loaded at runtime: without it sift still runs, just
without video previews. On Linux install `libmpv2` (Debian/Ubuntu); the Windows
zip ships mpv's official LGPL build next to `sift.exe`.

Linux runs today for development (no native shell menu or Explorer
thumbnails there yet); Windows is the target.

## Layout

| File | What it does |
|---|---|
| `src/app.rs` | window, toolbar, sidebar, tabs, keyboard, actions |
| `src/browser.rs` | thumbnail grid, details list, preview pane, info card |
| `src/tab.rs` | per-tab state: listing, selection, history, search, watcher |
| `src/fileops.rs` | copy/move/recycle/delete jobs, conflicts, undo |
| `src/shell.rs` | Windows shell: context menus, clipboard, thumbnails, Properties |
| `src/preview.rs`, `mpv.rs`, `surface.rs`, `gl_procs.rs` | libmpv players rendering into GL textures |
| `src/thumbs.rs` | thumbnail workers and cache |
| `src/space/` | disk scan, categories, history, cleanup tips, their screens |
| `src/feedback.rs` | the Test & feedback window |

## Credits

The video preview engine comes from [scrub](https://github.com/Gabriel-is/scrub);
the storage categories, junk rules and cleanup ideas come from the Glass
widget's storage dashboard. Same author for both.

No license chosen yet.
