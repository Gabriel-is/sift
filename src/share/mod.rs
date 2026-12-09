//! Sharing on the home network: trees as a local Dropbox.
//!
//! While Tools → "Share on home network" is on, trees runs a small HTTP
//! server on this computer's home-network address and announces itself over
//! mDNS (`_trees._tcp`). Then:
//! - **Share links**: right-click a file → Copy share link gives an
//!   unguessable link to exactly that file (24 h by default) that anyone on
//!   the home network can open in a browser. Tools → Shared links lists them.
//! - **Send to**: other trees on the network are listed; the receiver
//!   accepts or declines, then pulls the file in ranges into its Downloads
//!   folder (resumable).
//! - **Phone**: a QR code opens a page where a phone uploads files into
//!   Downloads and downloads what's shared.
//!
//! Safety:
//! - Off until turned on; when off nothing listens and nothing is announced.
//! - Listens on the home-network address only, and answers only home-network
//!   (private, link-local) and loopback peers.
//! - Every endpoint except a valid share link needs the home key; failed
//!   attempts are slowed down and an address that keeps failing is locked out.
//! - Links are 128-bit random tokens mapped to stored absolute paths: no part
//!   of a request is ever used as a path.
//! - Received and uploaded files only ever land in Downloads under a new
//!   name; nothing is overwritten.
//! - Plain HTTP on the home network for now (encryption is a follow-up).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub mod discover;
pub mod links;
pub mod pages;
pub mod receive;
pub mod server;

pub use discover::Device;
pub use links::Link;
pub use receive::{Offer, Transfer, TState};

/// The first port tried (the next free one up to +9 if it's taken).
pub const PORT: u16 = 47640;

/// Everything the server and the app share. One per process in the app;
/// tests make their own.
pub struct Hub {
    pub name: Mutex<String>,
    pub key: Mutex<String>,
    pub links: Mutex<links::LinkStore>,
    /// Where received and uploaded files go.
    pub downloads: PathBuf,
    /// Offers from other trees waiting for Accept / Decline.
    pub offers: Mutex<Vec<Offer>>,
    pub guard: Mutex<Guard>,
    /// Short messages for the app to show (an upload arrived...).
    pub notes: Mutex<Vec<String>>,
    pub repaint: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Requests are only answered while this is on.
    pub on: AtomicBool,
}

impl Hub {
    pub fn new(links: links::LinkStore, downloads: PathBuf, key: &str, name: &str) -> Hub {
        Hub {
            name: Mutex::new(name.to_string()),
            key: Mutex::new(key.to_string()),
            links: Mutex::new(links),
            downloads,
            offers: Mutex::new(Vec::new()),
            guard: Mutex::new(Guard::default()),
            notes: Mutex::new(Vec::new()),
            repaint: Mutex::new(None),
            on: AtomicBool::new(true),
        }
    }

    pub fn key(&self) -> String {
        self.key.lock().map(|k| k.clone()).unwrap_or_default()
    }

    pub fn name(&self) -> String {
        self.name.lock().map(|k| k.clone()).unwrap_or_default()
    }

    pub fn note(&self, text: String) {
        if let Ok(mut n) = self.notes.lock() {
            n.push(text);
        }
        self.repaint();
    }

    pub fn repaint(&self) {
        if let Some(r) = self.repaint.lock().ok().and_then(|r| r.clone()) {
            r();
        }
    }
}

// ---------------------------------------------------------------- rate limit

/// Failed key or token attempts per address: after `MAX_FAILS` within
/// `WINDOW` the address is locked out for `LOCKOUT`.
#[derive(Default)]
pub struct Guard {
    seen: HashMap<IpAddr, Strikes>,
}

struct Strikes {
    fails: u32,
    first: Instant,
    locked_until: Option<Instant>,
}

pub const MAX_FAILS: u32 = 8;
pub const WINDOW: Duration = Duration::from_secs(600);
pub const LOCKOUT: Duration = Duration::from_secs(600);

impl Guard {
    pub fn blocked(&self, ip: IpAddr, now: Instant) -> bool {
        self.seen.get(&ip).and_then(|s| s.locked_until).is_some_and(|t| now < t)
    }

    pub fn fail(&mut self, ip: IpAddr, now: Instant) {
        // Keep the map small.
        if self.seen.len() > 1024 {
            self.seen.retain(|_, s| now.duration_since(s.first) < WINDOW || s.locked_until.is_some_and(|t| now < t));
        }
        let s = self.seen.entry(ip).or_insert(Strikes { fails: 0, first: now, locked_until: None });
        if now.duration_since(s.first) >= WINDOW && s.locked_until.map_or(true, |t| now >= t) {
            *s = Strikes { fails: 0, first: now, locked_until: None };
        }
        s.fails += 1;
        if s.fails >= MAX_FAILS {
            s.locked_until = Some(now + LOCKOUT);
        }
    }
}

// ---------------------------------------------------------------- network helpers

/// This computer's address on the home network (the one the router gave
/// it), found by asking the OS which way it would go out; nothing is sent.
pub fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.168.0.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified() && is_lan(ip)).then_some(ip)
}

/// A home-network address: private or link-local (IPv4), unique-local or
/// link-local (IPv6).
pub fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4.is_private() || v4.is_link_local() || v4.is_loopback();
            }
            (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Who may talk to the server at all: the home network and this computer.
pub fn peer_ok(ip: IpAddr) -> bool {
    ip.is_loopback() || is_lan(ip)
}

/// A new home key: 10 letters and digits that can't be mixed up (~50 bits).
pub fn new_key() -> String {
    const ABC: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut raw = [0u8; 10];
    getrandom::getrandom(&mut raw).expect("the OS random number generator");
    raw.iter().map(|b| ABC[*b as usize % ABC.len()] as char).collect()
}

/// Constant-time string compare (keys).
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// This computer's name ("Desk-PC"), the default device name.
pub fn computer_name() -> String {
    let env = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    if env.trim().is_empty() { "trees".into() } else { env.trim().to_string() }
}

pub fn device_name(s: &crate::settings::Settings) -> String {
    let n = s.share_name.trim();
    if n.is_empty() { computer_name() } else { n.chars().take(40).collect() }
}

/// Where received files go (TREES_DOWNLOADS_DIR overrides, for tests).
pub fn downloads_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("TREES_DOWNLOADS_DIR") {
        return PathBuf::from(d);
    }
    dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))).unwrap_or_else(std::env::temp_dir)
}

/// A file name from another device made safe to use in Downloads: no
/// folders, no `..`, no characters Windows refuses, not empty.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String = last.chars().filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')).collect();
    s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.chars().all(|c| c == '.') {
        s.clear();
    }
    // Reserved device names (CON, NUL, COM1...) can't be files on Windows.
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit()) {
        s = format!("_{s}");
    }
    let s: String = s.chars().take(180).collect();
    if s.is_empty() { "file".into() } else { s }
}

/// Claims a new name for `name` in `dir` (creating an empty file there so
/// nobody else takes it) and returns it. Never an existing file.
pub fn reserve_unique(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for _ in 0..1000 {
        let p = crate::entries::unique_name(dir, name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// Moves a finished `.part` file to a new name in `dir`, never over an
/// existing file.
pub fn finish_part(part: &Path, dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let target = reserve_unique(dir, name)?;
    // The reserved empty file is ours; the rename replaces only it.
    if let Err(e) = std::fs::rename(part, &target) {
        let _ = std::fs::remove_file(&target);
        return Err(e);
    }
    Ok(target)
}

/// Free space on the drive holding `dir`.
pub fn free_space(dir: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let dir_s = dir.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase();
    disks
        .list()
        .iter()
        .filter(|d| dir_s.starts_with(&d.mount_point().to_string_lossy().to_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// Space kept free on the Downloads drive when a phone uploads.
pub const UPLOAD_RESERVE: u64 = 512 * 1024 * 1024;

/// An upload of `len` bytes fits while leaving `UPLOAD_RESERVE` free.
pub fn upload_fits(len: u64, free: u64) -> bool {
    len.checked_add(UPLOAD_RESERVE).is_some_and(|need| need <= free)
}

// ---------------------------------------------------------------- the app's hub

struct Running {
    server: Arc<tiny_http::Server>,
    addr: SocketAddr,
    name: String,
    checked: Instant,
}

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// Why sharing couldn't start (shown in the Tools menu and windows).
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);
static TRANSFERS: Mutex<Vec<Arc<Transfer>>> = Mutex::new(Vec::new());
static TRIED_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn hub() -> Arc<Hub> {
    HUB.get_or_init(|| {
        let cfg = crate::settings::config_dir();
        let hub = Arc::new(Hub::new(links::LinkStore::load(cfg.join("share_links.json")), downloads_dir(), "", &computer_name()));
        // Downloads that were stopped (or cut off by closing trees) come back paused.
        if let Ok(mut t) = TRANSFERS.lock() {
            for o in receive::load_unfinished(&cfg) {
                t.push(Transfer::paused(o, &hub.downloads, "Paused when trees closed"));
            }
        }
        hub
    })
    .clone()
}

/// Keeps the server matching the settings: started, renamed, moved to a new
/// address, or stopped. Cheap; called every frame.
pub fn tick(s: &crate::settings::Settings, ctx: &eframe::egui::Context) {
    let hub = hub();
    if let Ok(mut r) = hub.repaint.lock() {
        if r.is_none() {
            let c = ctx.clone();
            *r = Some(Arc::new(move || c.request_repaint()));
        }
    }
    if let Ok(mut k) = hub.key.lock() {
        if *k != s.share_key {
            *k = s.share_key.clone();
        }
    }
    let name = device_name(s);
    if let Ok(mut n) = hub.name.lock() {
        if *n != name {
            *n = name.clone();
        }
    }
    let want = s.share_on && !s.share_key.is_empty();
    let Ok(mut run) = RUNNING.lock() else { return };
    match (run.is_some(), want) {
        (false, true) => {
            // Not on a network: try again every few seconds, not every frame.
            let mut tried = TRIED_AT.lock().unwrap();
            if tried.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                return;
            }
            *tried = Some(Instant::now());
            drop(tried);
            let started = lan_ip().ok_or_else(|| "this computer isn't on a home network".to_string()).and_then(|ip| start(hub.clone(), ip).map_err(|e| e.to_string()));
            match started {
                Ok((server, addr)) => {
                    hub.on.store(true, Ordering::SeqCst);
                    discover::start();
                    discover::announce(&name, addr.port());
                    *run = Some(Running { server, addr, name, checked: Instant::now() });
                    *PROBLEM.lock().unwrap() = None;
                }
                Err(e) => *PROBLEM.lock().unwrap() = Some(e),
            }
        }
        (true, true) => {
            let r = run.as_mut().unwrap();
            if r.name != name {
                discover::announce(&name, r.addr.port());
                r.name = name;
            }
            // The router may hand out a new address: follow it.
            if r.checked.elapsed() > Duration::from_secs(5) {
                r.checked = Instant::now();
                if lan_ip() != Some(r.addr.ip()) {
                    stop_running(&mut run, &hub);
                    *TRIED_AT.lock().unwrap() = None;
                }
            }
        }
        (true, false) => stop_running(&mut run, &hub),
        (false, false) => {}
    }
}

fn stop_running(run: &mut Option<Running>, hub: &Hub) {
    hub.on.store(false, Ordering::SeqCst);
    if let Some(r) = run.take() {
        r.server.unblock();
    }
    discover::stop();
    if let Ok(mut o) = hub.offers.lock() {
        o.clear();
    }
}

/// On exit: stop announcing, and remember unfinished downloads.
pub fn shutdown() {
    if let Ok(mut run) = RUNNING.lock() {
        if let Some(h) = HUB.get() {
            stop_running(&mut run, h);
        }
    }
    save_unfinished();
}

/// Starts the server on `ip` (the first free port from `PORT`).
pub fn start(hub: Arc<Hub>, ip: IpAddr) -> anyhow::Result<(Arc<tiny_http::Server>, SocketAddr)> {
    let mut last = None;
    for port in PORT..PORT + 10 {
        match server::serve(hub.clone(), SocketAddr::new(ip, port)) {
            Ok(x) => return Ok(x),
            Err(e) => last = Some(e),
        }
    }
    Err(anyhow::anyhow!("no free port: {}", last.map(|e| e.to_string()).unwrap_or_default()))
}

/// `http://ip:port` while sharing is on.
pub fn base_url() -> Option<String> {
    let run = RUNNING.lock().ok()?;
    let r = run.as_ref()?;
    Some(format!("http://{}", r.addr))
}

pub fn is_running() -> bool {
    RUNNING.lock().is_ok_and(|r| r.is_some())
}

pub fn problem() -> Option<String> {
    PROBLEM.lock().ok()?.clone()
}

pub fn link_url(base: &str, token: &str) -> String {
    format!("{base}/s/{token}")
}

pub fn phone_url(key: &str) -> Option<String> {
    Some(format!("{}/phone?k={key}", base_url()?))
}

/// A share link for one file (sharing must be on for it to open).
pub fn create_link(path: &Path, sent_to: Option<String>) -> Result<Link, String> {
    let hub = hub();
    let mut l = hub.links.lock().map_err(|_| "busy".to_string())?;
    l.create(path, links::DEFAULT_TTL_SECS, links::now_secs(), sent_to)
}

pub fn live_links() -> Vec<Link> {
    hub().links.lock().map(|l| l.live(links::now_secs())).unwrap_or_default()
}

pub fn revoke(token: &str) {
    if let Ok(mut l) = hub().links.lock() {
        l.revoke(token);
    }
}

pub fn devices() -> Vec<Device> {
    if is_running() { discover::list() } else { Vec::new() }
}

pub fn take_notes() -> Vec<String> {
    hub().notes.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default()
}

/// The oldest offer waiting for an answer.
pub fn first_offer() -> Option<Offer> {
    hub().offers.lock().ok()?.first().cloned()
}

/// Accept (download it) or decline an offer.
pub fn answer_offer(id: &str, accept: bool) {
    let hub = hub();
    let offer = {
        let Ok(mut o) = hub.offers.lock() else { return };
        let Some(i) = o.iter().position(|x| x.id == id) else { return };
        o.remove(i)
    };
    if accept {
        let t = Transfer::new(offer, &hub.downloads);
        receive::start(t.clone(), hub.clone(), save_unfinished);
        TRANSFERS.lock().unwrap().push(t);
        save_unfinished();
    }
}

pub fn transfers() -> Vec<Arc<Transfer>> {
    TRANSFERS.lock().map(|t| t.clone()).unwrap_or_default()
}

pub fn resume(t: &Arc<Transfer>) {
    receive::start(t.clone(), hub(), save_unfinished);
}

/// Drops a transfer from the list; an unfinished one's partial file (ours)
/// is removed too.
pub fn forget(t: &Arc<Transfer>) {
    t.cancel.store(true, Ordering::SeqCst);
    if !matches!(t.state(), TState::Done(_)) {
        let _ = std::fs::remove_file(&t.part);
    }
    if let Ok(mut v) = TRANSFERS.lock() {
        v.retain(|x| !Arc::ptr_eq(x, t));
    }
    save_unfinished();
}

pub fn save_unfinished() {
    let list: Vec<Offer> = transfers().iter().filter(|t| !matches!(t.state(), TState::Done(_))).map(|t| t.offer.clone()).collect();
    receive::save_unfinished(&crate::settings::config_dir(), &list);
}

/// Sends `path` to another trees: makes a link for it and offers it there.
/// Runs in the background; the outcome comes back as a note.
pub fn send_to(path: &Path, device_id: &str) {
    let hub = hub();
    let Some(dev) = discover::find(device_id) else {
        hub.note("That device isn't on the network now".into());
        return;
    };
    let Some(base) = base_url() else {
        hub.note("Turn on Tools → Share on home network first".into());
        return;
    };
    let link = match create_link(path, Some(dev.name.clone())) {
        Ok(l) => l,
        Err(e) => {
            hub.note(e);
            return;
        }
    };
    let body = serde_json::json!({
        "from": hub.name(),
        "name": link.name,
        "size": link.size,
        "url": format!("{}/file", link_url(&base, &link.token)),
    });
    let key = hub.key();
    std::thread::spawn(move || {
        let r = ureq::post(&format!("http://{}/api/offer", dev.addr))
            .set(server::KEY_HEADER, &key)
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(8))
            .send_string(&body.to_string());
        let msg = match r {
            Ok(_) => format!("Sent to {}: waiting for them to accept", dev.name),
            Err(ureq::Error::Status(401, _)) => format!("{} uses a different home key. Put the same key on both (Tools → Shared links → Home key)", dev.name),
            Err(ureq::Error::Status(429, _)) => format!("{} is refusing for a while after wrong keys", dev.name),
            Err(e) => format!("{} didn't answer: {e}", dev.name),
        };
        hub.note(msg);
    });
}

#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    // Under the build folder (not the system temp folder on C:).
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("share-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_other_devices_cant_escape_downloads() {
        assert_eq!(safe_name("../../Windows/system32/evil.dll"), "evil.dll");
        assert_eq!(safe_name(r"..\..\boot.ini"), "boot.ini");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("C:\\x\\a?b*.txt"), "ab.txt");
        assert_eq!(safe_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_name("com1"), "_com1");
        assert_eq!(safe_name("holiday video.mp4"), "holiday video.mp4");
        assert_eq!(safe_name("trailing. . "), "trailing");
        assert!(!safe_name("a\u{0}b\nc").contains(['\0', '\n']));
    }

    #[test]
    fn only_home_network_peers() {
        assert!(peer_ok("127.0.0.1".parse().unwrap()));
        assert!(peer_ok("192.168.1.20".parse().unwrap()));
        assert!(peer_ok("10.0.0.5".parse().unwrap()));
        assert!(peer_ok("fe80::1".parse().unwrap()));
        assert!(!peer_ok("8.8.8.8".parse().unwrap()));
        assert!(!peer_ok("2001:4860::8888".parse().unwrap()));
        assert!(!is_lan("127.0.0.1".parse().unwrap()));
    }

    #[test]
    fn keys_are_easy_to_type_and_compare_safely() {
        let k = new_key();
        assert_eq!(k.len(), 10);
        assert!(!k.contains(['0', 'O', '1', 'I']));
        assert!(same(&k, &k.clone()));
        assert!(!same(&k, &new_key()));
        assert!(!same("ABC", "ABCD"));
    }

    #[test]
    fn failed_attempts_lock_an_address_out() {
        let mut g = Guard::default();
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        let other: IpAddr = "192.168.1.10".parse().unwrap();
        let t0 = Instant::now();
        for i in 0..MAX_FAILS - 1 {
            g.fail(ip, t0 + Duration::from_secs(i as u64));
        }
        assert!(!g.blocked(ip, t0 + Duration::from_secs(10)));
        g.fail(ip, t0 + Duration::from_secs(11));
        assert!(g.blocked(ip, t0 + Duration::from_secs(12)));
        assert!(!g.blocked(other, t0 + Duration::from_secs(12)), "only the guessing address");
        assert!(!g.blocked(ip, t0 + Duration::from_secs(12) + LOCKOUT), "the lockout ends");
        // Slow failures spread over windows never lock.
        let mut g = Guard::default();
        for i in 0..MAX_FAILS * 3 {
            g.fail(ip, t0 + WINDOW * i / 2);
        }
        assert!(!g.blocked(ip, t0 + WINDOW * MAX_FAILS * 2));
    }

    #[test]
    fn uploads_leave_room_on_the_drive() {
        assert!(upload_fits(1024, UPLOAD_RESERVE + 1024));
        assert!(!upload_fits(1025, UPLOAD_RESERVE + 1024));
        assert!(!upload_fits(u64::MAX, u64::MAX));
        assert!(!upload_fits(0, 0));
    }

    #[test]
    fn finished_files_never_overwrite() {
        let d = test_dir("finish");
        std::fs::write(d.join("a.txt"), b"theirs").unwrap();
        let part = d.join("a.txt.x.trees-part");
        std::fs::write(&part, b"mine").unwrap();
        let out = finish_part(&part, &d, "a.txt").unwrap();
        assert_eq!(out, d.join("a (2).txt"));
        assert_eq!(std::fs::read(d.join("a.txt")).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&out).unwrap(), b"mine");
        assert!(!part.exists());
        std::fs::remove_dir_all(&d).ok();
    }
}
