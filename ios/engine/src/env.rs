//! The names under which the files shared with Windows look for the net, a folder and the tasks.
use std::{collections::HashMap, hash::{DefaultHasher, Hash, Hasher}, path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex, OnceLock}, time::{Duration, Instant, SystemTime}};

pub static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().user_agent("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Rustemio/0.1").connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(25)).build().expect("http client")
});
static HOME: OnceLock<PathBuf> = OnceLock::new();
pub static DATA: LazyLock<PathBuf> = LazyLock::new(|| HOME.get().cloned().unwrap_or_else(std::env::temp_dir));
pub fn keep_in(dir: &Path) {
    let dir = dir.join("rustemio-pages");
    for d in ["http", "ar"] { let _ = std::fs::create_dir_all(dir.join(d)); }
    let _ = HOME.set(dir);
}
/// Everything here is asked from inside the engine's own runtime.
pub struct Tasks;
pub static RT: Tasks = Tasks;
impl Tasks { pub fn spawn<F: Future<Output: Send> + Send + 'static>(&self, f: F) { tokio::spawn(f); } }
pub fn wake() {}
pub fn hash(s: &str) -> String { let mut h = DefaultHasher::new(); s.hash(&mut h); format!("{:016x}", h.finish()) }
pub fn age(p: &Path) -> Option<Duration> { SystemTime::now().duration_since(std::fs::metadata(p).ok()?.modified().ok()?).ok().or(Some(Duration::ZERO)) }

type Body = Result<Arc<str>, String>;
pub async fn get_text(url: &str) -> Body {
    let r = HTTP.get(url).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.without_url().to_string())?;
    r.text().await.map(Into::into).map_err(|e| e.without_url().to_string())
}
/// The same page is not fetched twice within ten minutes.
pub async fn cached_get(url: String) -> Body {
    static KEPT: LazyLock<Mutex<HashMap<String, (Instant, Arc<str>)>>> = LazyLock::new(Default::default);
    if let Some((at, t)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&url) && at.elapsed().as_secs() < 600 { return Ok(t.clone()) }
    let t = get_text(&url).await?;
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() > 60 { kept.clear(); }
    kept.insert(url, (Instant::now(), t.clone()));
    Ok(t)
}
