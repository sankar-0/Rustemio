//! What surrounds a title: cast, film series, similar titles, where to watch, and what each streaming service has.
//! Cast, series and people come from the TMDB add-on; the rest from JustWatch's public site data. Neither needs a key.
use crate::{ar, env::{DATA, HTTP, age, cached_get, hash}, lang, logos};
use futures::{StreamExt, stream};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Default)]
pub struct Person { pub name: String, pub role: String, pub photo: String }
#[derive(Clone, Default)]
pub struct Offer { pub name: String, pub icon: String, pub url: String }
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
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
/// Films or series of a person, cached on disk for 24 h with a fast TMDB direct path when a key is set.
pub async fn works_kind(name: &str, ty: &'static str) -> Vec<Found> {
    let cache_key = format!("person_{ty}_{}_{}", if lang::en() { "en" } else { "ar" }, hash(name));
    let path = DATA.join("http").join(cache_key);
    if age(&path).is_some_and(|a| a < Duration::from_secs(86400))
        && let Ok(t) = std::fs::read_to_string(&path)
        && let Ok(v) = serde_json::from_str::<Value>(&t)
    {
        if let Some(arr) = v["metas"].as_array() {
            return arr.iter().map(|m| found(m, ty)).filter(|f| !f.poster.is_empty() && !f.id.contains("no-content")).collect();
        }
    }
    // Fast direct TMDB API path if user provided a TMDB key (~150 ms).
    let key = ar::TMDB_KEY.lock().unwrap().clone();
    if !key.is_empty() {
        let lang_q = if lang::en() { "en-US" } else { "ar-SA" };
        let u = format!("https://api.themoviedb.org/3/search/person?api_key={key}&language={lang_q}&query={}", enc(name));
        if let Ok(r) = HTTP.get(&u).timeout(Duration::from_secs(6)).send().await
            && let Ok(t) = r.text().await
            && let Ok(v) = serde_json::from_str::<Value>(&t)
            && let Some(pid) = v["results"][0]["id"].as_u64()
        {
            let ep = if ty == "movie" { "movie_credits" } else { "tv_credits" };
            let cu = format!("https://api.themoviedb.org/3/person/{pid}/{ep}?api_key={key}&language={lang_q}");
            if let Ok(r) = HTTP.get(&cu).timeout(Duration::from_secs(6)).send().await
                && let Ok(t) = r.text().await
                && let Ok(v) = serde_json::from_str::<Value>(&t)
                && let Some(cast) = v["cast"].as_array()
            {
                let mut rows: Vec<(f64, Found)> = cast.iter().filter_map(|m| {
                    let poster = m["poster_path"].as_str()?;
                    let tid = m["id"].as_u64()?;
                    let title = m[if ty == "movie" { "title" } else { "name" }].as_str()?.trim().to_string();
                    if title.is_empty() { return None; }
                    let date = m[if ty == "movie" { "release_date" } else { "first_air_date" }].as_str().unwrap_or("");
                    let year = date.get(..4).unwrap_or("").to_string();
                    let pop = m["popularity"].as_f64().unwrap_or(0.);
                    let rating = m["vote_average"].as_f64().filter(|x| *x > 0.).map(|x| format!("{x:.1}")).unwrap_or_default();
                    let bg = m["backdrop_path"].as_str().map(|b| format!("https://image.tmdb.org/t/p/w1280{b}")).unwrap_or_default();
                    Some((pop, Found { ty: ty.into(), id: format!("tmdb:{tid}"), name: title, poster: format!("https://image.tmdb.org/t/p/w342{poster}"), bg, year, rating, desc: s(m, "overview") }))
                }).collect();
                rows.sort_by(|a, b| b.0.total_cmp(&a.0));
                let mut out: Vec<Found> = vec![];
                for (_, f) in rows {
                    if out.iter().all(|x| x.id != f.id) { out.push(f); }
                    if out.len() >= 40 { break; }
                }
                if !out.is_empty() { return out; }
            }
        }
    }
    let url = format!("{}/catalog/{ty}/tmdb.search/search={}.json", ar::addon(), enc(name));
    let Ok(r) = HTTP.get(&url).timeout(Duration::from_secs(9)).send().await else { return vec![] };
    if !r.status().is_success() { return vec![]; }
    let Ok(t) = r.text().await else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(&t) else { return vec![] };
    if v["metas"].is_array() { let _ = std::fs::write(&path, t.as_bytes()); }
    v["metas"].as_array().into_iter().flatten().map(|m| found(m, ty)).filter(|f| !f.poster.is_empty() && !f.id.contains("no-content")).collect()
}
/// Fast JustWatch search (~500 ms) for an actor's movies/series so the page populates immediately.
pub async fn works_fast_jw(name: &str) -> [Vec<Found>; 2] {
    const Q: &str = "query W($c:Country!,$l:Language!,$f:TitleFilter){popularTitles(country:$c,first:36,filter:$f){edges{node{objectType content(country:$c,language:$l){title originalReleaseYear posterUrl(profile:S332) externalIds{imdbId}}}}}}";
    let Some(d) = ask(Q, json!({ "c": "US", "l": tongue(), "f": { "searchQuery": name } })).await else { return Default::default() };
    let mut m = vec![];
    let mut s_list = vec![];
    for f in titles(&d["popularTitles"]) {
        if f.poster.is_empty() { continue; }
        if f.ty == "series" { s_list.push(f); } else { m.push(f); }
    }
    [m, s_list]
}
/// Films and series of a person.
pub async fn works(name: &str) -> [Vec<Found>; 2] {
    let (a, b) = futures::join!(works_kind(name, "movie"), works_kind(name, "series"));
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
/// The name of the whole series, for an entry that is one season of it.
fn whole(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    let cut = [" season ", " 2nd season", " 3rd season", " second season", " final season", " part ", " cour "].iter().filter_map(|c| low.find(c)).filter(|i| *i > 2).min().unwrap_or(name.len());
    let n = name.get(..cut).unwrap_or(name).trim_end_matches([':', ' ', '-']);
    n.strip_suffix(" (TV)").unwrap_or(n).to_string()
}
/// Anime that people watch these days and then the best known of all, series and films, from AniList. Kept for some hours.
pub async fn anime() -> [Vec<Found>; 2] {
    let path = DATA.join("http").join("anime_rows");
    let kept = || std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<[Vec<Found>; 2]>(&b).ok());
    if age(&path).is_some_and(|a| a < Duration::from_secs(6 * 3600)) && let Some(v) = kept() { return v }
    if let Some(v) = famous().await { let _ = std::fs::write(&path, serde_json::to_vec(&v).unwrap_or_default()); return v }
    if let Some(v) = kept() { return v }
    let (a, b) = futures::join!(anime_market(false), anime_market(true));
    [a, b]
}
async fn famous() -> Option<[Vec<Found>; 2]> {
    const Q: &str = "fragment f on Media{id title{romaji english} startDate{year} coverImage{extraLarge}} {now:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}} top:Page(perPage:50){media(type:ANIME,format_in:[TV,ONA],sort:POPULARITY_DESC,isAdult:false){...f}} top2:Page(perPage:50,page:2){media(type:ANIME,format_in:[TV,ONA],sort:POPULARITY_DESC,isAdult:false){...f}} filmnow:Page(perPage:10){media(type:ANIME,format:MOVIE,sort:TRENDING_DESC,isAdult:false,popularity_greater:100000,status_not:NOT_YET_RELEASED){...f}} film:Page(perPage:50){media(type:ANIME,format:MOVIE,sort:POPULARITY_DESC,isAdult:false){...f}}}";
    let post = async |u: &str, body: Value| { let r = HTTP.post(u).header("content-type", "application/json").timeout(Duration::from_secs(15)).body(body.to_string()).send().await.ok()?.error_for_status().ok()?; serde_json::from_str::<Value>(&r.text().await.ok()?).ok() };
    let d = post("https://graphql.anilist.co", json!({ "query": Q })).await?;
    let of = |k: &str| d["data"][k]["media"].as_array().cloned().unwrap_or_default();
    let (mut shows, mut films) = (of("now"), of("filmnow"));
    // What is talked about now leads; the rest of the row is made of the well known.
    shows.truncate(24);
    for k in ["top", "top2"] { shows.extend(of(k)); }
    films.extend(of("film"));
    let mut ids: Vec<u64> = shows.iter().chain(&films).filter_map(|m| m["id"].as_u64()).collect();
    ids.sort(); ids.dedup();
    // The add-ons speak IMDb's numbers.
    let mut imdb: HashMap<u64, String> = HashMap::new();
    for part in futures::future::join_all(ids.chunks(90).map(|c| post("https://arm.haglund.dev/api/v2/ids", Value::Array(c.iter().map(|i| json!({ "anilist": i })).collect())))).await {
        for e in part?.as_array()? { if let (Some(a), Some(i)) = (e["anilist"].as_u64(), e["imdb"].as_str()) { imdb.insert(a, i.into()); } }
    }
    let row = |list: &[Value], ty: &str| {
        let mut out: Vec<(Found, i64)> = vec![];
        for m in list {
            let Some(id) = m["id"].as_u64().and_then(|i| imdb.get(&i)).filter(|i| i.starts_with("tt")) else { continue };
            let year = m["startDate"]["year"].as_i64().unwrap_or(9999);
            let name = m["title"]["english"].as_str().or(m["title"]["romaji"].as_str()).unwrap_or_default();
            let name = if ty == "series" { whole(name) } else { name.to_string() };
            // Seasons of one series are one card, which looks like the first of them.
            let new = Found { ty: ty.into(), id: id.clone(), name, poster: s(&m["coverImage"], "extraLarge"), year: if year < 9999 { year.to_string() } else { String::new() }, ..Default::default() };
            match out.iter_mut().find(|f| f.0.id == *id) { Some(f) => if year < f.1 { *f = (new, year); }, None => out.push((new, year)) }
        }
        out.into_iter().map(|f| f.0).take(60).collect::<Vec<_>>()
    };
    let v = [row(&shows, "series"), row(&films, "movie")];
    v.iter().all(|r| r.len() >= 10).then_some(v)
}
/// The same from JustWatch, should AniList be away: cartoons that a Japanese studio only had a share in stay out, but for a few that belong.
async fn anime_market(films: bool) -> Vec<Found> {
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
