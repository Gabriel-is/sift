//! The sharing server: share-link pages and downloads (with HTTP Range),
//! offers from other trees, the phone page and its uploads.
//!
//! Routes:
//! - `GET /s/<token>`        the download page (no key: the token is the key)
//! - `GET /s/<token>/file`   the file itself, streamed, Range supported
//! - `GET /phone?k=<key>`    the phone page (sets a cookie so it stays signed in)
//! - `GET /api/info`, `GET /api/links`, `POST /api/offer`, `PUT /api/upload?name=`
//!   need the home key (`X-Trees-Key` header; GETs may use the phone's cookie)

use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use super::{links, pages, Hub};

pub const KEY_HEADER: &str = "X-Trees-Key";
const COOKIE: &str = "trees_key";

/// Starts serving on `addr`; one thread accepts, one per request (downloads
/// run for a long time).
pub fn serve(hub: Arc<Hub>, addr: SocketAddr) -> anyhow::Result<(Arc<Server>, SocketAddr)> {
    let server = Arc::new(Server::http(addr).map_err(|e| anyhow::anyhow!("{e}"))?);
    let bound = server.server_addr().to_ip().unwrap_or(addr);
    let s = server.clone();
    std::thread::Builder::new().name("share-server".into()).spawn(move || {
        for req in s.incoming_requests() {
            let hub = hub.clone();
            let _ = std::thread::Builder::new().name("share-req".into()).spawn(move || handle(&hub, req));
        }
    })?;
    Ok((server, bound))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap_or_else(|_| Header::from_bytes(&b"X-Bad"[..], &b"1"[..]).unwrap())
}

fn json_reply(status: u16, v: Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_data(v.to_string().into_bytes())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("Cache-Control", "no-store"))
}

fn html_reply(status: u16, body: String) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_data(body.into_bytes())
        .with_status_code(status)
        .with_header(header("Content-Type", "text/html; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("Referrer-Policy", "no-referrer"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("X-Frame-Options", "DENY"))
}

pub fn query(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == key).then(|| percent_decode(v))
    })
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// RFC 5987 encoding for a download's file name.
fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn get_header(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn cookie(req: &Request, name: &str) -> Option<String> {
    get_header(req, "Cookie")?.split(';').find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// `bytes=a-b` → (start, end inclusive) within `len`. One range only.
pub fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    let last = len.checked_sub(1)?;
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        if n == 0 {
            return None;
        }
        (len.saturating_sub(n), last)
    } else {
        let s: u64 = a.parse().ok()?;
        let e = if b.is_empty() { last } else { b.parse::<u64>().ok()?.min(last) };
        (s, e)
    };
    (start <= end && end < len).then_some((start, end))
}

fn handle(hub: &Hub, mut req: Request) {
    let Some(ip) = req.remote_addr().map(|a| a.ip()) else { return };
    // Only the home network and this computer, and only while sharing is on.
    if !super::peer_ok(ip) {
        let _ = req.respond(json_reply(403, json!({"error": "home network only"})));
        return;
    }
    if !hub.on.load(Ordering::SeqCst) {
        let _ = req.respond(json_reply(503, json!({"error": "sharing is off"})));
        return;
    }
    if hub.guard.lock().is_ok_and(|g| g.blocked(ip, Instant::now())) {
        let _ = req.respond(json_reply(429, json!({"error": "too many wrong tries; wait a while"})));
        return;
    }
    let url = req.url().to_string();
    let route = url.split('?').next().unwrap_or("").to_string();
    if route == "/favicon.ico" {
        let _ = req.respond(Response::from_data(Vec::new()).with_status_code(404));
        return;
    }
    // Share links carry their own token.
    if let Some(rest) = route.strip_prefix("/s/") {
        let (token, file) = match rest.split_once('/') {
            Some((t, "file")) => (t, true),
            Some(_) => ("", false),
            None => (rest, false),
        };
        let link = hub.links.lock().ok().and_then(|l| l.get(token, links::now_secs()).cloned());
        let Some(link) = link.filter(|l| l.path.is_file()) else {
            fail(hub, ip);
            let _ = req.respond(html_reply(404, pages::gone_page()));
            return;
        };
        if file {
            serve_file(hub, req, &link);
        } else {
            let size = std::fs::metadata(&link.path).map(|m| m.len()).unwrap_or(link.size);
            let _ = req.respond(html_reply(200, pages::download_page(&link.name, size, &format!("/s/{}/file", link.token), &hub.name(), link.expires)));
        }
        return;
    }
    let key = hub.key();
    if route == "/phone" {
        let from_query = query(&url, "k").filter(|k| !key.is_empty() && super::same(k.trim(), &key));
        let from_cookie = cookie(&req, COOKIE).filter(|k| !key.is_empty() && super::same(k, &key));
        if from_query.is_none() && from_cookie.is_none() {
            fail(hub, ip);
            let _ = req.respond(html_reply(401, pages::pair_page()));
            return;
        }
        let mut resp = html_reply(200, pages::phone_page(&hub.name(), &key));
        if from_query.is_some() {
            resp = resp.with_header(header("Set-Cookie", &format!("{COOKIE}={key}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000")));
        }
        let _ = req.respond(resp);
        return;
    }
    // Everything else needs the key: the header, or (for reading) the phone's cookie.
    let by_header = get_header(&req, KEY_HEADER).is_some_and(|k| !key.is_empty() && super::same(k.trim(), &key));
    let by_cookie = *req.method() == Method::Get && cookie(&req, COOKIE).is_some_and(|k| !key.is_empty() && super::same(&k, &key));
    if !by_header && !by_cookie {
        fail(hub, ip);
        // Slow down guessing.
        std::thread::sleep(Duration::from_millis(300));
        let _ = req.respond(json_reply(401, json!({"error": "home key needed"})));
        return;
    }
    let method = req.method().clone();
    match (method, route.as_str()) {
        (Method::Get, "/api/info") => {
            let _ = req.respond(json_reply(200, json!({"name": hub.name(), "app": "trees", "version": env!("CARGO_PKG_VERSION")})));
        }
        (Method::Get, "/api/links") => {
            let now = links::now_secs();
            let items: Vec<Value> = hub
                .links
                .lock()
                .map(|l| l.live(now))
                .unwrap_or_default()
                .into_iter()
                .filter(|l| l.sent_to.is_none() && l.path.is_file())
                .map(|l| json!({"name": l.name, "size": l.size, "url": format!("/s/{}", l.token), "expires": l.expires}))
                .collect();
            let _ = req.respond(json_reply(200, json!({"links": items})));
        }
        (Method::Post, "/api/offer") => {
            let mut body = String::new();
            let _ = req.as_reader().take(1 << 16).read_to_string(&mut body);
            let args: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
            let resp = match super::receive::offer_from(&args, ip) {
                Ok(offer) => {
                    if let Ok(mut o) = hub.offers.lock() {
                        o.retain(|x| x.url != offer.url);
                        if o.len() < 20 {
                            o.push(offer);
                        }
                    }
                    hub.repaint();
                    json_reply(200, json!({"ok": true}))
                }
                Err(e) => json_reply(400, json!({"error": e})),
            };
            let _ = req.respond(resp);
        }
        (Method::Put, "/api/upload") => {
            let name = super::safe_name(&query(&url, "name").unwrap_or_default());
            let resp = match upload(hub, &mut req, &name) {
                Ok(saved) => {
                    let shown = saved.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
                    hub.note(format!("Received {shown} from a phone (in Downloads)"));
                    json_reply(200, json!({"ok": true, "name": shown}))
                }
                Err((code, e)) => json_reply(code, json!({"error": e})),
            };
            let _ = req.respond(resp);
        }
        _ => {
            let _ = req.respond(json_reply(404, json!({"error": "no such thing here"})));
        }
    }
}

fn fail(hub: &Hub, ip: IpAddr) {
    if let Ok(mut g) = hub.guard.lock() {
        g.fail(ip, Instant::now());
    }
}

fn serve_file(hub: &Hub, req: Request, link: &links::Link) {
    let Ok(mut f) = std::fs::File::open(&link.path) else {
        let _ = req.respond(html_reply(404, pages::gone_page()));
        return;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let range = get_header(&req, "Range").map(|h| parse_range(&h, len));
    let (status, start, end) = match range {
        Some(Some((s, e))) => (206, s, e),
        // A range that can't be met.
        Some(None) if len > 0 => {
            let resp = Response::from_data(Vec::new()).with_status_code(416).with_header(header("Content-Range", &format!("bytes */{len}")));
            let _ = req.respond(resp);
            return;
        }
        _ => (200, 0, len.saturating_sub(1)),
    };
    if f.seek(SeekFrom::Start(start)).is_err() {
        let _ = req.respond(json_reply(500, json!({"error": "can't read"})));
        return;
    }
    // A download counts when it starts from the beginning (resumes don't).
    if start == 0 && *req.method() == Method::Get {
        if let Ok(mut l) = hub.links.lock() {
            l.count_download(&link.token);
        }
        hub.repaint();
    }
    let n = if len == 0 { 0 } else { end - start + 1 };
    let mut headers = vec![
        header("Content-Type", "application/octet-stream"),
        header("Accept-Ranges", "bytes"),
        header("Content-Disposition", &format!("attachment; filename*=UTF-8''{}", percent_encode(&link.name))),
        header("X-Content-Type-Options", "nosniff"),
        header("Cache-Control", "no-store"),
    ];
    if status == 206 {
        headers.push(header("Content-Range", &format!("bytes {start}-{end}/{len}")));
    }
    let body = std::io::BufReader::with_capacity(256 * 1024, f.take(n));
    let resp = Response::new(StatusCode(status), headers, body, Some(n as usize), None);
    let _ = req.respond(resp);
}

/// A phone's upload: the raw body, streamed into Downloads under a new name.
fn upload(hub: &Hub, req: &mut Request, name: &str) -> Result<std::path::PathBuf, (u16, String)> {
    let Some(len) = req.body_length().map(|l| l as u64) else {
        return Err((411, "the upload needs a length".into()));
    };
    let dir = &hub.downloads;
    std::fs::create_dir_all(dir).map_err(|e| (500, format!("can't open Downloads: {e}")))?;
    let free = super::free_space(dir).unwrap_or(0);
    if !super::upload_fits(len, free) {
        return Err((507, format!("not enough free space for {}", crate::entries::human_size(len))));
    }
    let part = dir.join(format!(".{}.trees-upload", &links::new_token()[..12]));
    let written = (|| -> std::io::Result<u64> {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::OpenOptions::new().write(true).create_new(true).open(&part)?);
        let n = std::io::copy(&mut req.as_reader().take(len), &mut out)?;
        out.flush()?;
        Ok(n)
    })();
    match written {
        Ok(n) if n == len => super::finish_part(&part, dir, name).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            (500, format!("couldn't save: {e}"))
        }),
        Ok(_) | Err(_) => {
            // Our own half-written file.
            let _ = std::fs::remove_file(&part);
            Err((400, "the upload was cut off".into()))
        }
    }
}

/// The address part of `http://host:port/...`.
pub fn url_ip(url: &str) -> Option<IpAddr> {
    let rest = url.strip_prefix("http://")?;
    let host = rest.split(['/', '?']).next()?;
    let ip = host.rsplit_once(':').map_or(host, |(h, _)| h).trim_matches(['[', ']']);
    ip.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::{test_dir, Hub};

    #[test]
    fn ranges_are_read_like_browsers_send_them() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-500", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=20-10", 100), None);
        assert_eq!(parse_range("bytes=-0", 100), None);
        assert_eq!(parse_range("bytes=0-", 0), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        assert_eq!(parse_range("bytes=abc-", 100), None);
    }

    #[test]
    fn queries_decode() {
        assert_eq!(query("/api/upload?name=My%20Clip.mp4&x=1", "name").as_deref(), Some("My Clip.mp4"));
        assert_eq!(query("/phone?k=ABC", "k").as_deref(), Some("ABC"));
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%e2%9c%93"), "\u{2713}");
        assert_eq!(url_ip("http://192.168.1.5:47640/s/abc/file"), Some("192.168.1.5".parse().unwrap()));
        assert_eq!(url_ip("https://192.168.1.5/"), None);
    }

    fn start_test_hub(name: &str) -> (Arc<Hub>, Arc<Server>, SocketAddr, std::path::PathBuf) {
        let dir = test_dir(name);
        let store = links::LinkStore::load(dir.join("share_links.json"));
        let hub = Arc::new(Hub::new(store, dir.join("Downloads"), "TESTKEY234", "Test PC"));
        let (server, addr) = serve(hub.clone(), "127.0.0.1:0".parse().unwrap()).unwrap();
        (hub, server, addr, dir)
    }

    #[test]
    fn a_share_link_serves_exactly_its_file_with_ranges() {
        let (hub, server, addr, dir) = start_test_hub("serve");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let f = dir.join("big.bin");
        std::fs::write(&f, &data).unwrap();
        let link = hub.links.lock().unwrap().create(&f, 3600, links::now_secs(), None).unwrap();
        let base = format!("http://{addr}");

        // The page names the file and never the folder.
        let page = ureq::get(&format!("{base}/s/{}", link.token)).call().unwrap().into_string().unwrap();
        assert!(page.contains("big.bin"));
        assert!(!page.contains(&dir.display().to_string()));

        // A range.
        let r = ureq::get(&format!("{base}/s/{}/file", link.token)).set("Range", "bytes=1000-1999").call().unwrap();
        assert_eq!(r.status(), 206);
        assert_eq!(r.header("Content-Range"), Some("bytes 1000-1999/200000"));
        let mut got = Vec::new();
        r.into_reader().read_to_end(&mut got).unwrap();
        assert_eq!(got, &data[1000..2000]);

        // The whole file, counted once (the range above didn't count).
        let mut all = Vec::new();
        ureq::get(&format!("{base}/s/{}/file", link.token)).call().unwrap().into_reader().read_to_end(&mut all).unwrap();
        assert_eq!(all, data);
        assert_eq!(hub.links.lock().unwrap().get(&link.token, links::now_secs()).unwrap().downloads, 1);

        // Unknown tokens, paths in place of tokens, and revoked links get nothing.
        for bad in ["/s/0123456789abcdef0123456789abcdef/file", "/s/..%2F..%2Fbig.bin/file", "/s/../big.bin", "/big.bin"] {
            match ureq::get(&format!("{base}{bad}")).call() {
                Err(ureq::Error::Status(code, _)) => assert!(code == 404 || code == 401, "{bad}: {code}"),
                other => panic!("{bad} answered {:?}", other.map(|r| r.status())),
            }
        }
        hub.links.lock().unwrap().revoke(&link.token);
        assert!(matches!(ureq::get(&format!("{base}/s/{}/file", link.token)).call(), Err(ureq::Error::Status(404, _))));

        server.unblock();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn everything_else_needs_the_key_and_off_means_off() {
        let (hub, server, addr, dir) = start_test_hub("key");
        let base = format!("http://{addr}");
        assert!(matches!(ureq::get(&format!("{base}/api/info")).call(), Err(ureq::Error::Status(401, _))));
        assert!(matches!(ureq::get(&format!("{base}/api/info")).set(KEY_HEADER, "WRONGKEY99").call(), Err(ureq::Error::Status(401, _))));
        assert!(matches!(ureq::get(&format!("{base}/phone?k=nope")).call(), Err(ureq::Error::Status(401, _))));
        let ok = ureq::get(&format!("{base}/api/info")).set(KEY_HEADER, "TESTKEY234").call().unwrap();
        assert_eq!(ok.status(), 200);
        // The phone page signs in with ?k= and sets the cookie.
        let phone = ureq::get(&format!("{base}/phone?k=TESTKEY234")).call().unwrap();
        assert!(phone.header("Set-Cookie").unwrap().contains("HttpOnly"));
        // Sharing turned off: nothing answers.
        hub.on.store(false, Ordering::SeqCst);
        assert!(matches!(ureq::get(&format!("{base}/api/info")).set(KEY_HEADER, "TESTKEY234").call(), Err(ureq::Error::Status(503, _))));
        server.unblock();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn wrong_keys_get_an_address_locked_out() {
        let (hub, server, addr, dir) = start_test_hub("lockout");
        let base = format!("http://{addr}");
        // Wrong tokens count as tries too (they're cheap to send, no delay).
        for _ in 0..crate::share::MAX_FAILS {
            let _ = ureq::get(&format!("{base}/s/0123456789abcdef0123456789abcdef")).call();
        }
        // Even the right key is refused for a while now.
        assert!(matches!(ureq::get(&format!("{base}/api/info")).set(KEY_HEADER, "TESTKEY234").call(), Err(ureq::Error::Status(429, _))));
        let _ = hub;
        server.unblock();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn phone_uploads_land_in_downloads_under_a_new_name() {
        let (hub, server, addr, dir) = start_test_hub("upload");
        let base = format!("http://{addr}");
        std::fs::create_dir_all(&hub.downloads).unwrap();
        std::fs::write(hub.downloads.join("photo.jpg"), b"already here").unwrap();
        let body = vec![42u8; 70_000];
        let r = ureq::put(&format!("{base}/api/upload?name=..%2F..%2Fphoto.jpg")).set(KEY_HEADER, "TESTKEY234").send_bytes(&body).unwrap();
        let v: Value = serde_json::from_str(&r.into_string().unwrap()).unwrap();
        assert_eq!(v["name"], "photo (2).jpg");
        assert_eq!(std::fs::read(hub.downloads.join("photo (2).jpg")).unwrap(), body);
        assert_eq!(std::fs::read(hub.downloads.join("photo.jpg")).unwrap(), b"already here", "never overwritten");
        // Nothing outside Downloads, and no leftovers.
        assert!(!dir.join("photo.jpg").exists());
        let names: Vec<String> = std::fs::read_dir(&hub.downloads).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        // Uploading needs the header key (a cookie alone can't write).
        assert!(matches!(ureq::put(&format!("{base}/api/upload?name=x.txt")).set("Cookie", "trees_key=TESTKEY234").send_bytes(b"x"), Err(ureq::Error::Status(401, _))));
        server.unblock();
        std::fs::remove_dir_all(&dir).ok();
    }
}
