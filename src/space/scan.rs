//! The disk scan: walks a folder or drive in parallel, builds a size tree
//! for the map, and gathers the Glass-style analysis (categories, when space
//! was added, duplicates, junk, old downloads) in the same pass.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use super::categories as cat;

/// Files kept individually per folder in the tree; the rest of that folder's
/// files become one "N smaller files" entry, so a drive with millions of
/// files still fits comfortably in memory.
const FILES_PER_DIR: usize = 48;
/// Same name and size, at least this big: listed as a likely duplicate.
const DUPE_MIN: u64 = 50 * 1024 * 1024;
/// Videos at least this big that aren't HEVC/AV1 by name: re-encode candidates.
const REENCODE_MIN: u64 = 700 * 1024 * 1024;
/// Rough share a re-encode to HEVC gives back.
pub const REENCODE_SAVE: f64 = 0.45;
const LARGEST_KEEP: usize = 200;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub size: u64,
    /// Files under this node (1 for a file).
    pub files: u64,
    pub is_dir: bool,
    /// The "N smaller files" stand-in for a folder's small files.
    pub aggregate: bool,
    /// The part of a drive the scan couldn't see (system files, no access).
    pub unseen: bool,
    /// Couldn't be read (access denied).
    pub denied: bool,
    /// Newest modification time below this node (unix seconds).
    pub newest: i64,
    /// Sorted biggest first.
    pub children: Vec<Node>,
}

impl Node {
    /// Find a node by the names along the way from this one.
    pub fn at(&self, names: &[String]) -> Option<&Node> {
        let mut n = self;
        for name in names {
            n = n.children.iter().find(|c| &c.name == name)?;
        }
        Some(n)
    }

    /// Take a node out of the tree (after it was recycled), fixing sizes up
    /// the chain. Returns its size.
    pub fn remove(&mut self, names: &[String]) -> Option<u64> {
        let (last, path) = names.split_last()?;
        let mut chain: Vec<*mut Node> = vec![self as *mut Node];
        let mut n: &mut Node = self;
        for name in path {
            n = n.children.iter_mut().find(|c| &c.name == name)?;
            chain.push(n as *mut Node);
        }
        let i = n.children.iter().position(|c| &c.name == last)?;
        let gone = n.children.remove(i);
        for p in chain {
            // SAFETY: each pointer is a distinct ancestor; no other borrows are live.
            let p = unsafe { &mut *p };
            p.size = p.size.saturating_sub(gone.size);
            p.files = p.files.saturating_sub(gone.files);
        }
        Some(gone.size)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Junk {
    pub path: PathBuf,
    /// "build", "marked", "cache"
    pub kind: Cow<'static, str>,
    pub reason: Cow<'static, str>,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dupe {
    pub name: String,
    pub size: u64,
    pub paths: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Analysis {
    /// category id -> (bytes, files)
    pub cats: HashMap<String, (u64, u64)>,
    /// "YYYY-MM" -> category id -> bytes (by file date)
    pub months: HashMap<String, HashMap<String, u64>>,
    /// Biggest files: (bytes, path, category)
    pub largest: Vec<(u64, PathBuf, String)>,
    pub dupes: Vec<Dupe>,
    pub junk: Vec<Junk>,
    /// Re-encode candidates: (files, bytes), plus the folders holding most.
    pub reencode: (u64, u64),
    pub reencode_dirs: Vec<(PathBuf, u64, u64)>,
    /// Installers/archives in Downloads older than 30 days: (files, bytes) + biggest.
    pub downloads_old: (u64, u64),
    pub downloads_top: Vec<(u64, PathBuf)>,
    /// Extension -> (bytes, files), biggest first.
    pub exts: Vec<(String, u64, u64)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanResult {
    pub root: PathBuf,
    pub tree: Node,
    pub analysis: Analysis,
    pub started: i64,
    pub seconds: f64,
    /// (capacity, free) of the volume holding the root.
    pub volume: Option<(u64, u64)>,
}

pub struct ScanJob {
    pub root: PathBuf,
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub dirs: AtomicU64,
    pub current: Mutex<String>,
    pub cancel: AtomicBool,
    pub done: AtomicBool,
    pub result: Mutex<Option<ScanResult>>,
    pub started: std::time::Instant,
}

#[derive(Default)]
struct Acc {
    cats: HashMap<String, (u64, u64)>,
    months: HashMap<String, HashMap<String, u64>>,
    largest: BinaryHeap<Reverse<(u64, PathBuf, String)>>,
    dupes: HashMap<(u64, String), Vec<PathBuf>>,
    junk: Vec<Junk>,
    reencode: (u64, u64),
    reencode_dirs: HashMap<PathBuf, (u64, u64)>,
    downloads_old: (u64, u64),
    downloads_top: BinaryHeap<Reverse<(u64, PathBuf)>>,
    exts: HashMap<String, (u64, u64)>,
}

fn push_top<T: Ord>(heap: &mut BinaryHeap<Reverse<T>>, item: T, cap: usize) {
    if heap.len() >= cap {
        if let Some(Reverse(min)) = heap.peek() {
            if &item <= min {
                return;
            }
        }
    }
    heap.push(Reverse(item));
    if heap.len() > cap {
        heap.pop();
    }
}

impl Acc {
    fn merge(&mut self, o: Acc) {
        for (k, (b, n)) in o.cats {
            let e = self.cats.entry(k).or_default();
            e.0 += b;
            e.1 += n;
        }
        for (m, cats) in o.months {
            let e = self.months.entry(m).or_default();
            for (c, b) in cats {
                *e.entry(c).or_default() += b;
            }
        }
        for Reverse(x) in o.largest {
            push_top(&mut self.largest, x, LARGEST_KEEP);
        }
        for (k, v) in o.dupes {
            self.dupes.entry(k).or_default().extend(v);
        }
        self.junk.extend(o.junk);
        self.reencode.0 += o.reencode.0;
        self.reencode.1 += o.reencode.1;
        for (k, (n, b)) in o.reencode_dirs {
            let e = self.reencode_dirs.entry(k).or_default();
            e.0 += n;
            e.1 += b;
        }
        self.downloads_old.0 += o.downloads_old.0;
        self.downloads_old.1 += o.downloads_old.1;
        for Reverse(x) in o.downloads_top {
            push_top(&mut self.downloads_top, x, 20);
        }
        for (k, (b, n)) in o.exts {
            let e = self.exts.entry(k).or_default();
            e.0 += b;
            e.1 += n;
        }
    }
}

struct Ctx<'a> {
    job: &'a ScanJob,
    acc: Mutex<Acc>,
    now: i64,
    /// Hard links seen (Unix): counted once.
    inodes: Mutex<HashSet<(u64, u64)>>,
    #[cfg(unix)]
    root_dev: u64,
}

/// Which junk folder a directory is, if any, and its category.
fn junk_kind(path_l: &str, name_l: &str, has_cargo: bool) -> Option<(&'static str, &'static str, &'static str)> {
    cat::marked_junk_dir(name_l)
        .map(|r| ("marked", r, "junk"))
        .or_else(|| {
            cat::build_junk_dir(name_l)
                .or_else(|| (name_l == "target" && has_cargo).then_some("Rust build output (cargo clean)"))
                .map(|r| ("build", r, "buildjunk"))
        })
        .or_else(|| cat::cache_dir(path_l, name_l).map(|r| ("cache", r, "apps")))
}

fn secs(t: std::io::Result<SystemTime>) -> Option<i64> {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64)
}

#[cfg(windows)]
fn is_placeholder(md: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x40000;
    const RECALL_ON_DATA: u32 = 0x400000;
    md.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA) != 0
}
#[cfg(not(windows))]
fn is_placeholder(_md: &fs::Metadata) -> bool {
    false
}

/// Bytes a file really takes on disk. Unix: allocated blocks (sparse files
/// and hard links stop over-counting). Windows: its length.
#[cfg(unix)]
fn disk_bytes(ctx: &Ctx, md: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    if md.nlink() > 1 && !ctx.inodes.lock().unwrap().insert((md.dev(), md.ino())) {
        return 0;
    }
    md.blocks() * 512
}
#[cfg(not(unix))]
fn disk_bytes(_ctx: &Ctx, md: &fs::Metadata) -> u64 {
    md.len()
}

/// Mounts that aren't real files (Linux): skipped like a different drive.
#[cfg(unix)]
fn other_filesystem(ctx: &Ctx, md: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    md.dev() != ctx.root_dev
}

struct DirInfo {
    /// Category forced by a junk folder above, and the index of that junk entry.
    forced: Option<(&'static str, usize)>,
    in_repo: bool,
}

fn scan_dir(ctx: &Ctx, path: &Path, name: String, info: DirInfo) -> Node {
    let job = ctx.job;
    let mut node = Node { name, is_dir: true, ..Default::default() };
    if job.cancel.load(Ordering::Relaxed) {
        return node;
    }
    let rd = match fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => {
            node.denied = true;
            return node;
        }
    };
    job.dirs.fetch_add(1, Ordering::Relaxed);
    let entries: Vec<fs::DirEntry> = rd.flatten().collect();
    let in_repo = info.in_repo || entries.iter().any(|e| e.file_name() == ".git");
    let has_cargo = entries.iter().any(|e| e.file_name() == "Cargo.toml");

    let mut local = Acc::default();
    let mut files: Vec<Node> = Vec::new();
    let mut subdirs: Vec<(PathBuf, String, DirInfo)> = Vec::new();
    let mut junk_here: Vec<Junk> = Vec::new();
    let mut file_bytes = 0u64;
    let mut forced_bytes = (0u64, 0u64);

    for e in entries {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue; // links and junctions: never followed (no loops, no double counts)
        }
        let p = e.path();
        let fname = e.file_name().to_string_lossy().into_owned();
        let name_l = fname.to_lowercase();
        if ft.is_dir() {
            let path_l = cat::norm(&p.to_string_lossy());
            #[cfg(unix)]
            if let Ok(md) = e.metadata() {
                if other_filesystem(ctx, &md) {
                    continue;
                }
            }
            let mut forced = info.forced;
            if forced.is_none() {
                if let Some((kind, reason, c)) = junk_kind(&path_l, &name_l, has_cargo) {
                    junk_here.push(Junk { path: p.clone(), kind: kind.into(), reason: reason.into(), bytes: 0, files: 0 });
                    // Index fixed up when merged (local index for now).
                    forced = Some((c, usize::MAX - (junk_here.len() - 1)));
                }
            }
            subdirs.push((p, fname, DirInfo { forced, in_repo }));
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        if is_placeholder(&md) {
            continue; // cloud-only files take no space here
        }
        let size = disk_bytes(ctx, &md);
        let mtime = secs(md.modified()).unwrap_or(ctx.now);
        let born = secs(md.created()).unwrap_or(mtime);
        node.newest = node.newest.max(mtime);
        file_bytes += size;
        job.files.fetch_add(1, Ordering::Relaxed);
        job.bytes.fetch_add(size, Ordering::Relaxed);

        let path_l = cat::norm(&p.to_string_lossy());
        let c: String = match info.forced {
            Some((c, _)) => {
                forced_bytes.0 += size;
                forced_bytes.1 += 1;
                c.to_string()
            }
            None => cat::classify(&path_l, &name_l, None, in_repo, &[]).to_string(),
        };
        let ce = local.cats.entry(c.clone()).or_default();
        ce.0 += size;
        ce.1 += 1;
        // When it was added: created (copying keeps modified, not created),
        // but never later than modified for files copied from elsewhere.
        *local.months.entry(cat::month_key(born.min(mtime))).or_default().entry(c.clone()).or_default() += size;
        let ext = cat::ext_of(&name_l).to_string();
        let xe = local.exts.entry(if ext.is_empty() { "(none)".into() } else { ext.clone() }).or_default();
        xe.0 += size;
        xe.1 += 1;
        push_top(&mut local.largest, (size, p.clone(), c.clone()), LARGEST_KEEP);
        if size >= DUPE_MIN {
            local.dupes.entry((size, name_l.clone())).or_default().push(p.clone());
        }
        if size >= REENCODE_MIN && cat::is_video(&ext) && matches!(c.as_str(), "movies" | "tv" | "private" | "video") && !cat::name_says_efficient(&name_l) {
            local.reencode.0 += 1;
            local.reencode.1 += size;
            let r = local.reencode_dirs.entry(path.to_path_buf()).or_default();
            r.0 += 1;
            r.1 += size;
        }
        if c == "archives" && path_l.contains("\\downloads\\") && ctx.now - mtime.max(born) > 30 * 86_400 {
            local.downloads_old.0 += 1;
            local.downloads_old.1 += size;
            push_top(&mut local.downloads_top, (size, p.clone()), 20);
        }
        files.push(Node { name: fname, size, files: 1, newest: mtime, ..Default::default() });
    }

    if !(files.is_empty() && subdirs.is_empty()) {
        // Show progress on the folder being read.
        if let Ok(mut cur) = job.current.try_lock() {
            *cur = path.to_string_lossy().into_owned();
        }
    }

    // Register junk folders found here in the shared list so their sizes can
    // be filled in as their insides are scanned; remap local indices.
    let mut base = 0usize;
    if !junk_here.is_empty() || !local.cats.is_empty() || forced_bytes.1 > 0 {
        let mut acc = ctx.acc.lock().unwrap();
        base = acc.junk.len();
        acc.junk.extend(junk_here);
        if let Some((_, idx)) = info.forced {
            let j = &mut acc.junk[idx];
            j.bytes += forced_bytes.0;
            j.files += forced_bytes.1;
        }
        acc.merge(local);
    }
    let subdirs: Vec<(PathBuf, String, DirInfo)> = subdirs
        .into_iter()
        .map(|(p, n, mut i)| {
            if let Some((c, idx)) = i.forced {
                if idx > usize::MAX / 2 {
                    i.forced = Some((c, base + (usize::MAX - idx)));
                }
            }
            (p, n, i)
        })
        .collect();

    let mut children: Vec<Node> = subdirs.into_par_iter().map(|(p, n, i)| scan_dir(ctx, &p, n, i)).collect();

    files.sort_by(|a, b| b.size.cmp(&a.size));
    if files.len() > FILES_PER_DIR {
        let rest: Vec<Node> = files.split_off(FILES_PER_DIR - 1);
        let n = rest.len() as u64;
        files.push(Node {
            name: format!("{n} smaller files"),
            size: rest.iter().map(|f| f.size).sum(),
            files: n,
            aggregate: true,
            newest: rest.iter().map(|f| f.newest).max().unwrap_or(0),
            ..Default::default()
        });
    }
    node.files = files.iter().map(|f| f.files).sum::<u64>() + children.iter().map(|c| c.files).sum::<u64>();
    node.size = file_bytes + children.iter().map(|c| c.size).sum::<u64>();
    node.newest = node.newest.max(children.iter().map(|c| c.newest).max().unwrap_or(0));
    children.extend(files);
    children.sort_by(|a, b| b.size.cmp(&a.size));
    node.children = children;
    node
}

/// (capacity, free) of the volume holding `path`, matched by the longest
/// mount point that contains it.
pub fn volume_of(path: &Path) -> Option<(u64, u64)> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = canon.to_string_lossy().to_lowercase().replace("\\\\?\\", "");
    disks
        .list()
        .iter()
        .filter(|d| s.starts_with(&d.mount_point().to_string_lossy().to_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (d.total_space(), d.available_space()))
}

/// Is `path` the root of a drive or mount (so the unscanned remainder of
/// the drive belongs in the map)?
pub fn is_volume_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Start a scan on a background thread.
pub fn start(root: PathBuf) -> Arc<ScanJob> {
    let job = Arc::new(ScanJob {
        root: root.clone(),
        files: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        current: Mutex::new(String::new()),
        cancel: AtomicBool::new(false),
        done: AtomicBool::new(false),
        result: Mutex::new(None),
        started: std::time::Instant::now(),
    });
    let j = job.clone();
    std::thread::Builder::new()
        .name("sift-scan".into())
        .spawn(move || {
            let r = run(&j);
            *j.result.lock().unwrap() = r;
            j.done.store(true, Ordering::Release);
        })
        .expect("spawn scan");
    job
}

/// Scan synchronously (used by `start` and by tests).
pub fn run(job: &ScanJob) -> Option<ScanResult> {
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let root = &job.root;
    #[cfg(unix)]
    let root_dev = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(root).map(|m| m.dev()).unwrap_or(0)
    };
    let ctx = Ctx {
        job,
        acc: Mutex::new(Acc::default()),
        now: started,
        inodes: Mutex::new(HashSet::new()),
        #[cfg(unix)]
        root_dev,
    };
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string());
    let path_l = cat::norm(&root.to_string_lossy());
    let in_repo = root.ancestors().any(|a| a.join(".git").exists());
    // A scan started inside a junk folder still counts it as junk.
    let mut tree = {
        let name_l = name.to_lowercase();
        let forced = junk_kind(&path_l, &name_l, root.parent().is_some_and(|p| p.join("Cargo.toml").exists()));
        let info = match forced {
            Some((kind, reason, c)) => {
                let mut acc = ctx.acc.lock().unwrap();
                acc.junk.push(Junk { path: root.clone(), kind: kind.into(), reason: reason.into(), bytes: 0, files: 0 });
                DirInfo { forced: Some((c, acc.junk.len() - 1)), in_repo }
            }
            None => DirInfo { forced: None, in_repo },
        };
        scan_dir(&ctx, root, name, info)
    };
    if job.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let volume = volume_of(root);
    let mut acc = ctx.acc.into_inner().unwrap();
    if is_volume_root(root) {
        if let Some((cap, free)) = volume {
            let unseen = cap.saturating_sub(free).saturating_sub(tree.size);
            // Only worth a slice when it's noticeable.
            if unseen > cap / 500 {
                tree.children.push(Node { name: "System & unreadable".into(), size: unseen, unseen: true, ..Default::default() });
                tree.children.sort_by(|a, b| b.size.cmp(&a.size));
                tree.size += unseen;
                let e = acc.cats.entry("system".into()).or_default();
                e.0 += unseen;
            }
        }
    }
    let analysis = finish(acc);
    Some(ScanResult { root: root.clone(), tree, analysis, started, seconds: job.started.elapsed().as_secs_f64(), volume })
}

fn finish(acc: Acc) -> Analysis {
    let mut largest: Vec<_> = acc.largest.into_iter().map(|r| r.0).collect();
    largest.sort_by(|a, b| b.0.cmp(&a.0));
    let mut dupes: Vec<Dupe> = acc
        .dupes
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|((size, name), paths)| Dupe { name, size, paths })
        .collect();
    dupes.sort_by_key(|d| Reverse(d.size * (d.paths.len() as u64 - 1)));
    dupes.truncate(100);
    let mut junk: Vec<Junk> = acc.junk.into_iter().filter(|j| j.bytes > 0).collect();
    junk.sort_by_key(|j| Reverse(j.bytes));
    let mut rd: Vec<(PathBuf, u64, u64)> = acc.reencode_dirs.into_iter().map(|(p, (n, b))| (p, n, b)).collect();
    rd.sort_by_key(|x| Reverse(x.2));
    rd.truncate(40);
    let mut dl: Vec<_> = acc.downloads_top.into_iter().map(|r| r.0).collect();
    dl.sort_by_key(|x| Reverse(x.0));
    let mut exts: Vec<(String, u64, u64)> = acc.exts.into_iter().map(|(k, (b, n))| (k, b, n)).collect();
    exts.sort_by_key(|x| Reverse(x.1));
    exts.truncate(40);
    Analysis {
        cats: acc.cats,
        months: acc.months,
        largest,
        dupes,
        junk,
        reencode: acc.reencode,
        reencode_dirs: rd,
        downloads_old: acc.downloads_old,
        downloads_top: dl,
        exts,
    }
}

/// A job to `run` on the calling thread (tests, `sift --mcp`).
pub fn test_job(root: PathBuf) -> ScanJob {
    ScanJob {
        root,
        files: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        current: Mutex::new(String::new()),
        cancel: AtomicBool::new(false),
        done: AtomicBool::new(false),
        result: Mutex::new(None),
        started: std::time::Instant::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, n: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; n]).unwrap();
    }

    #[test]
    fn builds_tree_and_analysis() {
        let d = std::env::temp_dir().join(format!("sift-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        write(&d.join("Movies/Heat (1995).mkv"), 400_000);
        write(&d.join("proj/.git/HEAD"), 10);
        write(&d.join("proj/node_modules/pkg/index.js"), 50_000);
        write(&d.join("proj/src/main.rs"), 1_000);
        for i in 0..60 {
            write(&d.join(format!("many/f{i}.txt")), 100 + i);
        }
        let job = test_job(d.clone());
        let r = run(&job).unwrap();
        let t = &r.tree;
        // Sizes on disk are rounded up to blocks on Linux, so compare loosely.
        assert!(t.size >= 400_000 + 50_000 + 1_000);
        assert_eq!(t.files, 1 + 1 + 1 + 1 + 60);
        assert_eq!(t.children[0].name, "Movies", "biggest first");
        let many = t.children.iter().find(|c| c.name == "many").unwrap();
        assert_eq!(many.children.len(), FILES_PER_DIR);
        let agg = many.children.iter().find(|c| c.aggregate).unwrap();
        assert_eq!(agg.files, 60 - (FILES_PER_DIR as u64 - 1));
        assert_eq!(many.files, 60);
        // node_modules counted as build junk with its size.
        let j = r.analysis.junk.iter().find(|j| j.kind == "build").unwrap();
        assert!(j.path.ends_with("node_modules") && j.files == 1 && j.bytes >= 50_000);
        // Saved scans round-trip (the space view reopens from them).
        let bytes = bincode::serialize(&r).unwrap();
        let back: ScanResult = bincode::deserialize(&bytes).unwrap();
        assert_eq!((back.tree.size, back.tree.files, back.analysis.junk.len()), (t.size, t.files, r.analysis.junk.len()));
        assert!(r.analysis.cats.get("buildjunk").is_some_and(|c| c.1 == 1));
        assert!(r.analysis.cats.get("movies").is_some_and(|c| c.1 == 1));
        assert!(r.analysis.cats.get("code").is_some(), "files in a git repo count as code");
        assert_eq!(r.analysis.largest[0].1, d.join("Movies/Heat (1995).mkv"));
        assert!(!r.analysis.months.is_empty());
        assert!(job.files.load(Ordering::Relaxed) == 64);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn remove_fixes_sizes_up_the_chain() {
        let mut root = Node { name: "r".into(), size: 30, files: 3, is_dir: true, ..Default::default() };
        let mut a = Node { name: "a".into(), size: 20, files: 2, is_dir: true, ..Default::default() };
        a.children = vec![Node { name: "x".into(), size: 15, files: 1, ..Default::default() }, Node { name: "y".into(), size: 5, files: 1, ..Default::default() }];
        root.children = vec![a, Node { name: "b".into(), size: 10, files: 1, ..Default::default() }];
        assert_eq!(root.remove(&["a".into(), "x".into()]), Some(15));
        assert_eq!((root.size, root.files), (15, 2));
        assert_eq!(root.at(&["a".into()]).unwrap().size, 5);
        assert!(root.remove(&["nope".into()]).is_none());
    }
}
