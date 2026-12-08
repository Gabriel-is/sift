//! `trees --mcp`: an MCP server on stdin/stdout, so Claude (Claude Code,
//! Claude Desktop) can use trees' fast search, folder listings and disk
//! analysis as tools. Register it once:
//!
//!   claude mcp add trees -- "C:\path\to\trees.exe" --mcp
//!
//! Newline-delimited JSON-RPC 2.0, as MCP's stdio transport specifies. Only
//! reads: no tool here moves, renames or deletes anything.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::entries::{self, Entry, Kind};
use crate::space::{scan, tips, view};

const PROTOCOL: &str = "2025-06-18";

pub fn serve() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

/// One message in, at most one reply out (notifications get none).
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // a notification (initialized, cancelled...): nothing to say
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL);
            Ok(json!({
                "protocolVersion": asked,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "trees", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "trees is the user's file explorer. Use these tools to find files fast (search_files searches every drive), list folders, and see what's using disk space. They only read; they never change files."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match call(name, &args) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        _ => Err((-32601, format!("unknown method {method}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "search_files",
            "description": "Find files and folders by name on every drive (or below one folder). Words must all appear in the name; * and ? are wildcards (*.mkv); \"quoted phrases\" and -word work. Filters can go in the query too: type:video|image|audio|doc|code|archive, ext:mp4, size:>1gb or size:<10mb, modified:<7d or modified:2026, in:<folder name>. Or pass kind to list every video/audio/image/document. Fast: names are kept in memory after the first walk.",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string", "description": "Words in the name, e.g. \"tax 2024\" or \"*.pdf\""},
                "kind": {"type": "string", "enum": ["video", "audio", "image", "document", "archive", "app", "code"], "description": "Instead of (or with) query: files of this kind"},
                "folder": {"type": "string", "description": "Only below this folder (default: every drive)"},
                "limit": {"type": "integer", "description": "Most results to return (default 100, max 2000)"},
                "sort": {"type": "string", "enum": ["name", "size", "modified"], "description": "Default: size, biggest first"}
            }}
        },
        {
            "name": "list_folder",
            "description": "What's in a folder: names, sizes, dates, folders first.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"},
                "limit": {"type": "integer", "description": "Default 300"}
            }, "required": ["path"]}
        },
        {
            "name": "file_info",
            "description": "Size, type, dates and attributes of one file or folder (folders: total size of everything inside).",
            "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}
        },
        {
            "name": "disk_usage",
            "description": "What's using space in a folder or drive: biggest subfolders, space by file type, largest files and cleanup ideas (duplicates, build junk, old downloads). Uses trees' saved scan when there is one; otherwise scans (a whole drive takes ~10-60 s).",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string", "description": "Folder or drive, e.g. C:\\\\ or C:\\\\Users\\\\me"},
                "rescan": {"type": "boolean", "description": "Ignore the saved scan"}
            }, "required": ["path"]}
        },
        {
            "name": "compression_estimate",
            "description": "Estimate how much a folder (or files) would shrink if compressed: samples a few files per type (already-compressed types like video, jpg and zip are skipped), compresses the samples in memory and extrapolates. Reads only; changes nothing.",
            "inputSchema": {"type": "object", "properties": {
                "paths": {"type": "array", "items": {"type": "string"}, "description": "Folders and/or files"}
            }, "required": ["paths"]}
        },
        {
            "name": "list_drives",
            "description": "Drives with their size and free space.",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

fn call(name: &str, a: &Value) -> Result<String, String> {
    let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
    match name {
        "search_files" => {
            let query = s("query").unwrap_or_default();
            let kind = s("kind").map(|k| parse_kind(&k)).transpose()?;
            if query.trim().is_empty() && kind.is_none() {
                return Err("Give a query, a kind, or both.".into());
            }
            let limit = a.get("limit").and_then(Value::as_u64).unwrap_or(100).clamp(1, 2000) as usize;
            let folder = s("folder").map(PathBuf::from);
            let roots: Vec<PathBuf> = crate::shell::drives().into_iter().map(|d| d.mount).collect();
            let m = match kind {
                Some(k) => crate::search::Matcher::of_kind(k),
                None => crate::search::Matcher::new(&query),
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let p = crate::search::start_with(m, folder.clone(), &roots, tx, Arc::new(AtomicBool::new(false)), eframe::egui::Context::default());
            let t0 = Instant::now();
            while !p.done.load(Ordering::Acquire) && t0.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut found: Vec<Entry> = rx.try_iter().flatten().collect();
            if kind.is_some() && !query.trim().is_empty() {
                found.retain(|e| entries::matches_filter(&e.name, &query));
            }
            match s("sort").as_deref() {
                Some("name") => found.sort_by(|x, y| entries::natural_cmp(&x.name, &y.name)),
                Some("modified") => found.sort_by(|x, y| y.modified.cmp(&x.modified)),
                _ => found.sort_by(|x, y| y.size.cmp(&x.size)),
            }
            let total = found.len();
            let bytes: u64 = found.iter().map(|e| e.size).sum();
            let mut out = format!(
                "{total} match{} ({}) in {:.1} s, {} items looked at{}.\n",
                if total == 1 { "" } else { "es" },
                entries::human_size(bytes),
                t0.elapsed().as_secs_f64(),
                p.scanned.load(Ordering::Relaxed),
                if p.capped.load(Ordering::Relaxed) { "; stopped early (too many matches)" } else { "" }
            );
            for e in found.iter().take(limit) {
                out.push_str(&line(e, true));
            }
            if total > limit {
                out.push_str(&format!("… {} more (raise limit or narrow the search)\n", total - limit));
            }
            Ok(out)
        }
        "list_folder" => {
            let p = PathBuf::from(s("path").ok_or("path is required")?);
            let limit = a.get("limit").and_then(Value::as_u64).unwrap_or(300) as usize;
            let mut v = entries::list_dir(&p).map_err(|e| format!("Can't read {}: {e}", p.display()))?;
            v.sort_by(|x, y| y.is_dir.cmp(&x.is_dir).then(entries::natural_cmp(&x.name, &y.name)));
            let mut out = format!("{} ({} items)\n", p.display(), v.len());
            for e in v.iter().take(limit) {
                out.push_str(&line(e, false));
            }
            if v.len() > limit {
                out.push_str(&format!("… {} more\n", v.len() - limit));
            }
            Ok(out)
        }
        "file_info" => {
            let p = PathBuf::from(s("path").ok_or("path is required")?);
            let e = Entry::from_path(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let mut out = format!("{}\ntype: {}\n", p.display(), entries::type_label(&e));
            if e.is_dir {
                let (bytes, files) = dir_size(&p);
                out.push_str(&format!("size: {} in {files} files\n", entries::human_size(bytes)));
            } else {
                out.push_str(&format!("size: {} ({} bytes)\n", entries::human_size(e.size), e.size));
            }
            out.push_str(&format!("modified: {}\ncreated: {}\n", entries::full_time(e.modified), entries::full_time(e.created)));
            if e.hidden || e.readonly || e.is_link {
                out.push_str(&format!("attributes:{}{}{}\n", if e.hidden { " hidden" } else { "" }, if e.readonly { " read-only" } else { "" }, if e.is_link { " link" } else { "" }));
            }
            Ok(out)
        }
        "compression_estimate" => {
            let paths: Vec<PathBuf> = a.get("paths").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(PathBuf::from).collect()).unwrap_or_default();
            if paths.is_empty() {
                return Err("paths is required".into());
            }
            let job = crate::compress::start(paths, || {});
            let t0 = Instant::now();
            while !job.is_done() && t0.elapsed() < Duration::from_secs(300) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let e = job.result().ok_or("The estimate didn't finish.")?;
            Ok(format!("{}
{}", e.to_text(), serde_json::to_string_pretty(&e.to_json()).unwrap_or_default()))
        }
        "disk_usage" => {
            let p = PathBuf::from(s("path").ok_or("path is required")?);
            let rescan = a.get("rescan").and_then(Value::as_bool).unwrap_or(false);
            let r = match (!rescan).then(|| view::load_scan(&p)).flatten() {
                Some(r) => r,
                None => {
                    let job = scan::test_job(p.clone());
                    let r = scan::run(&job).ok_or("The scan didn't finish.")?;
                    let _ = view::save_scan(&r);
                    r
                }
            };
            Ok(usage_report(&r))
        }
        "list_drives" => {
            let mut out = String::new();
            for d in crate::shell::drives() {
                out.push_str(&format!("{}  {}  {} free of {}\n", d.mount.display(), d.label, entries::human_size(d.free), entries::human_size(d.total)));
            }
            Ok(out)
        }
        _ => Err(format!("Unknown tool {name}")),
    }
}

fn parse_kind(k: &str) -> Result<Kind, String> {
    Ok(match k {
        "video" => Kind::Video,
        "audio" => Kind::Audio,
        "image" => Kind::Image,
        "document" => Kind::Document,
        "archive" => Kind::Archive,
        "app" => Kind::App,
        "code" => Kind::Code,
        _ => return Err(format!("Unknown kind {k}")),
    })
}

fn line(e: &Entry, full: bool) -> String {
    let name = if full { e.path.display().to_string() } else { e.name.clone() };
    if e.is_dir {
        format!("[dir]  {name}{}\n", if full { "" } else { "/" })
    } else {
        format!("{:>9}  {}  {name}\n", entries::human_size(e.size), entries::human_time(e.modified))
    }
}

fn dir_size(p: &Path) -> (u64, u64) {
    let mut stack = vec![p.to_path_buf()];
    let (mut bytes, mut files) = (0, 0);
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for de in rd.flatten() {
            let Ok(ft) = de.file_type() else { continue };
            if ft.is_dir() {
                stack.push(de.path());
            } else if let Ok(m) = de.metadata() {
                bytes += m.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

fn usage_report(r: &scan::ScanResult) -> String {
    let hs = entries::human_size;
    let t = &r.tree;
    let mut out = format!("{}: {} in {} files (scanned {}).\n", r.root.display(), hs(t.size), t.files, chrono_ago(r.started));
    if let Some((cap, free)) = r.volume {
        out.push_str(&format!("Drive: {} free of {}.\n", hs(free), hs(cap)));
    }
    out.push_str("\nBiggest inside:\n");
    for c in t.children.iter().take(15) {
        let pct = c.size as f64 * 100.0 / t.size.max(1) as f64;
        out.push_str(&format!("{:>9}  {pct:>4.1}%  {}{}\n", hs(c.size), c.name, if c.is_dir { "/" } else { "" }));
    }
    let mut cats: Vec<_> = r.analysis.cats.iter().collect();
    cats.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    out.push_str("\nBy type:\n");
    for (id, (b, n)) in cats.iter().take(10) {
        out.push_str(&format!("{:>9}  {id} ({n} files)\n", hs(*b)));
    }
    out.push_str("\nLargest files:\n");
    for (b, p, _) in r.analysis.largest.iter().take(15) {
        out.push_str(&format!("{:>9}  {}\n", hs(*b), p.display()));
    }
    let plan = tips::plan(&r.analysis, None);
    if !plan.is_empty() {
        out.push_str("\nCleanup ideas:\n");
        for tip in &plan {
            out.push_str(&format!("{:>9}  {}: {}\n", hs(tip.bytes), tip.title, tip.detail));
            for (p, b, note) in tip.items.iter().take(6) {
                out.push_str(&format!("           {}  {}{}\n", hs(*b), p.display(), if note.is_empty() { String::new() } else { format!("  ({note})") }));
            }
        }
    }
    out
}

fn chrono_ago(at: i64) -> String {
    let d = crate::space::history::now() - at;
    match d {
        d if d < 120 => "just now".into(),
        d if d < 7200 => format!("{} minutes ago", d / 60),
        d if d < 172800 => format!("{} hours ago", d / 3600),
        d => format!("{} days ago", d / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_and_tool_list() {
        let r = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "trees");
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let r = handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let names: Vec<_> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert!(names.contains(&"search_files".to_string()) && names.contains(&"disk_usage".to_string()));
        let r = handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    #[test]
    fn tools_answer() {
        let d = std::env::temp_dir().join(format!("trees-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/report 2024.pdf"), vec![0u8; 2048]).unwrap();
        let call = |name: &str, args: Value| handle(&json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": name, "arguments": args}})).unwrap();
        let r = call("list_folder", json!({"path": d.join("sub")}));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("report 2024.pdf"));
        let r = call("search_files", json!({"query": "report 2024", "folder": d}));
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("1 match"), "{text}");
        let r = call("file_info", json!({"path": d.join("sub")}));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("1 files"));
        let r = call("search_files", json!({"query": "type:doc size:>1kb", "folder": d}));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().starts_with("1 match"));
        let r = call("compression_estimate", json!({"paths": [d.join("sub")]}));
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("could be saved") && text.contains("estimated_saved_bytes"), "{text}");
        let r = call("list_folder", json!({}));
        assert_eq!(r["result"]["isError"], true);
        let _ = std::fs::remove_dir_all(&d);
    }
}
