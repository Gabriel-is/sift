sift is now **trees**. 0.4.0 is a test build for Windows. sift 0.3.x can't update itself to trees, so install `trees-0.4.0-windows-x64-setup.exe` once. It upgrades the sift install in place, moves "Open in trees" into Explorer's menu, and copies your sift settings and scans over. After that, updates are automatic again.

## What's new

- **New name, new icon.** A tree on a hill in front of the sun.
- **Folders that say something.** In the grid, a folder shows a face instead of a plain icon: a peek at its pictures and videos, how big it is, its mix of file types, how busy it's been, what kind of folder it is. Shift+wheel over a folder flips through its faces. Each kind of folder (git repo, videos, photos, code, downloads) has its own deck, and View → Folder faces… lets you change the decks and set rules for one folder, or for everything under it or above it.
- **Hover peek.** Rest on a folder for half a second to see its size, its type mix and its first few items.
- **Folder columns.** In the details view, folders show their real size, plus optional Items, Subfolders, Newest inside and Type mix columns (right-click the header).
- **Folder insights panel.** With nothing selected, the right pane describes the folder you're in: size, a type ring, activity, the biggest items, what just changed, and space you could get back. Ctrl+I toggles it.
- **Tree map.** Right-click a folder → Tree map. Folders become cards joined by pipes as thick as their size, colored by file type. Layout is Across, Down or Auto; lines are Rounded, Straight or Curved. Big folders show their biggest children, and the rest fold into a "+N more" card that opens as a list. It uses the extra room on a wide screen and stays tidy on a small one.
- **Search everything below.** The search box looks through this folder and every folder under it (or everywhere), and understands filters: `type:video`, `ext:mp4`, `size:>1gb`, `modified:<7d`, `tag:trip`, `fav`, `in:photos`, `"exact phrase"` and `-word`.
- **Open whole subtree.** Right-click a folder to list every file below it in one sortable view.
- **Compression estimate.** Right-click a folder to see how much smaller it would get compressed. It samples a few files of each type and changes nothing.
- **Copy and Copy for agents.** Every analysis has two copy buttons: readable text, and structured JSON for Claude or any other agent.
- **More for Claude.** The MCP server (Tools → Connect trees to Claude) can now summarize folders, read the tree map, search with filters and tags, and look up tags and favourites. Tools → Copy MCP config sets it up for other MCP clients.
- **Share on your home network.** Turn it on in Tools → Share on home network (it's off until you do). Right-click a file → Copy share link gives a link anyone on your Wi-Fi can open to download it, for files too big to text; links last a day and can be revoked in Tools → Shared links. Send to trees offers a file to another PC running trees: it accepts, pulls the file into Downloads, picks up where it left off if interrupted, and can pass it on. Tools → Phone shows a QR code for a page where your phone can send files to the PC. Computers that send to each other need the same home key (Shared links window).
- **Something hidden.** The old folder icon is still around, as a joke. Try typing `theme:` and a guess into the search box.

## Please test

Press F1. New sections cover folder faces, the tree map, search, sharing and the hidden themes.
