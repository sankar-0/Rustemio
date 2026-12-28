//! What surrounds a title: cast, film series, similar titles, where to watch, and what each streaming service has.
//! Cast, series and people come from the TMDB add-on; the rest from JustWatch's public site data. Neither needs a key.
use crate::{ar, env::{HTTP, cached_get}, lang, logos};
use futures::{StreamExt, stream};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Default)]
pub struct Person { pub name: String, pub role: String, pub photo: String }
#[derive(Clone, Default)]
pub struct Offer { pub name: String, pub icon: String, pub url: String }
#[derive(Clone, Default)]
pub struct Found { pub ty: String, pub id: String, pub name: String, pub poster: String, pub bg: String, pub year: String, pub rating: String, pub desc: String }

/// Name, JustWatch code, country whose list is shown, logo.
pub const SERVICES: [(&str, &str, &str, &str); 11] = [
    ("Netflix", "nfx", "SA", logos::NETFLIX), ("Disney+", "dnp", "SA", logos::DISNEY), ("Prime Video", "prv", "SA", logos::PRIME), ("Apple TV+", "atp", "SA", logos::APPLE),
    ("Max", "mxx", "US", logos::MAX), ("OSN+", "osn", "SA", logos::OSN), ("Shahid", "sha", "SA", ""), ("Hulu", "hlu", "US", logos::HULU),
    ("Crunchyroll", "cru", "US", ""), ("STARZ", "stz", "US", logos::STARZ), ("AMC+", "acp", "US", ""),
];
/// First film of each series offered on the home page.
pub const SETS: [&str; 32] = [
    "tt0241527", "tt0120737", "tt0848228", "tt0372784", "tt2250912", "tt0232500", "tt0117060", "tt2911666", "tt0076759", "tt0107290", "tt0325980", "tt1160419", "tt0133093", "tt0068646", "tt0099785", "tt0088763",
    "tt0114709", "tt0126029", "tt0268380", "tt1323594", "tt0441773", "tt0892769", "tt0351283", "tt1392170", "tt0418279", "tt0499549", "tt0120903", "tt0088247", "tt0078748", "tt1457767", "tt0258463", "tt0119654",
];

fn s(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or_default().trim().to_string() }
fn enc(q: &str) -> String { q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

// ---------------------------------------------------------------- TMDB add-on

async fn meta(ty: &str, id: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(&cached_get(format!("{}/meta/{ty}/{id}.json", ar::addon())).await.ok()?).ok()?;
    let m = v["meta"].clone();
    (!s(&m, "name").is_empty()).then_some(m)
}
fn found(m: &Value, ty: &str) -> Found {
    let a = ar::parse(m);
    Found { ty: ty.into(), id: if a.imdb.starts_with("tt") { a.imdb } else { s(m, "id") }, name: a.name, poster: a.poster, bg: a.bg, year: a.year, rating: a.rating, desc: a.desc }
}
/// Name of the film series and the ids of its other parts.
fn series_of(m: &Value) -> Option<(String, Vec<String>)> {
    let parts: Vec<(String, String)> = m["links"].as_array()?.iter().filter_map(|l| { let u = l["url"].as_str()?; u.contains("/detail/movie/").then(|| (s(l, "category"), u.rsplit('/').next().unwrap_or("").to_string())) }).collect();
    Some((parts.first()?.0.clone(), parts.into_iter().map(|p| p.1).collect()))
}
/// Cast, and the film series with all its parts in order.
pub async fn about(ty: &str, id: &str) -> (Vec<Person>, Option<(String, Vec<Found>)>) {
    let Some(m) = meta(ty, id).await else { return Default::default() };
    let cast = m["app_extras"]["cast"].as_array().into_iter().flatten().take(40).map(|c| Person { name: s(c, "name"), role: s(c, "character"), photo: s(c, "photo") }).filter(|c| !c.name.is_empty()).collect();
    let Some((name, parts)) = series_of(&m).filter(|_| ty == "movie") else { return (cast, None) };
    let mut all: Vec<Found> = stream::iter(parts).map(|p| async move { meta("movie", &p).await.map(|m| found(&m, "movie")) }).buffer_unordered(6).filter_map(|x| async { x }).collect().await;
    all.push(found(&m, "movie"));
    // Announced parts have no year yet.
    all.sort_by_key(|f| (f.year.is_empty(), f.year.clone(), f.id.clone()));
    all.dedup_by(|a, b| a.id == b.id);
    (cast, Some((name, all)))
}
/// Name and pictures of the film series that `seed` belongs to.
pub async fn set_card(seed: &str) -> Option<Found> {
    let m = meta("movie", seed).await?;
    let (name, _) = series_of(&m)?;
    Some(Found { name, id: seed.into(), ty: "collection".into(), ..found(&m, "movie") })
}
/// Films and series of a person.
pub async fn works(name: &str) -> [Vec<Found>; 2] {
    let list = |ty: &'static str| async move {
        let Ok(t) = cached_get(format!("{}/catalog/{ty}/tmdb.search/search={}.json", ar::addon(), enc(name))).await else { return vec![] };
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        v["metas"].as_array().into_iter().flatten().map(|m| found(m, ty)).filter(|f| !f.poster.is_empty() && !f.id.contains("no-content")).collect()
    };
    let (a, b) = futures::join!(list("movie"), list("series"));
    [a, b]
}

// ---------------------------------------------------------------- JustWatch

static SEEN: LazyLock<Mutex<HashMap<String, (Instant, Value)>>> = LazyLock::new(Default::default);
async fn ask(query: &str, vars: Value) -> Option<Value> {
    let body = json!({ "query": query, "variables": vars }).to_string();
    if let Some((at, v)) = SEEN.lock().unwrap().get(&body) && at.elapsed() < Duration::from_secs(3600) { return Some(v.clone()) }
    let r = HTTP.post("https://apis.justwatch.com/graphql").header("content-type", "application/json").timeout(Duration::from_secs(15)).body(body.clone()).send().await.ok()?;
    let v: Value = serde_json::from_str(&r.text().await.ok()?).ok()?;
    let d = v["data"].clone();
    if !d.is_object() { return None }
    let mut seen = SEEN.lock().unwrap();
    if seen.len() > 120 { seen.clear(); }
    seen.insert(body, (Instant::now(), d.clone()));
    Some(d)
}
fn pic(u: &str) -> String { if u.starts_with('/') { format!("https://images.justwatch.com{}", u.replace("{format}", "jpg")) } else { String::new() } }
fn titles(list: &Value) -> Vec<Found> {
    list["edges"].as_array().into_iter().flatten().filter_map(|e| {
        let (n, c) = (&e["node"], &e["node"]["content"]);
        let id = c["externalIds"]["imdbId"].as_str().filter(|i| i.starts_with("tt"))?;
        Some(Found { ty: if n["objectType"] == "SHOW" { "series" } else { "movie" }.into(), id: id.into(), name: s(c, "title"), poster: pic(&s(c, "posterUrl")), year: c["originalReleaseYear"].as_i64().map(|y| y.to_string()).unwrap_or_default(), ..Default::default() })
    }).collect()
}
fn tongue() -> &'static str { if lang::en() { "en" } else { "ar" } }

/// Similar titles, and the services of `country` that stream this one.
pub async fn market(ty: &str, id: &str, name: &str, country: &str) -> (Vec<Found>, Vec<Offer>) {
    const Q: &str = "query T($c:Country!,$l:Language!,$f:TitleFilter){popularTitles(country:$c,first:8,filter:$f){edges{node{content(country:$c,language:$l){externalIds{imdbId}} offers(country:$c,platform:WEB){monetizationType standardWebURL package{clearName technicalName icon(profile:S100)}} ... on MovieOrShow{similarTitlesV2(country:$c,first:24,filter:{}){edges{node{objectType content(country:$c,language:$l){title originalReleaseYear posterUrl(profile:S332) externalIds{imdbId}}}}}}}}}}";
    let kind = if ty == "movie" { "MOVIE" } else { "SHOW" };
    let Some(d) = ask(Q, json!({ "c": country, "l": tongue(), "f": { "searchQuery": name, "objectTypes": [kind] } })).await else { return Default::default() };
    let Some(n) = d["popularTitles"]["edges"].as_array().into_iter().flatten().map(|e| &e["node"]).find(|n| n["content"]["externalIds"]["imdbId"] == id) else { return Default::default() };
    let offers = |kinds: &[&str]| {
        let mut v: Vec<(String, Offer)> = vec![];
        for o in n["offers"].as_array().into_iter().flatten().filter(|o| kinds.contains(&o["monetizationType"].as_str().unwrap_or(""))) {
            let (tech, url) = (s(&o["package"], "technicalName"), s(o, "standardWebURL"));
            if url.starts_with("https://") && v.iter().all(|x| x.0 != tech) { v.push((tech, Offer { name: s(&o["package"], "clearName"), icon: pic(&s(&o["package"], "icon")), url })); }
        }
        v.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    let mut at = offers(&["FLATRATE", "FREE", "ADS", "FLATRATE_AND_BUY"]);
    if at.is_empty() { at = offers(&["RENT", "BUY"]); }
    (titles(&n["similarTitlesV2"]), at)
}
/// Anime by itself: cartoons that a Japanese studio only had a share in stay out, but for a few that belong.
pub async fn anime(films: bool) -> Vec<Found> {
    const Q: &str = "query A($c:Country!,$l:Language!,$f:TitleFilter){popularTitles(country:$c,first:90,filter:$f){edges{node{objectType content(country:$c,language:$l){title productionCountries originalReleaseYear posterUrl(profile:S332) externalIds{imdbId}}}}}}";
    const ALSO: [&str; 6] = ["tt12343534", "tt21209876", "tt0214341", "tt0347149", "tt0113568", "tt0318871"];
    let Some(mut d) = ask(Q, json!({ "c": "US", "l": tongue(), "f": { "genres": ["ani"], "productionCountries": ["JP"], "objectTypes": [if films { "MOVIE" } else { "SHOW" }] } })).await else { return vec![] };
    if let Some(v) = d["popularTitles"]["edges"].as_array_mut() {
        v.retain(|e| { let c = &e["node"]["content"]; c["productionCountries"] == json!(["JP"]) || c["externalIds"]["imdbId"].as_str().is_some_and(|i| ALSO.contains(&i)) });
    }
    titles(&d["popularTitles"])
}
/// One page of what a service has, most watched first, and where the next page starts.
pub async fn service(i: usize, series: bool, after: String) -> Option<(Vec<Found>, Option<String>)> {
    const Q: &str = "query P($c:Country!,$l:Language!,$f:TitleFilter,$a:String){popularTitles(country:$c,first:40,after:$a,filter:$f){pageInfo{endCursor hasNextPage} edges{node{objectType content(country:$c,language:$l){title originalReleaseYear posterUrl(profile:S332) externalIds{imdbId}}}}}}";
    let (_, code, country, _) = SERVICES[i];
    let d = ask(Q, json!({ "c": country, "l": tongue(), "a": after, "f": { "packages": [code], "objectTypes": [if series { "SHOW" } else { "MOVIE" }] } })).await?;
    let p = &d["popularTitles"];
    let next = p["pageInfo"]["endCursor"].as_str().filter(|_| p["pageInfo"]["hasNextPage"] == true).map(String::from);
    Some((titles(p), next))
}
