//! Finds titles by name in either language, spelling mistakes included, or by a description of the story.
use crate::{ar, env::cached_get};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, io::Read, sync::{LazyLock, atomic::{AtomicU64, Ordering::Relaxed}}, time::Duration};

/// Well-known titles, most translated first: kind, IMDb number, year, Wikipedias, Wikidata number, English, Arabic names.
static TITLES: LazyLock<String> = LazyLock::new(|| {
    let mut s = String::new();
    let _ = flate2::read::GzDecoder::new(&include_bytes!("../assets/titles.tsv.gz")[..]).read_to_string(&mut s);
    s
});
struct Line<'a> { film: bool, tt: &'a str, year: &'a str, langs: f32, q: &'a str, en: &'a str, ar: &'a str }
fn lines() -> impl Iterator<Item = Line<'static>> {
    TITLES.lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some(Line { film: f.next()? == "m", tt: f.next()?, year: f.next()?, langs: f.next()?.parse().ok()?, q: f.next()?, en: f.next()?, ar: f.next()? })
    })
}

#[derive(Clone, Default, Debug)]
pub struct Hit { pub ty: &'static str, pub id: String, pub name: String, pub year: String, pub poster: Option<String>, pub score: f32 }
impl Line<'_> {
    fn hit(&self, score: f32) -> Hit {
        let name = if self.en.is_empty() { self.ar.split('|').next().unwrap_or("") } else { self.en };
        Hit { ty: if self.film { "movie" } else { "series" }, id: format!("tt{}", self.tt), name: name.into(), year: self.year.into(), poster: None, score }
    }
}

/// Letters and digits only, one form for letters people swap, no leading "the".
pub fn squash(s: &str) -> Vec<char> {
    let v: Vec<char> = s.to_lowercase().chars().filter(|c| c.is_alphanumeric() && !matches!(c, '\u{64b}'..='\u{652}' | '\u{640}')).map(|c| match c {
        'أ' | 'إ' | 'آ' => 'ا', 'ة' => 'ه', 'ى' | 'ئ' => 'ي', 'ؤ' => 'و', 'گ' | 'غ' => 'ق', 'چ' => 'ج', 'ڤ' => 'ف', 'پ' => 'ب',
        'é' | 'è' | 'ê' | 'ë' => 'e', 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a', 'í' | 'ï' | 'î' => 'i', 'ó' | 'ö' | 'ô' | 'ø' => 'o', 'ú' | 'ü' | 'û' => 'u', 'ñ' => 'n', 'ç' => 'c',
        c => c }).collect();
    if v.len() > 5 && v.starts_with(&['t', 'h', 'e']) { v[3..].to_vec() } else { v }
}
/// How well `t` answers `q`, 0 to 1. Swapped neighbours count as one mistake; `t` may go on after what was typed.
pub fn alike(q: &[char], t: &[char]) -> f32 {
    let (n, m) = (q.len(), t.len());
    if n == 0 || m == 0 { return 0. }
    if q == t { return 1. }
    if t.starts_with(q) { return if n < 3 { 0.5 } else { 0.95 - 0.12 * (1. - n as f32 / m as f32) } }
    let allow = match n { 0..=3 => 0, 4..=6 => 1, 7..=10 => 2, 11..=16 => 3, n => n / 5 };
    if allow == 0 || m + allow < n { return 0. }
    let m = m.min(n + allow + 1);
    let (mut before, mut prev, mut row) = (vec![0; m + 1], (0..=m).collect::<Vec<usize>>(), vec![0; m + 1]);
    for i in 1..=n {
        row[0] = i;
        for j in 1..=m {
            row[j] = (prev[j] + 1).min(row[j - 1] + 1).min(prev[j - 1] + (q[i - 1] != t[j - 1]) as usize);
            if i > 1 && j > 1 && q[i - 1] == t[j - 2] && q[i - 2] == t[j - 1] { row[j] = row[j].min(before[j - 2] + 1); }
        }
        if *row.iter().min().unwrap() > allow { return 0. }
        (before, prev, row) = (prev, row, before);
    }
    let whole = if t.len() == m { prev[m] } else { usize::MAX };
    let part = *prev.iter().min().unwrap();
    let grade = |d: usize, off: f32| if d > allow { 0. } else { 1. - d as f32 / n as f32 - off };
    grade(whole, 0.).max(if n > 4 { grade(part, 0.08) } else { 0. })
}
/// Better known titles win ties.
fn fame(langs: f32) -> f32 { langs.max(1.).ln() * 0.03 }

pub fn known(q: &str) -> Vec<Hit> {
    let k = squash(q);
    if k.len() < 2 { return vec![] }
    let arabic = crate::gfx::is_arabic(q);
    let mut v: Vec<Hit> = lines().filter_map(|l| {
        let s = if arabic { l.ar.split('|').map(|a| alike(&k, &squash(a))).fold(0., f32::max) } else { alike(&k, &squash(l.en)) };
        (s > 0.6).then(|| l.hit(s + fame(l.langs)))
    }).collect();
    v.sort_by(|a, b| b.score.total_cmp(&a.score));
    v.truncate(14);
    v
}

fn enc(s: &str) -> String { url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20") }
async fn json(u: String) -> Option<Value> { serde_json::from_str(&cached_get(u).await.ok()?).ok() }

/// IMDb's own suggestions, which see through most misspellings of English names.
async fn imdb(q: &str) -> Vec<Hit> {
    let Some(v) = json(format!("https://v3.sg.media-imdb.com/suggestion/x/{}.json", enc(&q.to_lowercase()))).await else { return vec![] };
    let (k, long) = (squash(q), q.split_whitespace().count() > 3);
    v["d"].as_array().into_iter().flatten().filter_map(|x| {
        let ty = match x["qid"].as_str()? { "movie" | "tvMovie" => "movie", "tvSeries" | "tvMiniSeries" => "series", _ => return None };
        let (id, name) = (x["id"].as_str()?, x["l"].as_str()?);
        Some((ty, id.to_string(), name.to_string(), x["y"].as_i64().map(|y| y.to_string()).unwrap_or_default(), x["i"]["imageUrl"].as_str().map(|u| u.replace("._V1_.jpg", "._V1_UX300_.jpg"))))
    }).enumerate().filter_map(|(i, (ty, id, name, year, poster))| {
        let s = alike(&k, &squash(&name));
        if s == 0. && (long || i > 3) { return None }
        Some(Hit { ty, id, name, year, poster, score: s.max(0.3) + 0.12 * (1. - i as f32 / 8.) })
    }).collect()
}
async fn tmdb(q: &str) -> Vec<Hit> {
    let path = format!("tmdb.search/search={}", enc(q));
    let (m, s) = futures::join!(ar::catalog("movie", &path), ar::catalog("series", &path));
    let k = squash(q);
    let one = |ty: &'static str, v: Vec<(String, String, ar::Ar)>| v.into_iter().take(8).enumerate().map(|(i, (_, id, a))| Hit {
        ty, id, score: alike(&k, &squash(&a.name)).max(0.55) + 0.12 * (1. - i as f32 / 8.), name: a.name, year: a.year, poster: Some(a.poster).filter(|p| !p.is_empty()),
    }).collect::<Vec<_>>();
    let mut all = one("movie", m);
    all.extend(one("series", s));
    // Everything else speaks IMDb ids.
    futures::future::join_all(all.into_iter().map(|mut h| async move { if h.id.starts_with("tmdb:") { h.id = ar::resolve(h.ty, &h.id).await?; } Some(h) })).await.into_iter().flatten().collect()
}
pub async fn english(q: &str) -> Option<String> {
    let v = json(format!("https://translate.googleapis.com/translate_a/single?client=gtx&sl=ar&tl=en&dt=t&q={}", enc(q))).await?;
    Some(v[0].as_array()?.iter().filter_map(|p| p[0].as_str()).collect::<String>()).filter(|s| !s.trim().is_empty())
}
fn merge(lists: Vec<Vec<Hit>>) -> Vec<Hit> {
    let mut out: Vec<Hit> = vec![];
    for h in lists.into_iter().flatten() {
        match out.iter_mut().find(|o| o.id == h.id) {
            Some(o) => { o.score = o.score.max(h.score) + 0.05; if h.poster.is_some() { o.poster = h.poster; } }
            None => out.push(h),
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(24);
    out
}
/// Matches by name: the built-in list joined with what is on the net.
pub async fn by_name(q: &str, local: Vec<Hit>) -> Vec<Hit> {
    if !crate::gfx::is_arabic(q) { return merge(vec![local, imdb(q).await]) }
    let found = merge(vec![local, tmdb(q).await]);
    if found.first().is_some_and(|h| h.score > 0.8) || q.split_whitespace().count() > 4 { return found }
    // An English name spelled in Arabic letters.
    match english(q).await { Some(e) => { let more = imdb(&e).await; merge(vec![found, known(&e), more]) } None => found }
}

// ------------------------------------------------------------ by story

const FILLER: &str = " a an the who that which and or of in on at for with to is are was were be his her their he she they it as by from about series show movie film tv after into has have had him them its but when while where then this gets starts whose someone \
    في من على عن الى إلى و او أو هو هي كان كانت اللي الذي التي مع ثم انه أنه ان أن هذا هذه وهو وهي مسلسل فيلم فلم قصة قصته واحد لما بعد كل ما لا "; // ar
fn words(q: &str) -> Vec<String> {
    q.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !FILLER.contains(&format!(" {w} "))).map(String::from).collect()
}
pub fn is_story(q: &str) -> bool { q.split_whitespace().count() > 3 && words(q).len() > 2 }

/// (title, Wikidata number) of the articles that fit best.
async fn wiki(lang: &str, q: String) -> Option<Vec<(String, String)>> {
    let v = json(format!("https://{lang}.wikipedia.org/w/api.php?action=query&generator=search&gsrlimit=20&prop=pageprops&ppprop=wikibase_item&format=json&formatversion=2&gsrsearch={}", enc(&q))).await?;
    let mut v: Vec<_> = v["query"]["pages"].as_array().into_iter().flatten().map(|p| (p["index"].as_i64().unwrap_or(99), p["title"].as_str().unwrap_or("").to_string(), p["pageprops"]["wikibase_item"].as_str().unwrap_or("").trim_start_matches('Q').to_string())).collect();
    v.sort();
    Some(v.into_iter().map(|x| (x.1, x.2)).collect())
}
/// "List of X episodes", "X season 2" and the like lead to X.
fn plain(t: &str) -> &str {
    let t = t.split(" (").next().unwrap_or(t);
    let t = ["List of ", "قائمة حلقات مسلسل ", "قائمة حلقات ", "مسلسل "].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t); // ar
    let t = [" characters", " episodes"].iter().find_map(|p| t.strip_suffix(p)).unwrap_or(t);
    t.split(" season ").next().unwrap_or(t)
}
fn rank(lists: &[Vec<(String, String)>]) -> Vec<Hit> {
    let (mut ids, mut names): (HashMap<&str, Vec<(usize, f32)>>, HashMap<&str, Vec<(usize, f32)>>) = Default::default();
    for (n, l) in lists.iter().enumerate() {
        for (i, (title, q)) in l.iter().enumerate() {
            let s = 1. / (5. + i as f32);
            if !q.is_empty() { ids.entry(q).or_default().push((n, s)); }
            // An article of its own is known by its number; only pages about a part of a work go by name.
            let p = plain(title);
            if p != title.split(" (").next().unwrap_or(title) { names.entry(p).or_default().push((n, s)); }
        }
    }
    let mut taken = HashSet::new();
    let mut out: Vec<Hit> = lines().filter_map(|l| {
        // A bare name belongs to the best known title that carries it.
        let named = std::iter::once(l.en).chain(l.ar.split('|')).filter(|n| !n.is_empty()).filter_map(|n| names.get(n).filter(|_| taken.insert(n)));
        let mut best = vec![0f32; lists.len()];
        for (n, s) in ids.get(l.q).into_iter().chain(named).flatten() { best[*n] = best[*n].max(*s); }
        let s: f32 = best.iter().sum();
        (s > 0.).then(|| l.hit(s * l.langs.max(2.).ln()))
    }).collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(16);
    out
}
static TURN: AtomicU64 = AtomicU64::new(0);
pub fn next_turn() -> u64 { TURN.fetch_add(1, Relaxed) + 1 }
/// Titles whose Wikipedia article tells this story. `None`: could not ask. Waits first, so half-typed text is not sent.
pub async fn by_story(q: &str, turn: u64) -> Option<Vec<Hit>> {
    tokio::time::sleep(Duration::from_millis(900)).await;
    if TURN.load(Relaxed) != turn { return Some(vec![]) }
    let arabic = crate::gfx::is_arabic(q);
    let en = if arabic { english(q).await.unwrap_or_default() } else { q.to_string() };
    let (w, e) = (words(q), words(&en));
    let works = "hastemplate:\"Infobox television|Infobox film\"";
    let mut ask: Vec<(&str, String)> = vec![];
    if arabic { ask.push(("ar", w.join(" "))); ask.push(("ar", format!("(مسلسل OR فيلم) ({})", w.join(" OR ")))); } // ar
    if !e.is_empty() { ask.push(("en", format!("{works} {}", e.join(" ")))); ask.push(("en", format!("{works} ({})", e.join(" OR ")))); }
    let got: Vec<_> = futures::future::join_all(ask.into_iter().map(|(l, q)| wiki(l, q))).await.into_iter().flatten().collect();
    if got.is_empty() { return None }
    tokio::task::spawn_blocking(move || rank(&got)).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first(q: &str) -> String { let v = known(q); v.first().map(|h| h.name.clone()).unwrap_or_default() }
    #[test]
    fn story_ranking() {
        let l = |v: &[(&str, &str)]| v.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect::<Vec<_>>();
        // An Egyptian film that shares its name with a famous one must not borrow its rank.
        let v = rank(&[l(&[("منحنى الشخصية", "99999999"), ("العار (فلم مصري)", "99999998")]), l(&[("Física o Química", "1066211"), ("Breaking Bad", "1079")]), l(&[("Breaking Bad season 2", "")])]);
        assert_eq!(v[0].name, "Breaking Bad");
        assert!(v.iter().all(|h| h.name != "Shame"));
    }
    #[test]
    fn names_with_mistakes() {
        for (q, want) in [("thementalist", "The Mentalist"), ("the mentlist", "The Mentalist"), ("the mentlsit", "The Mentalist"), ("breking bda", "Breaking Bad"), ("gaem of thornes", "Game of Thrones"), ("dexter", "Dexter"),
            ("صراع العروس", "Game of Thrones"), ("قيم اوف ثرونز", "Game of Thrones"), ("بريكنق باد", "Breaking Bad"), ("دكستر", "Dexter"), ("ذا منتلست", "The Mentalist"), ("الوسيط الرحي", "The Mentalist"), ("الوسيط الروحى", "The Mentalist"), ("titanik", "Titanic")] { assert_eq!(first(q), want, "{q}"); }
        assert!(known("xqzwv kkjh").is_empty());
        assert!(is_story("محلل دم يعمل مع الشرطة ويقتل المجرمين") && !is_story("the lord of the rings"));
    }
}
