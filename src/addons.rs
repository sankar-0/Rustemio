//! Community add-ons directory powered by stremio-addons.net API v0.
use crate::{app::{App, Field, Job}, env::HTTP};
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant}};
use stremio_core::{
    runtime::msg::{Action, ActionCtx},
    types::addon::{Descriptor, Manifest},
};

const API: &str = "https://stremio-addons.net/api/v0";

#[derive(Clone, Debug)]
pub struct Cat {
    pub name: String,
    pub slug: String,
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub name: String,
    pub manifest_url: String,
    pub configure_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub uuid: String,
    pub url: String,
    pub manifest_url: String,
    pub configure_url: Option<String>,
    pub id: String,
    pub name: String,
    pub desc: String,
    pub logo: Option<String>,
    pub version: String,
    pub types: Vec<String>,
    pub configurable: bool,
    pub config_req: bool,
    pub stars: u32,
    pub rising: u32,
    pub categories: Vec<String>,
    pub instances: Vec<Instance>,
}

pub struct Store {
    pub cats: Vec<Cat>,
    pub items: Vec<Entry>,
    pub rising_map: HashMap<String, u32>,
    pub rising_loaded: bool,
    pub cats_loaded: bool,
    /// 0 = top rated (stars), 1 = rising (24h), 2 = recently added (createdAt).
    pub sort: u8,
    pub cat: String,
    pub page: u32,
    pub has_more: bool,
    pub loading: bool,
    pub error: bool,
    pub loaded: bool,
    pub seq: u64,
    pub search_at: Option<Instant>,
    pub expanded: Option<String>,
    pub installing: HashSet<String>,
}

impl Default for Store {
    fn default() -> Self {
        let cats = [
            ("anime", "anime"), ("asian drama", "asian+drama"), ("bollywood", "bollywood"),
            ("debrid support", "debrid+support"), ("http streams", "http+streams"), ("live tv", "live+tv"),
            ("metadata", "metadata"), ("misc", "misc"), ("movies", "movies"), ("music", "music"),
            ("radios", "radios"), ("subtitles", "subtitles"), ("torrents", "torrents"),
            ("tracking", "tracking"), ("tv shows", "tv+shows"), ("usenet", "usenet"),
        ]
        .into_iter()
        .map(|(name, slug)| Cat { name: name.into(), slug: slug.into() })
        .collect();
        Store {
            cats,
            items: vec![],
            rising_map: HashMap::new(),
            rising_loaded: false,
            cats_loaded: false,
            sort: 0,
            cat: String::new(),
            page: 1,
            has_more: false,
            loading: false,
            error: false,
            loaded: false,
            seq: 0,
            search_at: None,
            expanded: None,
            installing: HashSet::new(),
        }
    }
}

pub fn format_stars(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        let left = s.len() - i;
        if i > 0 && left % 3 == 0 { out.push(','); }
        out.push(c);
    }
    out
}

fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn is_adult(v: &serde_json::Value, id: &str, name: &str, desc: &str, cats: &[String]) -> bool {
    if v.get("nsfw").and_then(|x| x.as_bool()).unwrap_or(false) { return true; }
    if v.get("manifest").and_then(|m| m.get("behaviorHints")).and_then(|b| b.get("adult")).and_then(|x| x.as_bool()).unwrap_or(false) { return true; }
    if cats.iter().any(|c| matches!(c.to_lowercase().as_str(), "nsfw" | "adult" | "porn" | "xxx" | "hentai" | "erotic")) { return true; }
    let hay = format!("{id} {name} {desc}").to_lowercase();
    ["porn", "pornhub", "xvideos", "xnxx", "hentai", "chaturbate", "onlyfans", "nsfw", "xxx", "erotica", "adult content", "adult videos", "18+"].iter().any(|k| hay.contains(k))
}

pub fn parse_entry(v: &serde_json::Value) -> Option<Entry> {
    let manifest = v.get("manifest")?;
    let manifest_url = v.get("manifestUrl")?.as_str()?.trim().to_string();
    if manifest_url.is_empty() { return None; }
    let id = manifest.get("id")?.as_str()?.to_string();
    let name = manifest.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() { return None; }
    let desc = manifest.get("description").and_then(|x| x.as_str()).unwrap_or("").replace('\r', "").trim().to_string();
    let categories: Vec<String> = v.get("categories").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(Into::into)).collect()).unwrap_or_default();
    if is_adult(v, &id, &name, &desc, &categories) { return None; }
    let uuid = v.get("uuid").and_then(|x| x.as_str()).unwrap_or(&id).to_string();
    let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let configure_url = v.get("configureUrl").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(Into::into);
    let logo = manifest.get("logo").and_then(|x| x.as_str()).filter(|s| s.starts_with("http")).map(Into::into);
    let version = manifest.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let types = manifest.get("types").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(Into::into)).collect()).unwrap_or_default();
    let bh = manifest.get("behaviorHints");
    let configurable = bh.and_then(|b| b.get("configurable")).and_then(|x| x.as_bool()).unwrap_or(false) || configure_url.is_some();
    let config_req = bh.and_then(|b| b.get("configurationRequired")).and_then(|x| x.as_bool()).unwrap_or(false);
    let stars = v.get("stars").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let rising = v.get("recentStars").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let instances = v.get("instances").and_then(|x| x.as_array()).map(|a| {
        a.iter().filter_map(|inst| {
            let mu = inst.get("manifestUrl")?.as_str()?.trim().to_string();
            let iname = inst.get("manifest").and_then(|m| m.get("name")).and_then(|n| n.as_str())
                .or_else(|| inst.get("slug").and_then(|s| s.as_str()))
                .unwrap_or("Instance").to_string();
            let cu = inst.get("configureUrl").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(Into::into);
            Some(Instance { name: iname, manifest_url: mu, configure_url: cu })
        }).collect()
    }).unwrap_or_default();
    Some(Entry { uuid, url, manifest_url, configure_url, id, name, desc, logo, version, types, configurable, config_req, stars, rising, categories, instances })
}

pub async fn fetch_cats() -> Vec<Cat> {
    let Ok(r) = HTTP.get(format!("{API}/categories")).timeout(Duration::from_secs(10)).send().await else { return vec![] };
    let Ok(t) = r.text().await else { return vec![] };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return vec![] };
    v.get("categories").and_then(|x| x.as_array()).map(|a| {
        a.iter().filter_map(|c| {
            let name = c.get("name")?.as_str()?.to_string();
            let slug = c.get("slug")?.as_str()?.to_string();
            (slug != "nsfw").then_some(Cat { name, slug })
        }).collect()
    }).unwrap_or_default()
}

pub async fn fetch_rising_map() -> HashMap<String, u32> {
    let Ok(r) = HTTP.get(format!("{API}/rising?limit=100&nsfw=exclude")).timeout(Duration::from_secs(10)).send().await else { return HashMap::new() };
    let Ok(t) = r.text().await else { return HashMap::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return HashMap::new() };
    let mut out = HashMap::new();
    if let Some(a) = v.get("addons").and_then(|x| x.as_array()) {
        for item in a {
            if item.get("nsfw").and_then(|x| x.as_bool()).unwrap_or(false) { continue; }
            if let (Some(u), Some(n)) = (item.get("uuid").and_then(|x| x.as_str()), item.get("recentStars").and_then(|x| x.as_u64())) && n > 0 {
                out.insert(u.to_string(), n as u32);
            }
        }
    }
    out
}

pub async fn fetch_page(sort: u8, cat: String, search: String, page: u32) -> Result<(Vec<Entry>, bool), String> {
    let url = if sort == 1 {
        let mut u = format!("{API}/rising?limit=100&nsfw=exclude");
        if !cat.is_empty() { u.push_str(&format!("&category={cat}")); }
        u
    } else {
        let sb = if sort == 2 { "createdAt" } else { "stars" };
        let mut u = format!("{API}/addons?sort_by={sb}&order=desc&limit=50&page={page}&nsfw=exclude");
        if !cat.is_empty() { u.push_str(&format!("&category={cat}")); }
        let q = search.trim();
        if !q.is_empty() { u.push_str(&format!("&search={}", enc(q))); }
        u
    };
    let r = HTTP.get(&url).timeout(Duration::from_secs(12)).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())); }
    let t = r.text().await.map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
    let mut list: Vec<Entry> = v.get("addons").and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(parse_entry).collect())
        .unwrap_or_default();
    if sort == 1 {
        let q = search.trim().to_lowercase();
        if !q.is_empty() {
            list.retain(|e| {
                e.name.to_lowercase().contains(&q)
                    || e.desc.to_lowercase().contains(&q)
                    || e.id.to_lowercase().contains(&q)
                    || e.categories.iter().any(|c| c.to_lowercase().contains(&q))
            });
        }
        return Ok((list, false));
    }
    let more = v.get("pagination").and_then(|p| p.get("hasNextPage")).and_then(|x| x.as_bool()).unwrap_or(false);
    Ok((list, more))
}

pub async fn fetch_descriptor(manifest_url: String) -> Result<Descriptor, String> {
    let norm = manifest_url.trim().replace("stremio://", "https://");
    let u = url::Url::parse(&norm).map_err(|e| e.to_string())?;
    let r = HTTP.get(u.as_str()).timeout(Duration::from_secs(12)).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())); }
    let t = r.text().await.map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_str(&t).map_err(|e| e.to_string())?;
    Ok(Descriptor { manifest, transport_url: u, flags: Default::default() })
}

impl App {
    pub fn addons_refresh(&mut self) {
        self.addons.page = 1;
        self.addons.items.clear();
        self.addons.has_more = false;
        self.addons.error = false;
        self.scroll_by("Addons", -1e9);
        if !self.addons.cats_loaded {
            self.addons.cats_loaded = true;
            self.spawn(async move {
                let cats = fetch_cats().await;
                Box::new(move |a: &mut App| {
                    if !cats.is_empty() { a.addons.cats = cats; }
                }) as Job
            });
        }
        if !self.addons.rising_loaded {
            self.addons.rising_loaded = true;
            self.spawn(async move {
                let map = fetch_rising_map().await;
                Box::new(move |a: &mut App| {
                    if map.is_empty() { return; }
                    for e in &mut a.addons.items {
                        if e.rising == 0 && let Some(&n) = map.get(&e.uuid) { e.rising = n; }
                    }
                    a.addons.rising_map = map;
                }) as Job
            });
        }
        self.addons_load_page(1);
    }

    pub fn addons_more(&mut self) {
        if self.addons.loading || !self.addons.has_more { return; }
        let next = self.addons.page + 1;
        self.addons.page = next;
        self.addons_load_page(next);
    }

    fn addons_load_page(&mut self, page: u32) {
        self.addons.seq += 1;
        let seq = self.addons.seq;
        self.addons.loading = true;
        self.addons.error = false;
        let sort = self.addons.sort;
        let cat = self.addons.cat.clone();
        let search = self.texts.get(&Field::AddonSearch).cloned().unwrap_or_default();
        self.spawn(async move {
            let res = fetch_page(sort, cat, search, page).await;
            Box::new(move |a: &mut App| {
                if a.addons.seq != seq { return; }
                a.addons.loading = false;
                a.addons.loaded = true;
                match res {
                    Ok((mut list, more)) => {
                        for e in &mut list {
                            if e.rising == 0 && let Some(&n) = a.addons.rising_map.get(&e.uuid) { e.rising = n; }
                        }
                        if page == 1 {
                            a.addons.items = list;
                        } else {
                            let seen: HashSet<String> = a.addons.items.iter().map(|e| e.uuid.clone()).collect();
                            for e in list {
                                if !seen.contains(&e.uuid) { a.addons.items.push(e); }
                            }
                        }
                        a.addons.has_more = more;
                    }
                    Err(_) => {
                        if page == 1 { a.addons.error = true; }
                        a.addons.has_more = false;
                    }
                }
            }) as Job
        });
    }

    pub fn install_addon_direct(&mut self, manifest_url: String, configure_url: Option<String>, config_req: bool) {
        if config_req {
            let u = configure_url.unwrap_or_else(|| manifest_url.replace("manifest.json", "configure"));
            crate::open_url(&u);
            self.say("هذه الإضافة تحتاج إعدادًا من موقعها أولًا");
            return;
        }
        if !self.addons.installing.insert(manifest_url.clone()) { return; }
        let key_url = manifest_url.clone();
        self.spawn(async move {
            let res = fetch_descriptor(manifest_url).await;
            Box::new(move |a: &mut App| {
                a.addons.installing.remove(&key_url);
                match res {
                    Ok(d) => a.core.send(Action::Ctx(ActionCtx::InstallAddon(d))),
                    Err(_) => a.ask_addon(&key_url),
                }
            }) as Job
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_api_response() {
        let j = serde_json::json!({
            "uuid": "d9f143e8-d49b-4c3e-bfe8-5e57f7a8ee03",
            "url": "https://stremio-addons.net/addons/torrentio",
            "manifestUrl": "https://torrentio.strem.fun/manifest.json",
            "configureUrl": "https://torrentio.strem.fun/configure",
            "stars": 2632,
            "recentStars": 6,
            "nsfw": false,
            "categories": [{ "name": "torrents", "slug": "torrents" }],
            "manifest": {
                "id": "com.stremio.torrentio.addon",
                "name": "Torrentio",
                "version": "0.0.15",
                "description": "Provides torrent streams",
                "logo": "https://torrentio.strem.fun/images/logo_v1.png",
                "types": ["movie", "series"],
                "behaviorHints": { "configurable": true, "configurationRequired": false }
            },
            "instances": [{
                "slug": "torrentio-alt",
                "manifestUrl": "https://alt.example/manifest.json",
                "manifest": { "name": "Torrentio Alt" }
            }]
        });
        let e = parse_entry(&j).unwrap();
        assert_eq!(e.name, "Torrentio");
        assert_eq!(e.stars, 2632);
        assert_eq!(e.rising, 6);
        assert!(e.configurable && !e.config_req);
        assert_eq!(e.categories, vec!["torrents"]);
        assert_eq!(e.instances.len(), 1);
        assert_eq!(format_stars(2632), "2,632");
        assert_eq!(format_stars(548), "548");
        assert_eq!(format_stars(1000000), "1,000,000");

        let mut adult = j.clone();
        adult["nsfw"] = serde_json::json!(true);
        assert!(parse_entry(&adult).is_none());
    }
}
