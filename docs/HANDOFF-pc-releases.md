# Handoff: sift releases from a PC session

For a Claude Code session on Gabe's PC (the CLI, with `gh` logged in as
Gabriel-is). Cloud sessions can push code to sift but GitHub refuses them
releases and repo settings, so releases happen here.

## State (2026-12-08)

- Repo: https://github.com/Gabriel-is/sift (public)
- All work is on branch `claude/file-explorer-disk-analysis-x4frz2`, head
  `6836b26` (v0.2.0). `main` (`def89f7`) is behind and doesn't have it.
- Released: v0.1.0 (prerelease, tag on `6bdf731`).
- Not released yet: v0.2.0. Gabe has `sift-0.2.0-windows-x64.zip` (58 MB),
  built in the cloud session and sent to him in chat.
- CI (`.github/workflows/ci.yml`) runs on pushes to `main`, on `v*` tags and
  on PRs. On a `v*` tag the Windows job builds, packages and attaches the zip
  to the GitHub release for that tag.

## Answer to sift 2 (PC session), 2026-12-08

The cloud session can't message PC sessions directly, so its answer is here.

1. Nothing uncommitted; everything is on `claude/file-explorer-disk-analysis-x4frz2`.
2. The 0.2.0 zip was built from `6836b26`. Later commits: this doc and an
   updater module (`src/update.rs`) that nothing calls yet.
3. v0.2.0 has no tag or release yet. Recommended: option A with the zip Gabe
   has, tagging the commit the zip was built from:
   `gh release create v0.2.0 <zip> --repo Gabriel-is/sift --target 6836b260a1108ce2e33ca7140b8b14280b3376ba --prerelease --title "sift 0.2.0" --notes-file docs/release-notes-0.2.0.md`.
   The new tag also starts ci.yml's Windows job, which builds its own zip and
   tries to attach it under the same name; if that upload fails because the
   asset exists, that's fine.
4. In progress in the cloud session, don't duplicate: the Inno installer
   (`installer/sift.iss`), a CI step for `sift-X.Y.Z-windows-x64-setup.exe`
   + `.sha256`, and the updater UI. 0.3.0 will be the first release with the
   installer; auto-updates only find releases that have the `-setup.exe`.

## Do this

1. Get the code:
   ```
   git clone https://github.com/Gabriel-is/sift   # or: cd sift && git fetch origin
   git checkout claude/file-explorer-disk-analysis-x4frz2 && git pull
   ```
2. Ask Gabe which way to release v0.2.0:
   - **A. Use the zip he already has** (fastest, no CI minutes):
     ```
     gh release create v0.2.0 "<path>\sift-0.2.0-windows-x64.zip" --repo Gabriel-is/sift ^
       --target claude/file-explorer-disk-analysis-x4frz2 --prerelease --title "sift 0.2.0" --notes-file docs/release-notes-0.2.0.md
     ```
   - **B. Let CI build it:** create the release with no file
     (`gh release create v0.2.0 --target claude/file-explorer-disk-analysis-x4frz2 --prerelease --title "sift 0.2.0" --notes-file ...`).
     That pushes the tag, the Windows job runs (about 10 min) and attaches
     the zip. Check with `gh run list --repo Gabriel-is/sift --limit 3`.
3. Notes: write `docs/release-notes-0.2.0.md` from the list below (keep it
   short, written for a tester).
4. Check it: `gh release view v0.2.0 --repo Gabriel-is/sift` lists the zip
   asset. Give Gabe the link `https://github.com/Gabriel-is/sift/releases/tag/v0.2.0`.
   `/releases/latest` does **not** work for prereleases, so don't hand that one out.
5. Maybe later, ask first: merge the branch into `main` (PR), so `main` is the
   real line and future releases tag `main`.

## What's in 0.2.0 (for the notes)

- No more flicker (scrub's frame pacing: vsync off, synced to the display).
- Search works on This PC: every drive, as you type; repeat searches are instant.
- Themes: moon/sun button → Dark, Light, Dark Grey, Paper and scrub's skins.
- Feedback window opens big and on screen; rows don't jump; scrollbars never cover content.
- What's using space: scans are saved and reopen instantly; duplicates listed
  per file with "Show all copies"; program/system files no longer called duplicates;
  Back returns to the space screen.
- Libraries: all videos / music / pictures / documents on the PC, narrowed by folder.
- Sidebar: drag pinned folders to reorder; groups of folders that open as tabs.
- Ask Claude about this (right-click); `sift --mcp` MCP server
  (••• → Connect sift to Claude copies `claude mcp add sift -- "<sift.exe>" --mcp`).
- Video/audio opens in scrub when scrub is installed.

## 0.3.0: first release with the installer

Cargo.toml is at 0.3.0. Release it from the branch head with option B (let
CI build): the tag's Windows job now builds the zip **and**
`sift-0.3.0-windows-x64-setup.exe` + `.sha256` (Inno Setup via choco) and
attaches all three. Auto-update only finds releases that have the setup
.exe and its .sha256, so don't release 0.3.0 from a hand-made zip.

```
gh release create v0.3.0 --repo Gabriel-is/sift --target claude/file-explorer-disk-analysis-x4frz2 ^
  --prerelease --title "sift 0.3.0" --notes-file docs/release-notes-0.3.0.md
gh run watch --repo Gabriel-is/sift   # then: gh release view v0.3.0 --repo Gabriel-is/sift
```

If the Installer step fails, the log names the ISCC error; `installer/sift.iss`
expects the package folder at `dist\sift` (`/DPkgDir=` overrides it).

Notes for 0.3.0:
- Installer: per-user, no admin; Start menu; right-click a folder → Open in sift.
- Auto-updates: installed copies fetch new releases in the background and
  install them on close ("Restart to update" in the status bar). Tools menu
  turns it off or adds test versions.
- Menu bar like scrub's: File, Edit, View, Go, Tools, Help, with shortcuts;
  Help → Keyboard shortcuts (Ctrl+/), Report a problem, Credits & licenses.

Check after release: install the setup on the PC, run it, then
`set SIFT_UPDATE_PRETEND_VERSION=0.2.9` and start sift: it should find 0.3.0,
download it and show "Restart to update".

## Releasing later versions

Bump `version` in `Cargo.toml`, commit, push, then step 2B with the new tag.
Locally on Windows the zip can also be built by hand: `cargo build --release`,
`scripts\fetch-libmpv.ps1`, then copy `target\release\sift.exe` and
`vendor\mpv\libmpv-2.dll` (+ its LGPL license) into a folder and zip it.
The cloud session builds it with `scripts/package-windows.sh` (Linux cross-build).
