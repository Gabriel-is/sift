//! Storage over time: a compact snapshot after every scan, plus a small
//! sample of every drive's used space each time trees runs (hourly while it's
//! open), so the "Over time" tab has a line even before the second scan.
//! Both are JSON lines in trees' config folder.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::scan::{Node, ScanResult};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: i64,
    pub root: String,
    pub total: u64,
    pub files: u64,
    #[serde(default)]
    pub capacity: u64,
    #[serde(default)]
    pub free: u64,
    /// category id -> bytes
    pub cats: BTreeMap<String, u64>,
    /// Folder (relative to the root, `/`-separated, up to 2 levels) -> bytes.
    pub folders: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DriveSample {
    pub at: i64,
    /// mount point -> (capacity, free)
    pub d: BTreeMap<String, (u64, u64)>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn snapshots_file(dir: &Path) -> PathBuf {
    dir.join("scans.jsonl")
}

fn samples_file(dir: &Path) -> PathBuf {
    dir.join("drives.jsonl")
}

/// Same-root comparison key: case-insensitive on Windows, trailing slash ignored.
pub fn root_key(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.trim_end_matches(['/', '\\']);
    if cfg!(windows) { s.to_lowercase() } else { s.to_string() }
}

pub fn snapshot_of(r: &ScanResult) -> Snapshot {
    let mut folders = BTreeMap::new();
    fn walk(n: &Node, prefix: &str, depth: usize, out: &mut BTreeMap<String, u64>) {
        for c in n.children.iter().filter(|c| c.is_dir) {
            let key = if prefix.is_empty() { c.name.clone() } else { format!("{prefix}/{}", c.name) };
            // Only folders that matter, so the log stays small.
            if c.size >= 64 * 1024 * 1024 || depth == 0 {
                out.insert(key.clone(), c.size);
                if depth == 0 {
                    walk(c, &key, depth + 1, out);
                }
            }
        }
    }
    walk(&r.tree, "", 0, &mut folders);
    Snapshot {
        at: r.started,
        root: root_key(&r.root),
        total: r.tree.size,
        files: r.tree.files,
        capacity: r.volume.map(|v| v.0).unwrap_or(0),
        free: r.volume.map(|v| v.1).unwrap_or(0),
        cats: r.analysis.cats.iter().map(|(k, v)| (k.clone(), v.0)).collect(),
        folders,
    }
}

fn append_line<T: Serialize>(file: &Path, v: &T) {
    if let Some(d) = file.parent() {
        let _ = fs::create_dir_all(d);
    }
    if let (Ok(line), Ok(mut f)) = (serde_json::to_string(v), fs::OpenOptions::new().create(true).append(true).open(file)) {
        let _ = writeln!(f, "{line}");
    }
}

fn read_lines<T: for<'de> Deserialize<'de>>(file: &Path) -> Vec<T> {
    fs::read_to_string(file).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

pub fn record_scan(dir: &Path, r: &ScanResult) -> Snapshot {
    let s = snapshot_of(r);
    append_line(&snapshots_file(dir), &s);
    s
}

/// Earlier snapshots of this root, oldest first.
pub fn snapshots_for(dir: &Path, root: &Path) -> Vec<Snapshot> {
    let key = root_key(root);
    read_lines::<Snapshot>(&snapshots_file(dir)).into_iter().filter(|s| s.root == key).collect()
}

/// Record every drive's used space, at most once an hour.
pub fn sample_drives(dir: &Path) {
    let file = samples_file(dir);
    let last: Option<DriveSample> = read_lines(&file).pop();
    if last.is_some_and(|l| now() - l.at < 3600) {
        return;
    }
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut d = BTreeMap::new();
    for disk in disks.list() {
        if disk.total_space() == 0 {
            continue;
        }
        d.insert(disk.mount_point().to_string_lossy().into_owned(), (disk.total_space(), disk.available_space()));
    }
    if !d.is_empty() {
        append_line(&file, &DriveSample { at: now(), d });
    }
}

pub fn drive_samples(dir: &Path) -> Vec<DriveSample> {
    read_lines(&samples_file(dir))
}

/// Used bytes over time for one mount point: (at, used, capacity).
pub fn used_series(samples: &[DriveSample], mount: &str) -> Vec<(i64, u64, u64)> {
    samples.iter().filter_map(|s| s.d.get(mount).map(|(cap, free)| (s.at, cap.saturating_sub(*free), *cap))).collect()
}

/// Big jumps in used space between samples: (at, change in bytes; negative = freed).
pub fn big_changes(series: &[(i64, u64, u64)], min: u64) -> Vec<(i64, i64)> {
    series
        .windows(2)
        .filter_map(|w| {
            let d = w[1].1 as i64 - w[0].1 as i64;
            (d.unsigned_abs() >= min).then_some((w[1].0, d))
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct Delta {
    pub from: i64,
    pub to: i64,
    pub total: i64,
    /// category -> change, biggest change first
    pub cats: Vec<(String, i64)>,
    /// folder -> change, biggest change first (growth and shrinkage)
    pub folders: Vec<(String, i64)>,
}

/// What changed between two snapshots of the same root.
pub fn delta(a: &Snapshot, b: &Snapshot) -> Delta {
    fn diff(a: &BTreeMap<String, u64>, b: &BTreeMap<String, u64>) -> Vec<(String, i64)> {
        let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
        keys.sort();
        keys.dedup();
        let mut v: Vec<(String, i64)> = keys
            .into_iter()
            .map(|k| (k.clone(), *b.get(k).unwrap_or(&0) as i64 - *a.get(k).unwrap_or(&0) as i64))
            .filter(|(_, d)| *d != 0)
            .collect();
        v.sort_by_key(|(_, d)| std::cmp::Reverse(d.unsigned_abs()));
        v
    }
    Delta { from: a.at, to: b.at, total: b.total as i64 - a.total as i64, cats: diff(&a.cats, &b.cats), folders: diff(&a.folders, &b.folders) }
}

/// The last `n` months ending with the current one, as "YYYY-MM", oldest first.
pub fn month_keys(n: usize) -> Vec<String> {
    use chrono::Datelike;
    let t = chrono::Local::now();
    let (mut y, mut m) = (t.year(), t.month() as i32);
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(format!("{y:04}-{m:02}"));
        m -= 1;
        if m == 0 {
            m = 12;
            y -= 1;
        }
    }
    v.reverse();
    v
}

/// Bytes added per month (by file date), per category, for the chart:
/// rows aligned to `keys`, plus everything older.
pub fn month_series(months: &HashMap<String, HashMap<String, u64>>, keys: &[String]) -> (Vec<HashMap<String, u64>>, u64) {
    let mut rows = vec![HashMap::new(); keys.len()];
    let mut older = 0;
    for (k, cats) in months {
        match keys.iter().position(|x| x == k) {
            Some(i) => {
                for (c, b) in cats {
                    *rows[i].entry(c.clone()).or_insert(0) += b;
                }
            }
            None if keys.first().is_some_and(|f| k < f) => older += cats.values().sum::<u64>(),
            None => {}
        }
    }
    (rows, older)
}

/// Months that stand out: at least twice the median month and over `min` bytes.
pub fn big_months(keys: &[String], rows: &[HashMap<String, u64>], min: u64) -> Vec<(String, u64, String)> {
    let totals: Vec<u64> = rows.iter().map(|r| r.values().sum()).collect();
    let mut nz: Vec<u64> = totals.iter().copied().filter(|t| *t > 0).collect();
    if nz.is_empty() {
        return Vec::new();
    }
    nz.sort();
    let median = nz[nz.len() / 2];
    let mut v: Vec<(String, u64, String)> = keys
        .iter()
        .zip(rows)
        .zip(&totals)
        .filter(|(_, t)| **t >= min && **t >= 2 * median)
        .map(|((k, r), t)| {
            let top = r.iter().max_by_key(|(_, b)| **b).map(|(c, _)| c.clone()).unwrap_or_default();
            (k.clone(), *t, top)
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v.truncate(6);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(at: i64, cats: &[(&str, u64)], folders: &[(&str, u64)]) -> Snapshot {
        Snapshot {
            at,
            root: "r".into(),
            total: cats.iter().map(|c| c.1).sum(),
            files: 0,
            capacity: 0,
            free: 0,
            cats: cats.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            folders: folders.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    #[test]
    fn delta_orders_by_size_of_change() {
        let a = snap(1, &[("video", 100), ("docs", 50)], &[("Videos", 100), ("Old", 30)]);
        let b = snap(2, &[("video", 400), ("docs", 40), ("games", 20)], &[("Videos", 400)]);
        let d = delta(&a, &b);
        assert_eq!(d.total, 460 - 150);
        assert_eq!(d.cats[0], ("video".into(), 300));
        assert!(d.cats.contains(&("docs".into(), -10)));
        assert_eq!(d.folders, vec![("Videos".into(), 300), ("Old".into(), -30)]);
    }

    #[test]
    fn snapshots_round_trip_per_root() {
        let dir = std::env::temp_dir().join(format!("trees-hist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = snap(5, &[("video", 1)], &[]);
        s.root = root_key(Path::new("/data/"));
        append_line(&snapshots_file(&dir), &s);
        let mut other = s.clone();
        other.root = "elsewhere".into();
        append_line(&snapshots_file(&dir), &other);
        let got = snapshots_for(&dir, Path::new("/data"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].at, 5);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn months_and_big_months() {
        let keys = vec!["2026-10".to_string(), "2026-11".into(), "2026-12".into()];
        let mut m: HashMap<String, HashMap<String, u64>> = HashMap::new();
        m.entry("2026-10".into()).or_default().insert("docs".into(), 10);
        m.entry("2026-11".into()).or_default().insert("docs".into(), 12);
        m.entry("2026-12".into()).or_default().insert("video".into(), 500);
        m.entry("2020-01".into()).or_default().insert("photos".into(), 7);
        let (rows, older) = month_series(&m, &keys);
        assert_eq!(older, 7);
        assert_eq!(rows[2]["video"], 500);
        let big = big_months(&keys, &rows, 100);
        assert_eq!(big, vec![("2026-12".into(), 500, "video".into())]);
        assert_eq!(month_keys(14).len(), 14);
    }

    #[test]
    fn used_space_jumps() {
        let s = vec![(1, 100, 1000), (2, 105, 1000), (3, 400, 1000), (4, 150, 1000)];
        assert_eq!(big_changes(&s, 200), vec![(3, 295), (4, -250)]);
    }
}
