//! Ratings of a title: MDBList (IMDb, Rotten Tomatoes, Metacritic, Trakt, Letterboxd) with a key of the user's own, and MyAnimeList, which needs none.
use crate::{env::{DATA, HTTP, age, hash}, logos};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::{LazyLock, Mutex}, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Score {
    pub source: String,
    pub value: String,
}
impl Score {
    pub fn mark(&self) -> &'static str {
        match self.source.as_str() {
            "imdb" => logos::IMDB, "mal" => logos::MAL, "metacritic" => logos::METACRITIC, "trakt" => logos::TRAKT, "letterboxd" => logos::LETTERBOXD,
            "tomatoesaudience" => logos::POPCORN,
            // Below sixty it is not a tomato any more.
            _ if self.value.trim_end_matches('%').parse().is_ok_and(|v: u32| v < 60) => logos::SPLAT,
            _ => logos::TOMATO,
        }
    }
    fn turn(&self) -> usize { ["mal", "imdb", "tomatoes", "tomatoesaudience", "metacritic", "trakt", "letterboxd"].iter().position(|s| *s == self.source).unwrap_or(9) }
}
/// What MyAnimeList's members give an anime; of a series, its first season.
async fn mal(ty: &str, id: &str) -> Option<Score> {
    let path = DATA.join("http").join(format!("mal_{}", hash(id)));
    if age(&path).is_some_and(|a| a < Duration::from_secs(3 * 86400)) && let Ok(t) = std::fs::read_to_string(&path) { return Some(t).filter(|t| !t.is_empty()).map(|value| Score { source: "mal".into(), value }) }
    let ask = async |u: String| { let r = HTTP.get(u).timeout(Duration::from_secs(8)).send().await.ok()?.error_for_status().ok()?; r.text().await.ok() };
    let list: serde_json::Value = serde_json::from_str(&ask(format!("https://arm.haglund.dev/api/v2/imdb?id={id}")).await?).ok()?;
    let film = ty == "movie";
    let n = list.as_array()?.iter().filter(|e| e["myanimelist"].is_u64()).min_by_key(|e| ((e["media"] == "MOVIE") != film, e["media"] != "TV", e["thetvdb-season"].as_u64().unwrap_or(1).wrapping_sub(1), e["myanimelist"].as_u64()));
    let value = match n {
        Some(e) => score_of(&ask(format!("https://myanimelist.net/anime/{}", e["myanimelist"])).await?)?,
        None => String::new(),
    };
    let _ = std::fs::write(&path, &value);
    Some(value).filter(|v| !v.is_empty()).map(|value| Score { source: "mal".into(), value })
}
/// The number in the page of an anime; `None` if it has none yet.
fn score_of(page: &str) -> Option<String> {
    let at = page.find("score-label")?;
    let v = page[at..].split_once('>')?.1.split_once('<')?.0.trim();
    v.parse::<f32>().ok().filter(|v| *v > 0. && *v <= 10.).map(|_| v.to_string())
}
/// Everything there is for a title, in a fixed order.
pub async fn all(ty: &str, id: &str, anime: bool) -> Vec<Score> {
    let (mut v, m) = futures::join!(fetch(ty, id), async { if anime { mal(ty, id).await } else { None } });
    if let Some(m) = m { v.retain(|s| s.source != "mal"); v.push(m); }
    v.sort_by_key(Score::turn);
    v
}

pub static API_KEY: LazyLock<Mutex<String>> = LazyLock::new(Default::default);
static CACHE: LazyLock<Mutex<HashMap<String, Vec<Score>>>> = LazyLock::new(Default::default);

fn get_cached(id: &str) -> Option<Vec<Score>> {
    CACHE.lock().unwrap().get(id).cloned()
}

async fn fetch(ty: &str, id: &str) -> Vec<Score> {
    let key = API_KEY.lock().unwrap().trim().to_string();
    if key.is_empty() || !id.starts_with("tt") { return vec![]; }
    if let Some(v) = get_cached(id) { return v; }

    let path = DATA.join("http").join(format!("mdblist2_{}", hash(id)));
    if age(&path).is_some_and(|a| a < Duration::from_secs(7 * 86400))
        && let Ok(t) = std::fs::read_to_string(&path)
        && let Ok(v) = serde_json::from_str::<Vec<Score>>(&t)
    {
        CACHE.lock().unwrap().insert(id.to_string(), v.clone());
        return v;
    }

    let media = if ty == "movie" { "movie" } else { "show" };
    let url = format!("https://api.mdblist.com/imdb/{media}/{id}?apikey={key}");
    let Ok(r) = HTTP.get(&url).timeout(Duration::from_secs(8)).send().await else { return vec![] };
    if !r.status().is_success() { return vec![]; }
    let Ok(t) = r.text().await else { return vec![] };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return vec![] };

    let mut out = vec![];
    if let Some(arr) = v.get("ratings").and_then(|x| x.as_array()) {
        for r in arr {
            let src = r.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let val = r.get("value").and_then(|x| x.as_f64()).or_else(|| r.get("score").and_then(|x| x.as_f64()));
            let Some(val) = val.filter(|v| *v > 0.) else { continue };
            let (source, text) = match src {
                "imdb" => (src, format!("{val:.1}")),
                "tomatoes" | "tomatoesaudience" | "trakt" => (src, format!("{}%", val.round() as u32)),
                "myanimelist" => ("mal", format!("{val:.1}")),
                "metacritic" => (src, format!("{}", val.round() as u32)),
                "letterboxd" => (src, format!("{val:.1}")),
                _ => continue,
            };
            out.push(Score { source: source.into(), value: text });
        }
    }
    if !out.is_empty() {
        let _ = std::fs::write(&path, serde_json::to_vec(&out).unwrap_or_default());
    }
    let mut cache = CACHE.lock().unwrap();
    if cache.len() > 300 { cache.clear(); }
    cache.insert(id.to_string(), out.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_of_my_anime_list_gives_its_score() {
        assert_eq!(score_of(r#"<div class="score-label score-9">9.24</div>"#).as_deref(), Some("9.24"));
        assert_eq!(score_of(r#"<div class="score-label score-na">N/A</div>"#), None);
        let s = |source: &str, value: &str| Score { source: source.into(), value: value.into() };
        assert!(s("tomatoes", "83%").mark() == logos::TOMATO && s("tomatoes", "41%").mark() == logos::SPLAT && s("mal", "9.24").turn() < s("imdb", "8.9").turn());
    }
}
