# sift: brain dump from the cloud session (2026-12-08)

Written for sift-2 (the PC session), which takes over sift from here. The
cloud session stops after this file.

## Where things are

- Branch `claude/file-explorer-disk-analysis-x4frz2`. Everything is committed
  and pushed; nothing is half-written. Head after this file: the commit that
  adds it, on top of `97f65c2` (sift-2's 0.2.0 release notes).
- `Cargo.toml` is **0.3.0**. Last cloud checks on `6248364`: `cargo test`
  63 passed (1 ignored), `cargo build --release --target x86_64-pc-windows-gnu`
  compiles, clippy has 12 style warnings (sort_by_key, is_multiple_of, one
  collapsible if, one complex type) and no correctness lints (CI runs
  `clippy -D clippy::correctness`).
- Released: v0.1.0 (6bdf731), v0.2.0 (6836b26, by sift-2).

## Pieces and their state

| Piece | State | Next step |
|---|---|---|
| Inno installer `installer/sift.iss` | Written, ported from scrub's `installer/scrub.iss`. **Never compiled**: Inno doesn't run on Linux. | First real run is CI's "Installer" step on the v0.3.0 tag. Or by hand on the PC: package into `dist\sift`, then `ISCC.exe /DAppVersion=0.3.0 /DPkgDir=..\dist\sift installer\sift.iss`. |
| CI setup.exe + .sha256 (`.github/workflows/ci.yml`, windows job) | Written, YAML parses, **never run** (CI only runs on main, v* tags, PRs, workflow_dispatch). | Watch the first tag run. Could dry-run it first with workflow_dispatch on the branch (no release attach without a tag). |
| Updater core `src/update.rs` | Done, unit-tested (parsing, pick, sha256, allowed URLs, switches). Ported from scrub's `crates/scrub/src/update.rs`. | Real test on Windows (below). |
| Updater UI (`src/app.rs`: `poll_update`, `update_status`, `on_exit`; Tools menu) | Done, builds. Status bar shows "Restart to update to X" / "X is out" link / download %. Toast after an update from the helper's note (`take_outcome`). | Real test on Windows. |
| Menu bar `src/app/menubar.rs` | Done, screenshot-checked on Linux/Xvfb. Replaced the ••• menu. Help: keyboard shortcuts (Ctrl+/), feedback checklist, report a problem, what's new, credits & licenses, libmpv-missing notice, version. | Look at it on Windows; Gabe/James feedback. |

### Testing the updater on the PC

1. Install `sift-0.3.0-windows-x64-setup.exe` from the release.
2. `set SIFT_UPDATE_PRETEND_VERSION=0.2.9` then start the installed sift from
   that console. It should find 0.3.0, download it to the work dir, verify the
   .sha256 and show "Restart to update to 0.3.0".
3. Click it: sift closes, a temp copy of sift runs with `--apply-update`,
   runs the setup with `/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS
   /CURRENTUSER` (or `/ALLUSERS` when installed under Program Files), then
   relaunches sift, which toasts the outcome.

How it decides:
- Only copies with `unins000.exe` beside `sift.exe` install updates
  (`can_install`). The zip build only says a new version is out.
- `pick()` takes the highest version newer than the running one, prereleases
  included when `update_prerelease` (default **true**, since every sift
  release so far is a prerelease). `release_entry` drops releases missing a
  fully uploaded `sift-X.Y.Z-windows-x64-setup.exe` + `.sha256`, so v0.1.0 and
  v0.2.0 are invisible to it. That's why 0.3.0 must come from CI, not a hand zip.
- Downloads only from github.com / objects.githubusercontent.com hosts;
  redirects are followed by hand and re-checked (`allowed_url`).
- Checks at start if the last check is over 1 h old, then every 6 h while
  running (`check_due`; work dir `%TEMP%\sift-update`), plus
  manual "Check for updates".

## 0.3.0: ready?

Code-wise yes: release with option B (`docs/HANDOFF-pc-releases.md`, section
"0.3.0"). The real risk is the never-run Installer step. Likely failure spots:
- `choco install innosetup` path: the step assumes
  `${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe`.
- `SetupIconFile=..\assets\sift.ico` and `OutputDir=..\dist` are relative to
  the .iss; CI passes an absolute `/DPkgDir`. The setup lands in `dist\`, which
  is what the sha256 line and the attach step expect.
- The Zip step renames `dist/sift` *after* the installer step; keep that order.
If the step fails, fix the .iss/ci.yml, delete the release and tag, and
re-create it (or push a fix and re-tag).

Write `docs/release-notes-0.3.0.md` (contents in the release handoff).

## Asked for and not done

- **Real scan diff** for What's using space ("save it and just diff it").
  Done instead: scans saved with bincode (`config_dir/scans/<hash>.bin`),
  shown instantly, refreshed in the background when older than 120 s, with
  "what changed since the last scan". A true incremental diff needs the NTFS
  USN journal (admin rights / volume handle). Not started.
- **scrub plays every audio type**: sift already opens video and audio in
  scrub when scrub is installed (`Action::OpenInScrub`, 0.2.0). The ask that
  scrub itself handle all audio formats went to scrub-main on the bus; whether
  scrub did it is unknown here.
- **Linux build**: sift compiles and runs on Linux for development (Xvfb is
  how the cloud session looked at it), but has no native shell menu, no
  Explorer thumbnails, no packaging, and the updater/installer are
  Windows-only. No Linux release work was done. If Gabe asked for a Linux
  build in a chat this session never saw, it's not started.
- **scrub's menu features**: ported without waiting for scrub-main's answer.
  A follow-up on the bus (thread 6375dec9, message 07bd9b70) asks scrub-main
  for anything else sift should get. Check that thread for a reply. Not
  ported on purpose: scrub's own title bar (borderless window with drawn
  min/max/close and resize edges). It's a lot of Win32 for little gain in a
  file explorer; sift keeps the native frame with the menu row under it.
- **Merge the branch into main**: never done; main (`def89f7`) is far behind.
  Ask Gabe first (PR).

## Known bugs and soft spots

- Nothing below has been seen on real Windows by this session; the PC/James
  are the only real test.
- **Frame pacing** (`surface::pace`, vsync off on Windows) is scrub's
  flicker fix. `SIFT_VSYNC=1` turns vsync back on, `SIFT_NO_PACE=1` turns the
  pacing off, to tell flicker from pacing bugs.
- **Search**: This PC search keeps every name in memory (`search::Walk`,
  global cache, refreshed after 60 s). Big drives = a lot of RAM. Results are
  capped at 50,000 (`MAX_RESULTS`).
- **Space cache**: bump `CACHE_VERSION` in `src/space/view.rs` whenever a
  scan struct in `src/space/scan.rs` changes, or old caches deserialize into
  garbage or fail.
- **Ask Claude** opens a terminal running `claude` if the CLI is on PATH,
  else `claude.ai/new?q=...`. Long prompts make long URLs; the prompt is kept
  short on purpose.
- **Native context menu**: "Ask Claude about this" is inserted with
  `InsertMenuW`, id `0x8001` (`src/shell.rs`). Shell extensions use ids from
  the range given to `QueryContextMenu`; keep that range below 0x8000.
- **Duplicates**: `space::tips::worth_deduping` hides dll/exe/system-folder
  copies. Edit that list rather than special-casing in the views.

## Design decisions and why

- **libmpv loaded at run time** (libloading): sift runs without it (no video
  previews, Help menu says why), and the LGPL DLL can be swapped.
- **egui/glow + mpv rendering into GL textures**: the scrub approach, so
  hover previews are real video, not thumbnails.
- **Per-user installer, no admin** (`PrivilegesRequired=lowest` + dialog
  override): updates can install silently with no UAC prompt.
- **Install on exit, not in the middle of a session**: never yank the
  window away while someone is moving files.
- **`.sha256` next to the setup, checked before running it**: the updater
  runs a downloaded .exe; the hash plus GitHub-only hosts is the minimum.
- **Theme is `Copy`, one table** (`Theme::all()`): Dark, Light, Dark Grey,
  Paper + 13 scrub skins; the theme name is saved in settings.
- **MCP over stdio inside the same exe** (`sift --mcp`): nothing to install;
  `claude mcp add sift -- "<sift.exe>" --mcp`.

## Things that didn't work

- **vsync on Windows** flickered; replaced by the DWM pacing above.
- **Borrowing `&Walk` inside a rayon scope** (lifetime errors): `visit` takes
  `Arc<Walk>` and clones it per spawn.
- **Talking to sift-2 directly**: SendMessage gave 401 and remote
  send_message was refused (untrusted device). The repo is the channel; the
  fix (a trust confirmation) is Gabe's call and wasn't requested.
- **A full scan diff without admin**: no cheap way; see above.

## How the cloud session tested

- `cargo test`, `cargo clippy`, and
  `cargo build --release --target x86_64-pc-windows-gnu` (mingw).
- UI under Xvfb:
  `SIFT_NO_PACE=1 xvfb-run -s "-screen 0 1400x900x24" bash -c 'target/debug/sift & sleep 5; import -window root shot.png; kill %1'`.
- MCP: pipe JSON-RPC lines into `sift --mcp` (initialize, tools/list,
  tools/call search_files).
- Env vars: `SIFT_CONFIG_DIR` (throwaway config), `SIFT_TEST_DIR`,
  `SIFT_OPEN_FEEDBACK` (feedback window open at start), `SIFT_LIBMPV`
  (libmpv path), `SIFT_MPV_LOG`, `SIFT_MUTE`, `SIFT_VSYNC`, `SIFT_NO_PACE`,
  `SIFT_UPDATE_PRETEND_VERSION`.

## Cross-build and packaging gotchas

- `scripts/package-windows.sh` (Linux): needs the `x86_64-pc-windows-gnu`
  target, mingw-w64, curl, unzip, zip. libmpv is pinned (v0.42.0) with a
  SHA-256; a new mpv version needs a new hash. Makes the **zip only**, no
  installer.
- The `windows` crate is 0.62; new Win32 calls usually need a new feature
  in Cargo.toml (`CreateWaitableTimerExW` needed `Win32_Security`).
- CI windows job: `scripts/fetch-libmpv.ps1 -Dest dist/sift` drops mpv's
  `LICENSE.LGPL`, which the Package step renames to
  `libmpv-LICENSE.LGPL.txt` (the .iss expects that name).
- Gabe's PC: C: is full (scrub-main broadcast). Put cargo target dirs and
  scratch on F:, e.g. `set CARGO_TARGET_DIR=F:\dev\sift-target`.

## Feedback checklist

`src/feedback.rs` holds James's checklist (F1). New items for 0.3.0:
installer, autoupdate, menubar. Notes export as Markdown or open a GitHub
issue (`issue_url`, body cut at 6,000 chars).
