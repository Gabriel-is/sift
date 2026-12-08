sift 0.3.1 is a test build for Windows. If you installed 0.3.0, it updates itself the next time you close sift. Otherwise, install `sift-0.3.1-windows-x64-setup.exe`.

## What's new

- **Faster "What's using space" refreshes.** sift now re-reads only the folders that changed since the last scan and reuses everything else. On a 246 GB folder with 112,000 subfolders, the refresh went from 9 minutes to 36 seconds. The header tells you how many folders changed.
- **Full scans when they matter.** Small files changed in place don't show up in a quick refresh, so sift does a full read once a week. To do one now, Shift+click "Scan again".

## Please test

Open "What's using space" on a drive you scanned before, and click "Scan again". It should finish much faster, and the totals should match what you'd expect. If a size looks wrong, Shift+click "Scan again" for a full read and tell me whether the numbers changed (F1 → notes).
