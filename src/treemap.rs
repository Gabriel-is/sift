//! The tree map's layout: a horizontal icicle (partition) of a size tree.
//! The folder being looked at fills the left column; its children split
//! the next column in proportion to their size (or file count), their
//! children the next, and so on to the right.
//!
//! Kept cheap: blocks thinner than a pixel or so aren't laid out (nor is
//! anything below them), the number of blocks is capped, and a folder's
//! type mix looks only a few levels down, with a node budget.

use std::collections::HashMap;

use eframe::egui::{pos2, Rect};

use crate::entries::{self, Kind};
use crate::space::scan::Node;

/// One laid-out block.
pub struct Block<'a> {
    pub rect: Rect,
    pub node: &'a Node,
    /// Child indices from the root of the layout.
    pub path: Vec<u32>,
    pub depth: usize,
}

/// The value a block is sized by.
pub fn value(n: &Node, by_count: bool) -> u64 {
    if by_count {
        if n.is_dir { n.files } else { n.files.max(1) }
    } else {
        n.size
    }
}

pub struct Layout<'a> {
    pub blocks: Vec<Block<'a>>,
    /// Columns used (the root's is 0).
    pub depths: usize,
    /// Stopped at the block cap.
    pub capped: bool,
}

/// Lay out `root` in `rect`, at most `max_depth` columns, skipping blocks
/// shorter than `min_h` points, at most `cap` blocks.
pub fn layout(root: &Node, rect: Rect, by_count: bool, max_depth: usize, min_h: f32, cap: usize) -> Layout<'_> {
    // Pass one: rows (y0, y1) and depth; columns come after, once the
    // deepest level shown is known.
    let mut raw: Vec<(f32, f32, usize, &Node, Vec<u32>)> = Vec::new();
    let mut capped = false;
    fn go<'a>(n: &'a Node, path: Vec<u32>, depth: usize, y0: f32, y1: f32, by_count: bool, max_depth: usize, min_h: f32, cap: usize, out: &mut Vec<(f32, f32, usize, &'a Node, Vec<u32>)>, capped: &mut bool) {
        if out.len() >= cap {
            *capped = true;
            return;
        }
        out.push((y0, y1, depth, n, path.clone()));
        if depth + 1 >= max_depth || !n.is_dir || n.children.is_empty() {
            return;
        }
        let sum: u64 = n.children.iter().map(|c| value(c, by_count)).sum();
        let total = value(n, by_count).max(sum).max(1) as f64;
        let span = (y1 - y0) as f64;
        let mut y = y0 as f64;
        for (i, c) in n.children.iter().enumerate() {
            let h = span * value(c, by_count) as f64 / total;
            if h >= min_h as f64 {
                let mut p = path.clone();
                p.push(i as u32);
                go(c, p, depth + 1, y as f32, (y + h) as f32, by_count, max_depth, min_h, cap, out, capped);
            }
            y += h;
        }
    }
    go(root, Vec::new(), 0, rect.top(), rect.bottom(), by_count, max_depth.max(1), min_h, cap, &mut raw, &mut capped);
    let depths = raw.iter().map(|r| r.2).max().unwrap_or(0) + 1;
    // The root column a little narrower than the rest when there's depth.
    let col = rect.width() / depths as f32;
    let blocks = raw
        .into_iter()
        .map(|(y0, y1, depth, node, path)| {
            let x0 = rect.left() + col * depth as f32;
            Block { rect: Rect::from_min_max(pos2(x0, y0), pos2(x0 + col, y1)), node, path, depth }
        })
        .collect();
    Layout { blocks, depths, capped }
}

/// The node at `path` (child indices) below `root`.
pub fn at<'a>(root: &'a Node, path: &[u32]) -> Option<&'a Node> {
    let mut n = root;
    for &i in path {
        n = n.children.get(i as usize)?;
    }
    Some(n)
}

/// The names along `path` (child indices) below `root`.
pub fn names(root: &Node, path: &[u32]) -> Vec<String> {
    let mut n = root;
    let mut out = Vec::new();
    for &i in path {
        let Some(c) = n.children.get(i as usize) else { break };
        out.push(c.name.clone());
        n = c;
    }
    out
}

/// A file node's type (the "N smaller files" stand-in has none).
pub fn file_kind(n: &Node) -> Option<Kind> {
    if n.is_dir || n.aggregate || n.unseen {
        return None;
    }
    Some(entries::kind_of(&entries::ext_of(&n.name), false))
}

/// Bytes and files per type below a node.
pub type Mix = [(u64, u64); 9];

pub fn kind_index(k: Kind) -> usize {
    match k {
        Kind::Folder => 0,
        Kind::Video => 1,
        Kind::Image => 2,
        Kind::Audio => 3,
        Kind::Document => 4,
        Kind::Code => 5,
        Kind::Archive => 6,
        Kind::App => 7,
        Kind::Other => 8,
    }
}

pub const KINDS: [Kind; 9] = [Kind::Folder, Kind::Video, Kind::Image, Kind::Audio, Kind::Document, Kind::Code, Kind::Archive, Kind::App, Kind::Other];

/// The type mix of the files below `n`, looking at most `levels` folders
/// down and at most `budget` nodes (biggest first, as the tree is sorted).
pub fn mix(n: &Node, levels: usize, budget: usize) -> Mix {
    let mut m: Mix = [(0, 0); 9];
    if let Some(k) = file_kind(n) {
        m[kind_index(k)] = (n.size, 1);
        return m;
    }
    let mut seen = 0usize;
    let mut queue: std::collections::VecDeque<(&Node, usize)> = std::collections::VecDeque::new();
    queue.push_back((n, 0));
    while let Some((x, lvl)) = queue.pop_front() {
        for c in &x.children {
            seen += 1;
            if seen > budget {
                return m;
            }
            if let Some(k) = file_kind(c) {
                let e = &mut m[kind_index(k)];
                e.0 += c.size;
                e.1 += 1;
            } else if c.is_dir && lvl + 1 < levels {
                queue.push_back((c, lvl + 1));
            }
        }
    }
    m
}

/// The type holding most of a mix, by bytes or by count (None: no files seen).
pub fn dominant(m: &Mix, by_count: bool) -> Option<Kind> {
    let (i, v) = m.iter().enumerate().map(|(i, (b, f))| (i, if by_count { *f } else { *b })).max_by_key(|x| x.1)?;
    (v > 0).then_some(KINDS[i])
}

/// Mixes worked out for blocks on screen, by node address. Cleared when
/// the tree changes (a recycle, a new scan).
#[derive(Default)]
pub struct MixCache {
    map: HashMap<usize, Mix>,
}

impl MixCache {
    pub fn get(&mut self, n: &Node) -> Mix {
        let key = n as *const Node as usize;
        if let Some(m) = self.map.get(&key) {
            return *m;
        }
        let m = mix(n, 4, 4000);
        if self.map.len() > 40_000 {
            self.map.clear();
        }
        self.map.insert(key, m);
        m
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn file(name: &str, size: u64) -> Node {
        Node { name: name.into(), size, files: 1, ..Node::default() }
    }

    fn dir(name: &str, mut children: Vec<Node>) -> Node {
        children.sort_by(|a, b| b.size.cmp(&a.size));
        Node { name: name.into(), size: children.iter().map(|c| c.size).sum(), files: children.iter().map(|c| c.files).sum(), is_dir: true, children, ..Node::default() }
    }

    fn sample() -> Node {
        dir("root", vec![
            dir("videos", vec![file("a.mp4", 600), file("b.mkv", 200)]),
            dir("docs", vec![file("x.pdf", 50), file("y.txt", 30), file("z.txt", 20)]),
            file("tiny.txt", 1),
        ])
    }

    #[test]
    fn icicle_splits_columns_by_size() {
        let t = sample();
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 901.0));
        let l = layout(&t, r, false, 8, 0.5, 1000);
        assert_eq!(l.depths, 3);
        assert!(!l.capped);
        // Root: the whole left column.
        assert_eq!(l.blocks[0].rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 901.0)));
        // videos holds 800 of 901: rows 0..800 in the second column.
        let v = l.blocks.iter().find(|b| b.node.name == "videos").unwrap();
        assert!((v.rect.height() - 800.0).abs() < 0.01);
        assert_eq!(v.rect.left(), 100.0);
        assert_eq!(v.path, vec![0]);
        let a = l.blocks.iter().find(|b| b.node.name == "a.mp4").unwrap();
        assert_eq!((a.depth, a.rect.left()), (2, 200.0));
        assert!((a.rect.height() - 600.0).abs() < 0.01);
        assert_eq!(names(&t, &a.path), vec!["videos".to_string(), "a.mp4".to_string()]);
        assert_eq!(at(&t, &a.path).unwrap().name, "a.mp4");
    }

    #[test]
    fn culls_tiny_blocks_and_caps() {
        let t = sample();
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 901.0));
        // tiny.txt is 1 point tall: culled at 2 points.
        let l = layout(&t, r, false, 8, 2.0, 1000);
        assert!(l.blocks.iter().all(|b| b.node.name != "tiny.txt"));
        let l = layout(&t, r, false, 8, 0.5, 3);
        assert_eq!(l.blocks.len(), 3);
        assert!(l.capped);
        // Depth limit.
        let l = layout(&t, r, false, 2, 0.5, 1000);
        assert_eq!(l.depths, 2);
    }

    #[test]
    fn by_count_sizes_by_files() {
        let t = sample();
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 600.0));
        let l = layout(&t, r, true, 8, 0.5, 1000);
        // 6 files: docs has 3 of them, half the height.
        let d = l.blocks.iter().find(|b| b.node.name == "docs").unwrap();
        assert!((d.rect.height() - 300.0).abs() < 0.01);
    }

    #[test]
    fn mix_and_dominant_type() {
        let t = sample();
        let m = mix(&t, 4, 1000);
        assert_eq!(m[kind_index(Kind::Video)], (800, 2));
        assert_eq!(m[kind_index(Kind::Document)], (101, 4));
        assert_eq!(dominant(&m, false), Some(Kind::Video));
        assert_eq!(dominant(&m, true), Some(Kind::Document));
        // One level only: just tiny.txt is seen.
        assert_eq!(dominant(&mix(&t, 1, 1000), false), Some(Kind::Document));
        assert_eq!(dominant(&[(0, 0); 9], false), None);
        let mut c = MixCache::default();
        assert_eq!(c.get(&t), m);
    }
}
