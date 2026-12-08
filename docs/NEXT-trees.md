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
- Gabe likes "trees". Icon options A to F were drawn in chat; he hasn't picked one.
- Before renaming:
  - The updater only knows `sift-X.Y.Z-windows-x64-setup.exe`. One bridge release has to ship under both names, or installed copies stop updating.
  - The repo, install folder, Start menu entry, the `sift --mcp` command and the shared-store app name all change.
  - Check the name isn't taken.

## Constraints (every part)
- Light: a small download, a small cache on disk, and low CPU.
- Faces come from the saved scan index, with folders counted lazily in the background. That cache is invalidated by folder modified time, like quick rescans. The UI never blocks.
- Security matters, since file hosting is planned: never send paths, keep everything local by default, honor private folders.
