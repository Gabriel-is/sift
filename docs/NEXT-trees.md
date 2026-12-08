# Next: folders that say something (Gabe, 2026-12-08)

Decided in chat. Build after the usage hold lifts (late Wed Dec 9).

## Folder faces
- A folder tile shows a **face** instead of the folder icon. The faces:
  - peek inside: the first thumbnails and a count of the rest
  - how heavy: size, and its share of the parent or drive
  - what kind of stuff: a type strip
  - alive or cold: last change and an activity graph
  - it knows what it is: show, album, repo, game
  - badges
  - compression: what compressing it might save (below)
- **Shift+wheel** over a folder flips through its faces, the same gesture as skimming a video. **Shift+click** also steps to the next face.
- The plain folder icon only shows while a folder is still being counted.
- **Face decks.** Which faces are in the scroll, and in what order, can be set:
  - Smart by default, by folder kind: git repo, videos, photos, music, docs, generic.
  - The user edits a deck by adding, removing and reordering faces.
  - A rule applies **from here down**, to a folder and everything below it, or **from here up**, to its parents. The nearest rule wins.
  - Rules live in settings as path-prefix rules, kept small.
- **Hover to peek.** Rest the mouse on a folder and its top items show without opening it.

## The plain folder survives only as a joke (Easter egg themes)
- Typing a magic word into search swaps every face back to a "classic" folder, styled after an era.
- Each mode is there to make fun of a 45-year-old idea, not to be used. A dismissible banner says what the folder hid, for example "This folder is 412 GB. The old icon never told you that."
- They are all original art inspired by an era. No copied Microsoft, Nintendo or Xerox icons, sounds or fonts, since those are trademarks and copyrighted.
- `1981` / `xerox`: one-bit black-and-white desktop, where the folder icon began.
- `98` / `beige`: late-90s beige bevels, teal background, chunky gray buttons.
- `8bit`: NES-era chunky pixels and four colors.
- `16bit`: SNES-era pixels, more colors, slightly less awful.
- `classified` / `noir`: manila case files with CONFIDENTIAL stamps, a nod to scrub's detective Purrcy Tracy. Ask scrub main for Purrcy's style.
- Leave by Esc, clearing search, or the banner's "Back to the future" button. Nothing is saved.

## List view columns
Folder size, item count, newest change anywhere inside, and a type strip. Sortable.

## Tree map (right-click a folder → Tree map)
- A **horizontal** icicle: the root on the left and depth to the right. Each bar's height is its size.
- Click to zoom in, and there's a way back out.
- Color by the most common file type, measured by **count** or by **size** (a toggle).
- Reclaim spots stand out: build junk, caches, duplicates, files worth re-encoding or compressing.
- A node-link layout is an option.

## Folder actions
- Open the whole subtree: every file below, in one flat list.
- Tree map, What's using space, Compression estimate, Ask Claude.

## Compression estimate
- Sample files and compress the samples in memory with a small pure-Rust codec to estimate the saving per type.
- Skip types that are already compressed: video, jpg, png, zip, 7z.
- Offer Windows' built-in transparent compression on a folder, run through `compact`. Show the estimated saving before anything happens, and allow undoing it.

## Analysis → agents
- Every analysis (space, reclaim, compression, duplicates) gets two one-click copies:
  - the readable text exactly as shown
  - structured JSON for an agent
- The same analyses are exposed through `sift --mcp` tools. Claude comes first, and the format stays agent-neutral.

## Search
- One box. Results come in groups: this folder, deeper folders, then the rest of the PC.
- Filter tokens in the box: `type: size: changed: tag: person:`.
- Type-to-filter also reaches into subfolders.

## Rename sift → trees
- Decided by Gabe: no bridge release. We're pre-release, and only Gabe (and maybe James, from the zip) has sift. Rename everything outright: the repo, exe, installer, install folder, Start menu entry, the `--mcp` command, the shared-store app name and the asset names. Gabe and James reinstall from the new installer.
- Check that the name isn't taken.
- Icon: 20 riffs on Gabe's wallpaper tree were drawn in chat (an umbrella silhouette, sunset glow, swirl sky, teal mountains). He picks 2 or 3, and they get hand-tuned. Simplified versions are hand-drawn for 16 and 32 px. The .ico holds several sizes.

## Folder insights side panel
- When nothing is selected, the right pane shows a live picture of the folder you're in, in a calm, Apple-style layout that's quick to read. It grows out of today's folder preview.
- Cards, top to bottom:
  - Size, files and folders
  - A type ring or strip, by count or by size
  - An activity graph
  - The biggest items, each clickable
  - Live recent changes, fed by the folder watcher, for example "3 added, 2 min ago"
  - What's reclaimable here, and the compression estimate
  - Tags and people in this folder
  - Quick actions: Tree map, Open whole subtree, Ask Claude
- Each analysis card has two copy buttons, one readable and one structured for agents.
- It comes from the same data as the faces (the scan index plus lazy counts), so it's cheap to keep live.

## Constraints (every part)
- Light: a small download, a small cache on disk, and low CPU.
- Faces come from the saved scan index, with folders counted lazily in the background. That cache is invalidated by folder modified time, like quick rescans. The UI never blocks.
- Security matters, since file hosting is planned: never send paths, keep everything local by default, honor private folders.
