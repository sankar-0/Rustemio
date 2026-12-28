//! stremio-core `Env`: HTTP with an SWR cache, JSON file storage, tokio executors.
use futures::{Future, FutureExt, future};
use http::{Method, Request};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, atomic::{AtomicIsize, Ordering}, mpsc},
    time::{Duration, Instant, SystemTime},
};
use stremio_core::{
    models::{ctx::Ctx, streaming_server::StreamingServer},
    runtime::{ConditionalSend, Env, EnvError, EnvFuture, EnvFutureExt, TryEnvFuture},
    types::remote_config::ClientInfo,
};
use tokio::sync::OnceCell;

pub static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread().worker_threads(3).thread_stack_size(4 << 20).enable_all().build().expect("tokio")
});
pub static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Rustemio/0.2")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .pool_idle_timeout(Duration::from_secs(90))
        .build()
        .expect("http client")
});
/// Everything the app writes lives beside the executable, so the folder is portable.
pub static DATA: LazyLock<PathBuf> = LazyLock::new(|| {
    let dir = std::env::var_os("RUSTEMIO_DATA").map(PathBuf::from).unwrap_or_else(|| exe_dir().join("data"));
    for sub in ["store", "http", "img", "ar"] {
        let _ = fs::create_dir_all(dir.join(sub));
    }
    dir
});
pub static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Into::into)).unwrap_or_default()
}

/// Ask the UI thread to look at new state.
pub fn wake() {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    let h = HWND_MAIN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_APP, WPARAM(0), LPARAM(0)); }
    }
}

pub fn hash(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn age(path: &std::path::Path) -> Option<Duration> {
    SystemTime::now().duration_since(fs::metadata(path).ok()?.modified().ok()?).ok().or(Some(Duration::ZERO))
}

// ---------------------------------------------------------------- HTTP

type Body = Result<Arc<str>, String>;
type Slot = (Instant, Arc<OnceCell<Body>>);
static MEM: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Default::default);
const MEM_TTL: Duration = Duration::from_secs(600);
const DISK_FRESH: Duration = Duration::from_secs(3 * 3600);

pub async fn get_text(url: &str) -> Body {
    let r = HTTP.get(url).send().await.map_err(|e| e.without_url().to_string())?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status().as_u16()));
    }
    r.text().await.map(Into::into).map_err(|e| e.without_url().to_string())
}

/// Direct links stop working after a while, and an empty list may be filled any minute; torrents stay what they are.
fn keeps(t: &str) -> bool { t.contains("\"infoHash\"") && !t.contains("\"url\"") }
/// Answers nobody has renewed for a month make room.
pub fn trim() {
    std::thread::spawn(|| for f in fs::read_dir(DATA.join("http")).into_iter().flatten().flatten() {
        if age(&f.path()).is_some_and(|a| a > Duration::from_secs(30 * 86400)) { let _ = fs::remove_file(f.path()); }
    });
}
/// Shared by every GET: concurrent callers join one request, catalogs and metas survive restarts.
pub async fn cached_get(url: String) -> Body {
    // Sign-in codes: a kept answer would give the same code again, and "not yet" long after it was approved.
    if url.contains("127.0.0.1") || url.contains("localhost") || url.contains("api.strem.io") || url.contains("link.stremio.com") {
        return get_text(&url).await;
    }
    let cell = {
        let mut mem = MEM.lock().unwrap();
        if mem.len() > 90 {
            mem.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(60));
        }
        let slot = mem.entry(url.clone()).or_insert_with(|| (Instant::now(), Default::default()));
        if slot.0.elapsed() > MEM_TTL || matches!(slot.1.get(), Some(Err(_))) {
            *slot = (Instant::now(), Default::default());
        }
        slot.1.clone()
    };
    cell.get_or_init(|| async {
        // Lists of torrents are kept for some hours too, so that a title opens without waiting for the add-ons.
        let stream = url.contains("/stream/");
        let on_disk = (stream || url.contains("/catalog/") || url.contains("/meta/")) && !url.contains("search=");
        if !on_disk {
            return get_text(&url).await;
        }
        let path = DATA.join("http").join(hash(&url));
        let old = age(&path);
        if !(stream && old.is_none_or(|a| a > 2 * DISK_FRESH)) && let Ok(text) = fs::read_to_string(&path) {
            if old.is_none_or(|a| a > if stream { DISK_FRESH / 6 } else { DISK_FRESH }) {
                let (url, path) = (url.clone(), path.clone());
                RT.spawn(async move {
                    if let Ok(t) = get_text(&url).await && (!stream || keeps(&t)) { let _ = fs::write(path, t.as_bytes()); }
                });
            }
            return Ok(text.into());
        }
        let t = get_text(&url).await?;
        if serde_json::from_str::<serde::de::IgnoredAny>(&t).is_ok() && (!stream || keeps(&t)) {
            let _ = fs::write(path, t.as_bytes());
        }
        Ok(t)
    }).await.clone()
}

/// Folders that can be rebuilt from the network at any time.
fn cache_dirs() -> [PathBuf; 4] { ["img", "http", "ar", "server/Stremio/stremio-cache"].map(|d| DATA.join(d)) }
pub fn cache_size() -> u64 {
    fn sum(p: &std::path::Path) -> u64 { fs::read_dir(p).into_iter().flatten().flatten().map(|e| match e.metadata() { Ok(m) if m.is_dir() => sum(&e.path()), Ok(m) => m.len(), _ => 0 }).sum() }
    cache_dirs().iter().map(|d| sum(d)).sum()
}
pub fn clear_cache() {
    MEM.lock().unwrap().clear();
    for d in cache_dirs() { let _ = fs::remove_dir_all(&d); let _ = fs::create_dir_all(&d); }
}

// ---------------------------------------------------------------- storage

type Write = (PathBuf, Option<Vec<u8>>);
/// One writer thread keeps writes ordered; rename makes each of them atomic.
static WRITER: LazyLock<Mutex<mpsc::Sender<Write>>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<Write>();
    std::thread::spawn(move || {
        for (path, data) in rx {
            match data {
                Some(d) => {
                    let tmp = path.with_extension("tmp");
                    if fs::write(&tmp, d).is_ok() { let _ = fs::rename(tmp, path); }
                }
                None => { let _ = fs::remove_file(path); }
            }
            PENDING.fetch_sub(1, Ordering::SeqCst);
        }
    });
    Mutex::new(tx)
});
static PENDING: AtomicIsize = AtomicIsize::new(0);

pub fn store(key: &str, data: Option<Vec<u8>>) {
    PENDING.fetch_add(1, Ordering::SeqCst);
    let _ = WRITER.lock().unwrap().send((DATA.join("store").join(format!("{key}.json")), data));
}
pub fn flush() {
    let t = Instant::now();
    while PENDING.load(Ordering::SeqCst) > 0 && t.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
}
pub fn load<T: for<'de> Deserialize<'de>>(key: &str) -> Result<Option<T>, EnvError> {
    match fs::read(DATA.join("store").join(format!("{key}.json"))) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(EnvError::StorageReadError(e.to_string())),
    }
}

// ---------------------------------------------------------------- Env

type Job = EnvFuture<'static, ()>;
static SEQ: LazyLock<tokio::sync::mpsc::UnboundedSender<Job>> = LazyLock::new(|| {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Job>();
    RT.spawn(async move { while let Some(job) = rx.recv().await { job.await } });
    tx
});

pub enum AppEnv {}

impl Env for AppEnv {
    fn fetch<IN: Serialize + ConditionalSend + 'static, OUT: for<'de> Deserialize<'de> + ConditionalSend + 'static>(
        request: Request<IN>,
    ) -> TryEnvFuture<OUT> {
        let (parts, body) = request.into_parts();
        let url = parts.uri.to_string();
        let body = serde_json::to_string(&body).ok().filter(|b| b != "null");
        async move {
            let text = if parts.method == Method::GET {
                cached_get(url).await
            } else {
                async {
                    let mut r = HTTP.request(parts.method, &url).headers(parts.headers);
                    if let Some(b) = body { r = r.body(b); }
                    let r = r.send().await.map_err(|e| e.without_url().to_string())?;
                    if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())); }
                    r.text().await.map(Into::into).map_err(|e| e.to_string())
                }.await
            }.map_err(EnvError::Fetch)?;
            serde_json::from_str(&text).map_err(EnvError::from)
        }.boxed_env()
    }
    fn fetch_text(request: Request<()>) -> TryEnvFuture<String> {
        let url = request.uri().to_string();
        async move { get_text(&url).await.map(|t| t.to_string()).map_err(EnvError::Fetch) }.boxed_env()
    }
    fn get_storage<T: for<'de> Deserialize<'de> + ConditionalSend + 'static>(key: &str) -> TryEnvFuture<Option<T>> {
        future::ready(load(key)).boxed_env()
    }
    fn set_storage<T: Serialize>(key: &str, value: Option<&T>) -> TryEnvFuture<()> {
        let r = value.map(serde_json::to_vec).transpose().map(|d| store(key, d)).map_err(EnvError::from);
        future::ready(r).boxed_env()
    }
    fn exec_concurrent<F: Future<Output = ()> + ConditionalSend + 'static>(future: F) {
        RT.spawn(future);
    }
    fn exec_sequential<F: Future<Output = ()> + ConditionalSend + 'static>(future: F) {
        let _ = SEQ.send(future.boxed());
    }
    fn now() -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now()
    }
    fn flush_analytics() -> EnvFuture<'static, ()> {
        future::ready(()).boxed_env()
    }
    fn client_info() -> ClientInfo {
        ClientInfo { platform: "desktop".into(), os: Some("windows".into()), ..Default::default() }
    }
    fn analytics_context(_: &Ctx, _: &StreamingServer, _: &str) -> serde_json::Value {
        serde_json::Value::Null
    }
    #[cfg(debug_assertions)]
    fn log(message: String) {
        eprintln!("[core] {message}");
    }
}

/// How long openings took, kept on this computer only, to find out why one was slow.
pub fn note(line: &str) {
    use std::io::Write;
    let f = DATA.join("speed.log");
    let _ = std::fs::create_dir_all(&*DATA);
    let big = std::fs::metadata(&f).is_ok_and(|m| m.len() > 100_000);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(&f) { let _ = writeln!(f, "{} {line}", chrono::Local::now().format("%m-%d %H:%M:%S")); }
}
