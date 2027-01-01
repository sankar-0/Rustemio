//! Arabic layer: titles, overviews, episode names and posters from TMDB (ar-SA).
use crate::env::{DATA, RT, age, cached_get, get_text, wake};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, fs, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};
use tokio::sync::Semaphore;

/// Community TMDB addon; answers IMDb ids and needs no key.
const ADDON: &str = "https://tmdb.elfhosted.com/%7B%22language%22%3A%22ar-SA%22%7D";
/// The same add-on in the language of the interface.
pub fn addon() -> &'static str { if crate::lang::en() { "https://tmdb.elfhosted.com/%7B%22language%22%3A%22en-US%22%7D" } else { ADDON } }

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Ar {
    pub name: String, pub desc: String, pub poster: String, pub bg: String,
    pub genres: Vec<String>, pub cast: Vec<String>, pub year: String, pub runtime: String, pub imdb: String, pub rating: String,
    /// Title art. `None` when it was never asked for.
    pub logo: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Ep { pub name: String, pub desc: String, pub thumb: String }

#[derive(Clone)]
enum St { Loading(Instant), Ready(Arc<Ar>), Fail(Instant) }
static MAP: LazyLock<Mutex<HashMap<String, St>>> = LazyLock::new(Default::default);
static EPS: LazyLock<Mutex<Option<(String, Arc<HashMap<String, Ep>>)>>> = LazyLock::new(Default::default);
static SEM: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(8));
pub static TMDB_KEY: LazyLock<Mutex<String>> = LazyLock::new(Default::default);

fn s(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or_default().trim().to_string() }

/// Where TMDB has no Arabic it answers in the language of the work; the name people know is better than one nobody can read.
fn readable(name: String) -> String { if name.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')) { String::new() } else { name } }

pub fn parse(m: &Value) -> Ar {
    let links = |c: &str| m["links"].as_array().into_iter().flatten().filter(|l| l["category"] == c).filter_map(|l| l["name"].as_str().map(String::from)).collect::<Vec<_>>();
    Ar {
        name: readable(s(m, "name")), desc: s(m, "description"),
        poster: s(m, "poster").replace("/w500/", "/w342/"), bg: s(m, "background").replace("/original/", "/w1280/"),
        genres: m["genres"].as_array().or(m["genre"].as_array()).into_iter().flatten().filter_map(|g| g.as_str().map(String::from)).collect(),
        cast: links("Cast"), year: s(m, "releaseInfo"), runtime: s(m, "runtime"), imdb: s(m, "imdb_id"), rating: s(m, "imdbRating"), logo: m["logo"].as_str().map(|u| u.replace("/original/", "/w500/")),
    }
}

async fn fetch(ty: &str, id: &str) -> Option<(Ar, HashMap<String, Ep>)> {
    let key = TMDB_KEY.lock().unwrap().clone();
    if !key.is_empty() && id.starts_with("tt") {
        let u = format!("https://api.themoviedb.org/3/find/{id}?external_source=imdb_id&language=ar&api_key={key}");
        if let Ok(t) = get_text(&u).await && let Ok(v) = serde_json::from_str::<Value>(&t) {
            let m = &v[if ty == "movie" { "movie_results" } else { "tv_results" }][0];
            if m.is_object() {
                let img = |k: &str, size: &str| m[k].as_str().map(|p| format!("https://image.tmdb.org/t/p/{size}{p}")).unwrap_or_default();
                let name = if ty == "movie" { s(m, "title") } else { s(m, "name") };
                let base = Ar { name: readable(name), desc: s(m, "overview"), poster: img("poster_path", "w342"), bg: img("backdrop_path", "w1280"), imdb: id.into(), ..Default::default() };
                if ty == "movie" { return Some((base, HashMap::new())); }
            }
        }
    }
    let t = get_text(&format!("{ADDON}/meta/{ty}/{id}.json")).await.ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    let m = &v["meta"];
    if s(m, "name").is_empty() { return None; }
    let eps = m["videos"].as_array().into_iter().flatten().map(|e| (s(e, "id"), Ep {
        name: s(e, "name"), desc: s(e, "overview"), thumb: s(e, "thumbnail").replace("/w500/", "/w300/"),
    })).collect();
    let mut a = parse(m);
    a.logo.get_or_insert_default();
    Some((a, eps))
}

/// Title art as TMDB has it, in Arabic when there is one. Outer `None`: still loading; inner: there is none.
pub fn logo(ty: &str, id: &str) -> Option<Option<String>> {
    let Some(a) = get(ty, id)? else { return Some(None) };
    if let Some(l) = &a.logo { return Some(Some(l.clone()).filter(|l| !l.is_empty())) }
    // Known from a list or an older version, without the art: ask once.
    static ASKED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
    let mut asked = ASKED.lock().unwrap();
    if let Some(at) = asked.get(id) { return (at.elapsed() > Duration::from_secs(4)).then_some(None) }
    asked.insert(id.into(), Instant::now());
    let (ty, id) = (ty.to_string(), id.to_string());
    RT.spawn(async move {
        let mut new = Ar::clone(&a);
        match fetch(&ty, &id).await { Some((n, _)) => new = Ar { logo: Some(n.logo.unwrap_or_default()), ..new }, None => new.logo = Some(String::new()) }
        if new.logo.as_ref().is_some_and(|l| !l.is_empty()) { let _ = fs::write(DATA.join("ar").join(format!("{}.json", id.replace(':', "_"))), serde_json::to_vec(&new).unwrap_or_default()); }
        MAP.lock().unwrap().insert(id, St::Ready(Arc::new(new)));
        wake();
    });
    None
}

/// Outer `None`: still loading. Inner `None`: no Arabic data, use the original.
pub fn get(ty: &str, id: &str) -> Option<Option<Arc<Ar>>> {
    if !(id.starts_with("tt") || id.starts_with("tmdb:")) || !matches!(ty, "movie" | "series") { return Some(None); }
    let mut map = MAP.lock().unwrap();
    match map.get(id) {
        Some(St::Ready(a)) => return Some(Some(a.clone())),
        // Do not hold the original title hostage to a slow translation.
        Some(St::Loading(at)) => return if at.elapsed() > Duration::from_millis(2500) { Some(None) } else { None },
        Some(St::Fail(at)) if at.elapsed() < Duration::from_secs(120) => return Some(None),
        _ => {}
    }
    if map.len() > 1500 { map.clear(); }
    map.insert(id.into(), St::Loading(Instant::now()));
    let (ty, id) = (ty.to_string(), id.to_string());
    RT.spawn(async move {
        let file = DATA.join("ar").join(format!("{}.json", id.replace(':', "_")));
        let cached = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Ar>(&b).ok()).map(|a| Ar { name: readable(a.name), ..a });
        let stale = age(&file).is_none_or(|a| a > Duration::from_secs(14 * 86400));
        if let Some(a) = &cached {
            MAP.lock().unwrap().insert(id.clone(), St::Ready(Arc::new(a.clone())));
            wake();
            if !stale { return }
        }
        let got = { let _p = SEM.acquire().await; fetch(&ty, &id).await };
        let st = match got {
            Some((a, eps)) => {
                let _ = fs::write(&file, serde_json::to_vec(&a).unwrap_or_default());
                if !eps.is_empty() { let _ = fs::write(file.with_extension("eps"), serde_json::to_vec(&eps).unwrap_or_default()); }
                St::Ready(Arc::new(a))
            }
            None if cached.is_some() => return,
            None => St::Fail(Instant::now()),
        };
        MAP.lock().unwrap().insert(id, st);
        wake();
    });
    None
}

/// Episode names of the open series (one series is kept in memory).
pub fn episodes(id: &str) -> Arc<HashMap<String, Ep>> {
    let mut slot = EPS.lock().unwrap();
    if let Some((k, e)) = &*slot && k == id { return e.clone(); }
    match fs::read(DATA.join("ar").join(format!("{}.eps", id.replace(':', "_")))).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(e) => { let e: Arc<HashMap<String, Ep>> = Arc::new(e); *slot = Some((id.into(), e.clone())); e }
        None => { let e = Arc::new(HashMap::new()); *slot = Some((id.into(), e.clone())); e },
    }
}

/// A TMDB catalog page (`catalog` like `movie/tmdb.top` plus extras) as (type, id, Arabic data).
pub async fn catalog(ty: &str, rest: &str) -> Vec<(String, String, Ar)> {
    let Ok(t) = cached_get(format!("{ADDON}/catalog/{ty}/{rest}.json")).await else { return vec![] };
    let v: Value = serde_json::from_str(&t).unwrap_or_default();
    v["metas"].as_array().into_iter().flatten().map(|m| {
        let a = parse(m);
        let id = if a.imdb.starts_with("tt") { a.imdb.clone() } else { s(m, "id") };
        if !a.name.is_empty() { MAP.lock().unwrap().entry(id.clone()).or_insert_with(|| St::Ready(Arc::new(a.clone()))); }
        (ty.to_string(), id, a)
    }).collect()
}
/// `tmdb:…` → IMDb id, which is what stream addons understand.
pub async fn resolve(ty: &str, id: &str) -> Option<String> {
    let t = cached_get(format!("{ADDON}/meta/{ty}/{id}.json")).await.ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    Some(s(&v["meta"], "imdb_id")).filter(|i| i.starts_with("tt"))
}

/// Episode names are stored apart from the light card data; fetch them once per series.
pub fn ensure_episodes(id: &str) {
    let file = DATA.join("ar").join(format!("{}.eps", id.replace(':', "_")));
    if !id.starts_with("tt") || age(&file).is_some_and(|a| a < Duration::from_secs(2 * 86400)) { return }
    let id = id.to_string();
    RT.spawn(async move {
        let Some((a, eps)) = fetch("series", &id).await else { return };
        let _ = fs::write(&file, serde_json::to_vec(&eps).unwrap_or_default());
        let _ = fs::write(file.with_extension("json"), serde_json::to_vec(&a).unwrap_or_default());
        MAP.lock().unwrap().insert(id, St::Ready(Arc::new(a)));
        EPS.lock().unwrap().take();
        wake();
    });
}
