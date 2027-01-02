//! Torrents on the phone. librqbit does the work; the player gets an ordinary address on the phone itself, and what it
//! asks for is fetched first. Subtitles and what surrounds a title are asked for here too. Only the phone can reach the server, and only with the word in its address.
// Shared with Rustemio for Windows, which uses more of them than the phone does.
#[path = "../../../src/ar.rs"] #[allow(dead_code)] mod ar;
#[path = "../../../src/beat.rs"] mod beat;
#[path = "../../../src/cue.rs"] #[allow(dead_code)] mod cue;
#[path = "../../../src/extra.rs"] #[allow(dead_code)] mod extra;
#[path = "../../../src/index.rs"] #[allow(dead_code)] mod index;
#[path = "../../../src/inside.rs"] mod inside;
#[path = "../../../src/logos.rs"] #[allow(dead_code)] mod logos;
#[path = "../../../src/said.rs"] mod said;
mod env;
mod more;
mod words;
/// The language that the phone asks in.
mod lang {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static EN: AtomicBool = AtomicBool::new(false);
    pub fn set(en: bool) { EN.store(en, Relaxed) }
    pub fn en() -> bool { EN.load(Relaxed) }
}
use anyhow::{Context, Result, bail};
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions, ManagedTorrent, PeerConnectionOptions, Session, SessionOptions, api::TorrentIdOrHash, limits::LimitsConfig};
use std::{collections::HashMap, io::SeekFrom, num::NonZeroU32, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock, atomic::{AtomicU64, Ordering::Relaxed}}, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt}, net::{TcpListener, TcpStream}, runtime::Runtime, sync::{Mutex as Turn, Notify, OnceCell}, time::timeout};

const TRACKERS: &[&str] = &["udp://tracker.opentrackr.org:1337/announce", "udp://open.demonii.com:1337/announce", "udp://open.stealth.si:80/announce", "udp://tracker.torrent.eu.org:451/announce", "udp://exodus.desync.com:6969/announce", "udp://tracker.openbittorrent.com:6969/announce"];
const VIDEO: &[&str] = &["mkv", "mp4", "avi", "m4v", "mov", "ts", "m2ts", "webm", "wmv", "mpg", "mpeg", "flv"];

type Torrent = Arc<ManagedTorrent>;
/// Torrents are only joined once one is opened: subtitles need the server alone.
struct Engine { session: OnceCell<Arc<Session>>, jobs: AtomicU64, dir: PathBuf, word: String, wake: Notify, open: Mutex<HashMap<String, Arc<Turn<()>>>>, /* the newest wish, and its number */ want: Mutex<(u64, String)> }
struct Running { _rt: Runtime, base: std::ffi::CString, engine: Arc<Engine> }
static RUNNING: OnceLock<Option<Running>> = OnceLock::new();

/// Starts the engine, once, with a folder that it may empty. Returns "http://127.0.0.1:port/word", or null.
/// # Safety
/// `dir` is a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rustemio_engine_start(dir: *const std::ffi::c_char) -> *const std::ffi::c_char {
    if dir.is_null() { return std::ptr::null() }
    let dir = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(dir) }.to_string_lossy().into_owned());
    RUNNING.get_or_init(|| start(&dir).inspect_err(|e| eprintln!("engine: {e:#}")).ok()).as_ref().map_or(std::ptr::null(), |r| r.base.as_ptr())
}
/// The system takes the sockets of an app that was asleep: the server takes its place again.
#[unsafe(no_mangle)]
pub extern "C" fn rustemio_engine_wake() { if let Some(Some(r)) = RUNNING.get() { r.engine.wake.notify_one(); } }

fn start(dir: &Path) -> Result<Running> {
    #[cfg(unix)]
    unsafe {
        // Every peer is an open file, and an app may have 256 of them at first.
        let mut l: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut l) == 0 { l.rlim_cur = l.rlim_max.min(2048); libc::setrlimit(libc::RLIMIT_NOFILE, &l); }
    }
    env::keep_in(dir);
    // What the last time left behind. Only a folder of our own is ever emptied.
    let dir = dir.join("rustemio-torrents");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build()?;
    let listener = rt.block_on(TcpListener::bind(("127.0.0.1", 0)))?;
    let port = listener.local_addr()?.port();
    use std::hash::{BuildHasher, RandomState};
    let word = format!("{:016x}{:016x}", RandomState::new().hash_one(port), RandomState::new().hash_one(std::time::SystemTime::now()));
    let base = std::ffi::CString::new(format!("http://127.0.0.1:{port}/{word}"))?;
    let engine = Arc::new(Engine { session: OnceCell::new(), jobs: AtomicU64::new(1), dir, word, wake: Notify::new(), open: Mutex::default(), want: Mutex::default() });
    rt.spawn(serve(engine.clone(), listener, port));
    Ok(Running { _rt: rt, base, engine })
}

async fn serve(e: Arc<Engine>, mut l: TcpListener, port: u16) {
    loop {
        let lost = tokio::select! {
            c = l.accept() => match c {
                Ok((c, _)) => { let e = e.clone(); tokio::spawn(async move { if let Err(x) = answer(&e, c).await { eprintln!("engine: {x:#}"); } }); false }
                Err(_) => true,
            },
            _ = e.wake.notified() => true,
        };
        if lost {
            drop(l);
            l = loop { match TcpListener::bind(("127.0.0.1", port)).await { Ok(l) => break l, Err(_) => tokio::time::sleep(Duration::from_millis(200)).await } };
        }
    }
}

fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        if b[i] == b'%' && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// "bytes=5-" or "bytes=5-9" or "bytes=-5" of a file of `len`: from and up to, without the last.
fn range(v: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = v.trim().strip_prefix("bytes=")?.split(',').next()?.split_once('-')?;
    let (from, to) = if a.is_empty() { (len.saturating_sub(b.parse().ok()?), len) } else { (a.parse().ok()?, if b.is_empty() { len } else { b.parse::<u64>().ok()?.saturating_add(1).min(len) }) };
    (from < to).then_some((from, to))
}
fn video(name: &str) -> bool { name.rsplit_once('.').is_some_and(|(_, e)| VIDEO.contains(&e.to_lowercase().as_str())) }
fn kind(name: &str) -> &'static str { match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() { "mp4" | "m4v" | "mov" => "video/mp4", "webm" => "video/webm", "avi" => "video/x-msvideo", _ => "video/x-matroska" } }

async fn answer(e: &Arc<Engine>, mut c: TcpStream) -> Result<()> {
    let _ = c.set_nodelay(true);
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16384 { bail!("the request is too long") }
        let Ok(b) = timeout(Duration::from_secs(10), c.read_u8()).await? else { return Ok(()) };
        head.push(b);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    // Questions about subtitles come with a body.
    if method == "POST" && parts.len() == 2 && parts[0] == e.word {
        let n: usize = head.lines().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("content-length"))).and_then(|h| h.1.trim().parse().ok()).unwrap_or(0);
        if n > 1 << 16 { return say(&mut c, "413 Content Too Large", "{}").await }
        let mut b = vec![0; n];
        timeout(Duration::from_secs(10), c.read_exact(&mut b)).await??;
        let j: serde_json::Value = serde_json::from_slice(&b).unwrap_or_default();
        let r = match parts[1] {
            "cues" => words::cues(&j).await,
            "sync" => words::sync(&j).await,
            "ai" => words::start(&j, e.jobs.fetch_add(1, Relaxed)),
            "ai-at" => words::at(&j),
            "ai-stop" => { words::stop(&j); serde_json::json!({}) }
            "ai-key" => words::key(&j).await,
            x => match more::ask(x, &j).await { Some(v) => v, None => return say(&mut c, "404 Not Found", "{}").await },
        };
        return say(&mut c, "200 OK", &r.to_string()).await;
    }
    if parts.first() != Some(&e.word.as_str()) || parts.len() < 3 { return say(&mut c, "404 Not Found", "{}").await }
    let hash = parts[2].to_lowercase();
    if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) { return say(&mut c, "400 Bad Request", "{}").await }
    let asked = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).filter(|p| p.0 == k).map(|p| unescape(p.1)).collect::<Vec<_>>();
    let turn = asked("turn").first().and_then(|n| n.parse().ok()).unwrap_or(0);
    match parts[1] {
        // Finds the torrent and the file; the answer comes once it is known what is in it.
        "open" => {
            if !e.wish(turn, &hash).await { return say(&mut c, "409 Conflict", "{}").await }
            let r = open(e, &hash, asked("file").first().and_then(|f| f.parse().ok()), asked("tr")).await;
            match r {
                Ok((t, n)) => { let (name, len) = file(&t, n)?; say(&mut c, "200 OK", &serde_json::json!({ "file": n, "name": name, "size": len }).to_string()).await }
                Err(x) => { eprintln!("engine: {hash}: {x:#}"); say(&mut c, "504 Gateway Timeout", &serde_json::json!({ "error": format!("{x:#}") }).to_string()).await }
            }
        }
        "stats" => {
            let j = match e.get(&hash) {
                Some(t) => { let s = t.stats(); serde_json::json!({ "state": s.state, "done": s.progress_bytes, "all": s.total_bytes, "error": s.error, "peers": s.live.as_ref().map_or(0, |l| l.snapshot.peer_stats.live), "speed": s.live.as_ref().map_or(0., |l| l.download_speed.mbps) }) }
                None => serde_json::json!({ "state": "looking" }),
            };
            say(&mut c, "200 OK", &j.to_string()).await
        }
        // Lets go of every other torrent, files and all; "0000…" keeps none.
        "only" => {
            e.wish(turn, &hash).await;
            say(&mut c, "200 OK", "{}").await
        }
        "play" => {
            let n: usize = parts.get(3).and_then(|n| n.parse().ok()).context("no file")?;
            let Some(t) = e.get(&hash) else { return say(&mut c, "404 Not Found", "{}").await };
            let (name, len) = file(&t, n)?;
            let wanted = head.lines().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("range")).map(|h| h.1));
            let Some((from, to)) = wanted.map_or(Some((0, len)), |v| range(v, len)) else {
                c.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await?;
                return Ok(());
            };
            let mut h = format!("HTTP/1.1 {}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n", if wanted.is_some() { "206 Partial Content" } else { "200 OK" }, kind(&name), to - from);
            if wanted.is_some() { h += &format!("Content-Range: bytes {from}-{}/{len}\r\n", to - 1); }
            c.write_all(format!("{h}\r\n").as_bytes()).await?;
            if method == "HEAD" { return Ok(()) }
            let mut s = t.stream(n).await?;
            s.seek(SeekFrom::Start(from)).await?;
            let (mut r, mut w) = c.into_split();
            let give = async {
                let (mut left, mut b) = (to - from, vec![0u8; 128 * 1024]);
                while left > 0 {
                    let k = s.read(&mut b[..(left as usize).min(128 * 1024)]).await?;
                    if k == 0 { break }
                    if w.write_all(&b[..k]).await.is_err() { break }
                    left -= k as u64;
                }
                anyhow::Ok(())
            };
            // A player that has gone elsewhere must not keep its place in the queue while nothing comes.
            let gone = async { let mut b = [0; 64]; while matches!(r.read(&mut b).await, Ok(n) if n > 0) {} };
            tokio::select! { x = give => x, _ = gone => Ok(()) }
        }
        _ => say(&mut c, "404 Not Found", "{}").await,
    }
}
async fn say(c: &mut TcpStream, code: &str, body: &str) -> Result<()> {
    c.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await?;
    Ok(c.shutdown().await?)
}

fn file(t: &Torrent, n: usize) -> Result<(String, u64)> {
    t.with_metadata(|m| m.file_infos.get(n).map(|f| (f.relative_filename.to_string_lossy().into_owned(), f.len)))?.context("no such file")
}
impl Engine {
    async fn session(&self) -> Result<&Arc<Session>> {
        self.session.get_or_try_init(|| async {
            let o = SessionOptions {
                peer_limit: Some(90), disable_local_service_discovery: true,
                connect: Some(ConnectionOptions { peer_opts: Some(PeerConnectionOptions { connect_timeout: Some(Duration::from_secs(4)), read_write_timeout: Some(Duration::from_secs(12)), ..Default::default() }), ..Default::default() }),
                ratelimits: LimitsConfig { upload_bps: NonZeroU32::new(256 * 1024), download_bps: None },
                dht: Some(librqbit::DhtSessionConfig { persistence: None, ..Default::default() }),
                ..Default::default()
            };
            Session::new_with_opts(self.dir.clone(), o).await
        }).await
    }
    fn get(&self, hash: &str) -> Option<Torrent> { self.session.get()?.get(TorrentIdOrHash::parse(hash).ok()?) }
    /// The player asks for one film at a time: a request that comes late does not undo a newer one.
    async fn wish(&self, turn: u64, hash: &str) -> bool {
        { let mut w = self.want.lock().unwrap(); if turn < w.0 { return false } *w = (turn, hash.into()); }
        self.only(hash).await;
        true
    }
    fn wanted(&self, hash: &str) -> Result<()> { if self.want.lock().unwrap().1 == hash { Ok(()) } else { bail!("something else is wanted by now") } }
    async fn only(&self, hash: &str) {
        let Some(session) = self.session.get() else { return };
        let old: Vec<(usize, String)> = session.with_torrents(|all| all.map(|(id, t)| (id, t.info_hash().as_string())).filter(|t| t.1 != hash).collect());
        for (id, h) in old {
            if let Err(x) = session.delete(TorrentIdOrHash::Id(id), true).await { eprintln!("engine: {x:#}"); }
            let _ = tokio::fs::remove_dir_all(self.dir.join(&h)).await;
        }
    }
}

async fn open(e: &Arc<Engine>, hash: &str, want: Option<usize>, more: Vec<String>) -> Result<(Torrent, usize)> {
    // Asked twice at once, the second waits for the first.
    let turn = e.open.lock().unwrap().entry(hash.into()).or_default().clone();
    let _turn = turn.lock().await;
    let session = e.session().await?;
    let choose = |files: &[(String, u64)]| {
        // The add-on's number counts when it is a film; otherwise the largest one.
        want.filter(|n| files.get(*n).is_some_and(|f| video(&f.0))).or_else(|| files.iter().enumerate().filter(|f| video(&f.1.0)).max_by_key(|f| f.1.1).map(|f| f.0)).context("there is no film in it")
    };
    if let Some(t) = e.get(hash) {
        let files = t.with_metadata(|m| m.file_infos.iter().map(|f| (f.relative_filename.to_string_lossy().into_owned(), f.len)).collect::<Vec<_>>())?;
        let n = choose(&files)?;
        if t.only_files().is_some_and(|o| o != [n]) { session.update_only_files(&t, &[n].into_iter().collect()).await?; }
        if t.is_paused() { session.unpause(&t).await?; }
        return Ok((t, n));
    }
    let trackers: Vec<String> = more.into_iter().filter(|t| ["udp://", "http://", "https://"].iter().any(|p| t.starts_with(p))).take(20).chain(TRACKERS.iter().map(|t| t.to_string())).collect();
    let o = AddTorrentOptions { list_only: true, trackers: Some(trackers.clone()), ..Default::default() };
    let AddTorrentResponse::ListOnly(l) = timeout(Duration::from_secs(40), session.add_torrent(AddTorrent::from_url(format!("magnet:?xt=urn:btih:{hash}")), Some(o))).await.context("nobody has it")?? else { bail!("it did not open") };
    e.wanted(hash)?;
    let files = l.info.iter_file_details().map(|f| (f.filename.to_string(), f.len)).collect::<Vec<_>>();
    let n = choose(&files)?;
    let o = AddTorrentOptions { only_files: Some(vec![n]), overwrite: true, output_folder: Some(e.dir.join(hash).to_string_lossy().into_owned()), trackers: Some(trackers), initial_peers: Some(l.seen_peers), ..Default::default() };
    let t = session.add_torrent(AddTorrent::from_bytes(l.torrent_bytes), Some(o)).await?.into_handle().context("it did not start")?;
    timeout(Duration::from_secs(20), t.wait_until_initialized()).await??;
    if let Err(x) = e.wanted(hash) { let _ = session.delete(t.id().into(), true).await; return Err(x) }
    Ok((t, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(range("bytes=5-", 10), Some((5, 10)));
        assert_eq!(range(" bytes=0-0", 10), Some((0, 1)));
        assert_eq!(range("bytes=-3", 10), Some((7, 10)));
        assert_eq!(range("bytes=2-99", 10), Some((2, 10)));
        assert_eq!(range("bytes=10-", 10), None);
        assert_eq!(range("items=1-2", 10), None);
    }
    #[test]
    fn words() { assert_eq!(unescape("udp%3A%2F%2Fa%20%zz"), "udp://a %zz"); assert!(video("a/b.MKV") && !video("a.srt") && !video("mkv")); }
}
