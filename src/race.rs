//! Several sources are tried at once; whichever delivers real data first gets played.
use crate::{app::*, index, env::{AppEnv, HTTP, RT, wake}, player::*};
use std::{collections::VecDeque, sync::{Arc, Mutex, atomic::{AtomicU8, AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};
use stremio_core::{runtime::Env, types::{addon::{AggrRequest, ResourcePath, ResourceResponse}, resource::{Stream, StreamSource}}};
use futures::StreamExt;

const RUN: u8 = 0;
const READY: u8 = 1;
const DEAD: u8 = 2;
const HEAD: u64 = 1 << 20;

struct Lane { src: Src, state: Arc<AtomicU8>, task: Option<tokio::task::AbortHandle>, ready_at: Option<Instant>, hot: bool, guest: bool, began: Option<Instant>,
    /// Bytes a second it came in with, 0 while unknown.
    speed: Arc<AtomicU64>,
    /// Width and height the file itself gives, in the upper and lower half; 0 while unknown.
    size: Arc<AtomicU64> }
pub struct Race { pub video: String, at: Instant, last: Instant, lanes: Vec<Lane>,
    /// Second the film stands at, for sources that are to take over in the middle.
    secs: Option<f64>, heated: bool, sized: usize }

/// Place in the list, the highest first: what stands ready, by the speed it came in with; what already sends something
/// (`coming`) or was watched last, so that it lies on the disk; then links and the rest by how
/// many share them; last what was tried in vain.
fn swift(state: Option<u8>, speed: u64, link: bool, seeds: u32, coming: bool) -> (u8, u64) {
    match state { Some(READY) => (4, speed), Some(DEAD) => (0, seeds as u64), _ if coming => (3, seeds as u64), _ if link => (2, 0), _ => (1, seeds as u64) }
}
/// Torrent the video engine reads from, and whether it is being watched rather than prepared.
static USE: Mutex<(String, bool)> = Mutex::new((String::new(), false));
/// The server goes on to fetch the whole film once any part was asked for. Told a limit, it stops there and only keeps the peers.
async fn pace(base: &str, hash: &str, full: bool) {
    let body = serde_json::json!({ "torrent": { "infoHash": hash }, "guessFileIdx": false, "growler": { "flood": 0, "pulse": if full { 78_643_200 } else { 1000 } } }).to_string();
    let _ = HTTP.post(format!("{}/{hash}/create", base.trim_end_matches('/'))).header("content-type", "application/json").body(body).timeout(Duration::from_secs(5)).send().await;
}
/// Leaves the line to others. A torrent in use is left alone, unless `even_ready` and it is only prepared.
async fn hold(base: &str, hash: &str, even_ready: bool) {
    { let u = USE.lock().unwrap(); if u.0 == hash && (u.1 || !even_ready) { return } }
    // One that is gone by now would be brought back to life.
    let Ok(r) = HTTP.get(format!("{}/stats.json", base.trim_end_matches('/'))).timeout(Duration::from_secs(3)).send().await else { return };
    if !r.text().await.is_ok_and(|t| t.contains(hash)) { return }
    pace(base, hash, false).await;
    // Started to play in the meantime.
    if *USE.lock().unwrap() == (hash.to_string(), true) { pace(base, hash, true).await; }
}
/// Server and torrent an address belongs to.
fn parts(url: &str) -> Option<(String, String)> {
    let u = url::Url::parse(url).ok().filter(|u| u.host_str() == Some("127.0.0.1"))?;
    let hash = u.path_segments()?.next().filter(|h| h.len() == 40)?.to_string();
    Some((format!("http://127.0.0.1:{}", u.port()?), hash))
}
async fn speed_of(base: &str, hash: &str) -> u64 {
    let Ok(r) = HTTP.get(format!("{base}/{hash}/stats.json")).timeout(Duration::from_secs(2)).send().await else { return 0 };
    r.bytes().await.ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|j| j["downloadSpeed"].as_f64()).unwrap_or(0.) as u64
}

pub fn hash_of(s: &Stream) -> Option<String> { match &s.source { StreamSource::Torrent { info_hash, .. } => Some(info_hash.iter().map(|b| format!("{b:02x}")).collect()), _ => None } }
/// Address of a torrent's video on the streaming server, spelled the way stremio-core spells it.
pub fn torrent_url(base: &str, s: &Stream) -> Option<String> {
    let StreamSource::Torrent { file_idx, announce, file_must_include, .. } = &s.source else { return None };
    let mut u = url::Url::parse(base).ok()?;
    u.set_path(&format!("{}/{}", hash_of(s)?, file_idx.map_or("-1".to_string(), |i| i.to_string())));
    if !announce.is_empty() || !file_must_include.is_empty() { u.query_pairs_mut().extend_pairs(announce.iter().map(|t| ("tr", t))).extend_pairs(file_must_include.iter().map(|f| ("f", f))); }
    Some(u.to_string())
}
/// Where and what to post so that the server starts looking for peers.
fn create_req(base: &str, s: &Stream) -> Option<(String, String)> {
    let StreamSource::Torrent { announce, .. } = &s.source else { return None };
    let hash = hash_of(s)?;
    let sources: Vec<String> = announce.iter().map(|a| if a.starts_with("tracker:") || a.starts_with("dht:") { a.clone() } else { format!("tracker:{a}") }).collect();
    let body = serde_json::json!({ "torrent": { "infoHash": hash }, "peerSearch": { "sources": sources, "min": 40, "max": 150 }, "guessFileIdx": false, "growler": { "flood": 0, "pulse": 78_643_200 } }).to_string();
    Some((format!("{}/{hash}/create", base.trim_end_matches('/')), body))
}
/// Asks how fast a torrent comes in, for the source being opened.
pub fn ask_flow(base: String, hash: String, tx: std::sync::mpsc::Sender<Job>) {
    RT.spawn(async move {
        let url = format!("{}/{hash}/stats.json", base.trim_end_matches('/'));
        let Ok(r) = HTTP.get(url).timeout(Duration::from_secs(2)).send().await else { return };
        let j: serde_json::Value = r.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let Some(f) = j["downloadSpeed"].as_f64() else { return };
        let peers = j["peers"].as_u64().unwrap_or(0);
        let _ = tx.send(Box::new(move |a: &mut App| if let Some(p) = &mut a.pl && p.current().as_ref() == Some(&hash) { eprintln!("flow {:.0} KB/s", f / 1e3); p.flow = Some(f); p.peers = peers; }));
        wake();
    });
}
async fn grab(url: &str, from: u64, to: u64) -> Option<reqwest::Response> {
    HTTP.get(url).header("range", format!("bytes={from}-{to}")).timeout(Duration::from_secs(40)).send().await.ok().filter(|r| r.status().is_success())
}
/// Has the server collect these bytes; they are read and dropped.
async fn pull(url: &str, from: u64, to: u64) { if let Some(mut r) = grab(url, from, to).await { while let Ok(Some(_)) = r.chunk().await {} } }
/// The player reads the head, the index, then the place to resume from. Collecting all of it at the same time keeps
/// it from waiting for each in turn.
async fn ahead(url: String, head: Vec<u8>, total: u64, secs: f64) {
    let (front, far) = index::wanted(&head, total);
    let t = Instant::now();
    if front > HEAD || !far.is_empty() { eprintln!("needs: start {} KB, then {:?} of {} KB", front >> 10, far.iter().map(|x| (x.0 >> 10, (x.1 - x.0) >> 10)).collect::<Vec<_>>(), total >> 10); }
    let front = async { if front > HEAD { pull(&url, HEAD, front - 1).await } };
    let far = futures::future::join_all(far.into_iter().map(|(a, b)| pull(&url, a, b)));
    let start = async {
        if secs < 3. { return }
        let Some(i) = index::index_at(&head).filter(|i| *i < total) else { return };
        let Some(mut r) = grab(&url, i, (i + 12 * HEAD).min(total - 1)).await else { return };
        let mut idx = vec![];
        while let Ok(Some(b)) = r.chunk().await {
            idx.extend_from_slice(&b);
            if index::index_len(&idx).is_some_and(|n| idx.len() >= n) { break }
        }
        drop(r);
        if let Some(p) = index::seek(&head, &idx, secs) { pull(&url, p, (p + 3 * HEAD / 2).min(total - 1)).await; }
    };
    futures::join!(front, far, start);
    if t.elapsed().as_millis() > 100 { eprintln!("the rest came after {} ms", t.elapsed().as_millis()); }
}
/// Tells `done` whether the source delivers, then goes on collecting. All of it ends with the task it runs in.
async fn probe(url: String, create: Option<(String, String)>, secs: f64, speed: Arc<AtomicU64>, size: Arc<AtomicU64>, done: impl FnOnce(bool)) {
    if let Some((to, body)) = create { let _ = HTTP.post(to).header("content-type", "application/json").body(body).timeout(Duration::from_secs(40)).send().await; }
    let Some(mut r) = grab(&url, 0, HEAD - 1).await else { return done(false) };
    let total: u64 = r.headers().get("content-range").and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse().ok()).unwrap_or(0);
    // What most files keep at their very end is needed before the first picture too: no need to find that out first.
    let _tail = (total >= 8 * HEAD).then(|| { let u = url.clone(); Tied(tokio::spawn(async move { pull(&u, total - HEAD / 4, total - 1).await })) });
    let mut head = vec![];
    while head.len() < 16 << 10 && let Ok(Some(b)) = r.chunk().await { head.extend_from_slice(&b); }
    let (first, start) = (head.clone(), head.clone());
    let front = async {
        // Enough for the first picture; the rest of it follows below.
        while (head.len() as u64) < HEAD / 2 && let Ok(Some(b)) = r.chunk().await { head.extend_from_slice(&b); }
        if let Some((w, h)) = index::picture(&head) { size.store((w as u64) << 32 | h as u64, Relaxed); }
        head.len() >= 100_000
    };
    let mut rest = std::pin::pin!(async { if total >= 8 * HEAD && first.len() >= 16 << 10 { ahead(url.clone(), first, total, secs).await } });
    let mut front = std::pin::pin!(front);
    let mut over = false;
    let ok = match futures::future::select(front.as_mut(), rest.as_mut()).await {
        futures::future::Either::Left((ok, _)) => ok,
        futures::future::Either::Right(_) => { over = true; front.await }
    };
    if !ok { return done(false) }
    // Ready means that the first picture can be shown, not just that something arrived.
    // Not for long, though: the player may well manage with less.
    if !over { over = tokio::time::timeout(Duration::from_millis(2500), &mut rest).await.is_ok(); }
    if let Some((b, h)) = parts(&url) { speed.store(speed_of(&b, &h).await, Relaxed); }
    done(true);
    futures::join!(pull(&url, HEAD / 2, HEAD - 1), async { if !over { rest.await } });
    // An index at the end of the file was collected just now.
    if size.load(Relaxed) == 0 && let Some(i) = index::index_at(&start).filter(|i| *i > HEAD && *i < total) && let Some(mut r) = grab(&url, i, (i + HEAD / 2).min(total - 1)).await {
        let mut b = vec![];
        while let Ok(Some(x)) = r.chunk().await { b.extend_from_slice(&x); }
        if let Some((w, h)) = index::picture(&b) { size.store((w as u64) << 32 | h as u64, Relaxed); wake(); }
    }
    if let Some((b, h)) = parts(&url) { speed.store(speed_of(&b, &h).await.max(speed.load(Relaxed)), Relaxed); }
}

/// Has the server let go of a torrent.
fn forget(base: &Option<String>, hash: Option<String>) {
    let (Some(h), Some(b)) = (hash, base.clone()) else { return };
    RT.spawn(async move { let _ = HTTP.get(format!("{}/{h}/remove", b.trim_end_matches('/'))).timeout(Duration::from_secs(5)).send().await; });
}

/// Waits for a task and ends it when dropped.
struct Tied(tokio::task::JoinHandle<()>);
impl Drop for Tied { fn drop(&mut self) { self.0.abort(); } }

/// A title near the pointer: its best sources are connected, but nothing of them is fetched.
pub struct Greet { id: String, at: Instant, hashes: Vec<String>, reqs: Vec<(String, String)> }

/// A title that is being fetched before anybody opened it.
pub struct Warm { id: String, hash: Option<String>, task: Option<tokio::task::AbortHandle> }

impl App {
    /// Starts on the best source of a title from the home page: a film, or the episode that comes next.
    pub fn warm_title(&mut self, ty: &str, id: &str) {
        if !self.quick() || self.pl.is_some() || id.starts_with("tmdb:") || self.warms.iter().any(|w| w.id == id) { return }
        let video = self.cont.iter().find(|c| c.id == id).and_then(|c| c.video.clone()).or_else(|| (ty == "movie").then(|| id.to_string()));
        let Some(video) = video else { return };
        let _ = self.server.ensure(self.cfg.torrent);
        self.warms.push(Warm { id: id.into(), hash: None, task: None });
        if self.warms.len() > 3 { let w = self.warms.remove(0); self.warm_end(w); }
        let secs = { let c = self.core.read(); c.ctx.library.items.get(id).filter(|l| ty == "movie" || l.state.video_id.as_deref() == Some(&video)).map_or(0., |l| l.state.time_offset as f64 / 1000. - 3.) };
        let asks: Vec<_> = { let c = self.core.read(); AggrRequest::AllOfResource(ResourcePath::without_extra("stream", ty, &video)).plan(&c.ctx.profile.addons).into_iter().map(|(_, q)| AppEnv::addon_transport(&q.base).resource(&q.path)).collect() };
        let id = id.to_string();
        let ty = ty.to_string();
        let tx = self.tx.clone();
        RT.spawn(async move {
            let mut pending: futures::stream::FuturesUnordered<_> = asks.into_iter().map(|f| tokio::time::timeout(Duration::from_secs(5), f)).collect();
            let mut all = vec![];
            while let Some(result) = pending.next().await {
                if let Ok(Ok(ResourceResponse::Streams { streams })) = result {
                    all.extend(streams);
                    let (ty, id, v) = (ty.clone(), id.clone(), all.clone());
                    let _ = tx.send(Box::new(move |a: &mut App| a.warm_got(ty, id, v, if secs > 2. { secs } else { 0. }, 0)) as Job);
                    wake();
                }
            }
        });
    }
    fn warm_got(&mut self, ty: String, id: String, v: Vec<Stream>, secs: f64, turn: u8) {
        if self.pl.is_some() || !self.warms.iter().any(|w| w.id == id) { return }
        if self.warms.iter().any(|w| w.id == id && w.task.is_some()) { return; }
        let Some(base) = self.server.url() else {
            if turn < 20 { self.spawn(async move { tokio::time::sleep(Duration::from_millis(250)).await; Box::new(move |a: &mut App| a.warm_got(ty, id, v, secs, turn + 1)) as Job }); }
            return;
        };
        let last = self.played.get(&id).and_then(|l| l.hash.clone());
        let wq = self.want_quality_for(&ty, &id);
        let rank = |s: &Stream| score(s, wq).0 + if last.is_some() && hash_of(s) == last { 250. } else { 0. };
        let Some(mut s) = v.into_iter().filter(|s| hash_of(s).is_some() && self.auto_resolution(&ty, &id, crate::app::lines_of(s)))
            .max_by(|a, b| rank(a).total_cmp(&rank(b))) else { return };
        add_trackers(&mut s);
        let (Some(req), Some(u)) = (create_req(&base, &s), torrent_url(&base, &s)) else { return };
        eprintln!("warming {id}");
        let task = RT.spawn(probe(u, Some(req), secs, Default::default(), Default::default(), |_| {})).abort_handle();
        if let Some(w) = self.warms.iter_mut().find(|w| w.id == id) { (w.hash, w.task) = (hash_of(&s), Some(task)); }
    }
    /// Connects to the sources of the titles nearest to the pointer: one of them is what will be opened.
    pub fn greet_tick(&mut self) {
        // Nobody is there any more: the connections are given back.
        if !self.greets.is_empty() && (self.moved.elapsed().as_secs() > 90 || !self.cfg.greet) { for g in std::mem::take(&mut self.greets) { self.greet_end(g, None); } }
        if !self.cfg.greet || !self.quick() || self.pl.is_some() || !self.active || self.moved.elapsed().as_secs() > 5 || self.greet_at.elapsed().as_millis() < 180 || self.t0.elapsed().as_millis() < 1500 { return }
        let Some(base) = self.server.url() else { return };
        self.greet_at = Instant::now();
        let (mx, my) = self.mouse;
        let mut near = self.on_screen.clone();
        // Without a pointer in the window the first ones count.
        if mx >= 0. { near.sort_by(|a, b| (a.2 - mx).hypot(a.3 - my).total_cmp(&(b.2 - mx).hypot(b.3 - my))); }
        // Few enough for any router: every one of them means a crowd of connections.
        near.truncate(if self.page == Page::Details { 1 } else { 5 });
        // The server lets go of one that nobody asked about for a minute.
        if let Some(g) = self.greets.iter_mut().find(|g| g.at.elapsed().as_secs() > 40 && near.iter().any(|n| n.1 == g.id)) {
            g.at = Instant::now();
            for (to, body) in g.reqs.clone() { RT.spawn(async move { let _ = HTTP.post(to).header("content-type", "application/json").body(body).timeout(Duration::from_secs(40)).send().await; }); }
        }
        if self.greets.len() > 5 && let Some(i) = (0..self.greets.len()).filter(|i| near.iter().all(|n| n.1 != self.greets[*i].id)).min_by_key(|i| self.greets[*i].at) { let g = self.greets.remove(i); self.greet_end(g, None); }
        // The nearer it is, the more of its sources.
        let Some((i, (ty, id, ..))) = near.into_iter().enumerate().find(|(_, n)| self.greets.iter().all(|g| g.id != n.1)) else { return };
        let many = if i < 2 { 2 } else { 1 };
        if self.greets.len() > 6 { return }
        let video = if ty == "movie" { id.clone() } else { self.core.read().ctx.library.items.get(&id).and_then(|l| l.state.video_id.clone()).unwrap_or_else(|| format!("{id}:1:1")) };
        let asks: Vec<_> = { let c = self.core.read(); AggrRequest::AllOfResource(ResourcePath::without_extra("stream", &ty, &video)).plan(&c.ctx.profile.addons).into_iter().map(|(_, q)| AppEnv::addon_transport(&q.base).resource(&q.path)).collect() };
        self.greets.push(Greet { id: id.clone(), at: Instant::now(), hashes: vec![], reqs: vec![] });
        self.spawn(async move {
            let got = futures::future::join_all(asks.into_iter().map(|f| tokio::time::timeout(Duration::from_secs(5), f))).await;
            let v: Vec<Stream> = got.into_iter().filter_map(|r| match r { Ok(Ok(ResourceResponse::Streams { streams })) => Some(streams), _ => None }).flatten().collect();
            Box::new(move |a: &mut App| a.greet_got(ty, id, v, base, many)) as Job
        });
    }
    fn greet_got(&mut self, ty: String, id: String, v: Vec<Stream>, base: String, many: usize) {
        if self.pl.is_some() || !self.greets.iter().any(|g| g.id == id) { return }
        let last = self.played.get(&id).and_then(|l| l.hash.clone());
        let q = self.want_quality_for(&ty, &id);
        let want = if self.cfg.src_lang { self.core.read().ctx.profile.settings.audio_language.clone().unwrap_or_default() } else { String::new() };
        let mut v: Vec<(f32, Stream)> = v.into_iter().filter(|s| matches!(s.source, StreamSource::Torrent { .. }) && self.auto_resolution(&ty, &id, crate::app::lines_of(s))).map(|s| (score(&s, q).0 - if self.cfg.no_thin { 45. * crate::about::squeezed(&s, if ty == "movie" { 110. } else { 30. }).min(3.) } else { 0. } + 150. * crate::about::tongue(&s, &want, "") as f32 + if last.is_some() && hash_of(&s) == last { 250. } else { 0. }, s)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (mut hashes, mut reqs) = (vec![], vec![]);
        for (_, mut s) in v {
            let Some(h) = hash_of(&s) else { continue };
            if hashes.contains(&h) { continue }
            add_trackers(&mut s);
            let Some((to, body)) = create_req(&base, &s) else { continue };
            // A few are enough to begin with; the rest come once it is opened.
            let body = body.replacen('{', if many > 1 { "{\"connections\":45," } else { "{\"connections\":20," }, 1);
            hashes.push(h);
            reqs.push((to, body));
            if hashes.len() == many { break }
        }
        for (to, body) in reqs.clone() { RT.spawn(async move { let _ = HTTP.post(to).header("content-type", "application/json").body(body).timeout(Duration::from_secs(40)).send().await; }); }
        if let Some(g) = self.greets.iter_mut().find(|g| g.id == id) { (g.hashes, g.reqs) = (hashes, reqs); }
    }
    fn greet_end(&self, g: Greet, keep: Option<&String>) {
        for h in g.hashes {
            let used = keep == Some(&h) || self.last_hash.as_ref() == Some(&h) || self.greeted(&h) || self.warms.iter().any(|w| w.hash.as_ref() == Some(&h)) || self.race.as_ref().is_some_and(|r| r.lanes.iter().any(|l| hash_of(&l.src.stream).as_ref() == Some(&h)));
            if !used { forget(&self.server.url(), Some(h)); }
        }
    }
    fn greeted(&self, h: &String) -> bool { self.greets.iter().any(|g| g.hashes.contains(h)) }
    fn warm_end(&self, w: Warm) {
        if let Some(t) = w.task { t.abort(); }
        let used = w.hash.is_some() && (self.last_hash == w.hash || self.race.as_ref().is_some_and(|r| r.lanes.iter().any(|l| hash_of(&l.src.stream) == w.hash)) || self.warms.iter().any(|x| x.hash == w.hash));
        if !used { forget(&self.server.url(), w.hash); }
    }
    /// Something plays now: the others make room.
    pub fn warm_stop(&mut self, s: &Stream) {
        let h = hash_of(s);
        for g in std::mem::take(&mut self.greets) { self.greet_end(g, h.as_ref()); }
        for w in std::mem::take(&mut self.warms) { if w.hash.is_none() || w.hash != h { self.warm_end(w); } }
    }
    /// Sources worth trying, best first: mostly the wanted quality, with a few others in case none of those answers.
    pub fn lineup(&self) -> Vec<Src> {
        // Never above the quality asked for while there is anything else, and another language only when there is little choice.
        let q = self.wished();
        let all: Vec<&Src> = self.det.srcs.iter().filter(|s| s.playable && self.auto_resolution(&self.det.ty, &self.det.id, s.res)).collect();
        let low = all.iter().any(|s| s.res <= q);
        let some = all.iter().filter(|s| s.tongue >= 0 && s.res <= q).count() >= 3;
        let good = all.iter().filter(|s| !s.thin && s.tongue >= 0 && s.res == q).count() >= 3;
        let (want, other): (Vec<&Src>, Vec<&Src>) = all.into_iter().filter(|s| (!good || !s.thin) && (!low || s.res <= q) && (!some || s.tongue >= 0)).partition(|s| s.res == q);
        let n = want.len().min(12 - other.len().min(3));
        let mut v: Vec<Src> = want[..n].iter().chain(other.iter().take(12 - n)).map(|s| (*s).clone()).collect();
        // Usually another quality is picked than the one set: three of those lead, and the best of the others stay in.
        let q = self.wished();
        if q != self.want_quality() { for s in v.iter_mut().filter(|s| s.res == q).take(3) { s.score += 1000.; } }
        v.sort_by(|a, b| b.score.total_cmp(&a.score));
        v
    }
    /// The quality the user looks at: the one the list is narrowed to, or the one from the settings.
    fn wished(&self) -> u32 {
        let there = |q: &u32| *q > 1 && self.det.srcs.iter().any(|s| s.playable && s.res == *q);
        let wq = self.want_quality();
        if self.cfg.ask_src { [self.src_q, self.cfg.picked].into_iter().find(there).unwrap_or(wq) } else { wq }
    }
    /// The list was narrowed to another quality: its best few are connected right away.
    pub fn race_look(&mut self) {
        if self.pl.is_some() || self.race.as_ref().is_none_or(|r| Some(&r.video) != self.det.video.as_ref()) { return }
        let q = self.wished();
        let mut v: Vec<Src> = self.det.srcs.iter().filter(|s| s.playable && s.res == q && needs_server(&s.stream)).take(8).cloned().collect();
        // Those of the other qualities whose turn has not come make room.
        if let Some(r) = &mut self.race { r.lanes.retain(|l| l.task.is_some() || l.src.res == q); }
        let later = v.split_off(v.len().min(4));
        self.race_heat(v, false);
        for s in later { self.race_add(s); }
    }
    /// Puts these in the race ahead of any limit; `again` also has those that ran before start over.
    fn race_heat(&mut self, v: Vec<Src>, again: bool) {
        let Some(r) = &mut self.race else { return };
        for mut s in v {
            add_trackers(&mut s.stream);
            let h = hash_of(&s.stream);
            match r.lanes.iter_mut().find(|l| hash_of(&l.src.stream) == h) {
                Some(l) => { l.hot = true; if again || (l.task.is_none() && l.ready_at.is_none()) { if let Some(t) = l.task.take() { t.abort(); } (l.state, l.ready_at) = (Arc::new(AtomicU8::new(RUN)), None); } }
                None => r.lanes.push(Lane { src: s, state: Arc::new(AtomicU8::new(RUN)), task: None, began: None, ready_at: None, hot: true, guest: false, speed: Default::default(), size: Default::default() }),
            }
        }
    }
    /// As good as the quality asked for, or nothing on offer is.
    pub fn fits(&self, s: &Src) -> bool {
        let q = self.want_quality();
        self.auto_resolution(&self.det.ty, &self.det.id, s.res)
            && (s.res == q || !self.det.srcs.iter().any(|x| x.playable && x.res == q))
    }
    /// Connects the following episode while this one is ending.
    /// Collects what a torrent needs before its first picture at `secs`: start, index and that place, all at the same time.
    pub fn race_warm(&self, s: &Stream, secs: f64) {
        let mut s = s.clone();
        add_trackers(&mut s);
        let (StreamSource::Torrent { .. }, Some(b)) = (&s.source, self.server.url()) else { return };
        let (Some((to, body)), Some(u)) = (create_req(&b, &s), torrent_url(&b, &s)) else { return };
        RT.spawn(probe(u, Some((to, body)), secs, Default::default(), Default::default(), |_| {}));
    }
    /// Second at which `video` will resume.
    pub fn resume_secs(&self, video: &str) -> f64 {
        if let Some(t) = self.party_from(video) { return t }
        let at = if self.det.ty == "movie" || self.det.resume.as_deref() == Some(video) { self.det.offset as f64 / 1000. - 3. } else { 0. };
        if at > 2. { at } else { 0. }
    }
    pub fn race_for(&mut self, video: &str, q: impl IntoIterator<Item = Src>) {
        if self.race.as_ref().is_some_and(|r| r.video == video) { return }
        let q: Vec<Src> = q.into_iter().collect();
        // Episodes often share one torrent: its peers stay connected across the change.
        // What was being collected of the other episode ends, though, or it would hold up this one.
        self.race_stop(q.iter().filter_map(|s| hash_of(&s.stream)).collect(), false);
        let now = Instant::now();
        self.race = Some(Race { video: video.into(), at: now, last: now, lanes: vec![], secs: None, heated: false, sized: 0 });
        for s in q { self.race_add(s); }
        self.race_tick();
    }
    fn race_add(&mut self, mut s: Src) {
        let Some(r) = &mut self.race else { return };
        if matches!(s.stream.source, StreamSource::External { .. }) { return }
        add_trackers(&mut s.stream);
        if r.lanes.len() < 20 && !r.lanes.iter().any(|l| l.src.stream.source == s.stream.source) {
            // Latecomers take the place their score gives them. The first link stays first: the player is opening it.
            let i = if needs_server(&s.stream) { r.lanes.iter().enumerate().position(|(i, l)| l.src.score < s.score && (i > 0 || needs_server(&l.src.stream))).unwrap_or(r.lanes.len()) } else { r.lanes.len() };
            r.lanes.insert(i, Lane { src: s, state: Arc::new(AtomicU8::new(RUN)), task: None, began: None, ready_at: None, hot: false, guest: false, speed: Default::default(), size: Default::default() });
        }
    }
    /// This source already delivers.
    pub fn race_ready(&self, s: &Src) -> bool {
        let Some(h) = hash_of(&s.stream) else { return false };
        self.race.as_ref().is_some_and(|r| Some(&r.video) == self.det.video.as_ref() && r.lanes.iter().any(|l| l.state.load(Relaxed) == READY && hash_of(&l.src.stream).as_ref() == Some(&h)))
    }
    /// How fast this source came in when it was tried, bytes a second.
    pub fn race_speed(&self, s: &Src) -> Option<u64> {
        let h = hash_of(&s.stream)?;
        self.race.as_ref()?.lanes.iter().find(|l| hash_of(&l.src.stream).as_ref() == Some(&h)).map(|l| l.speed.load(Relaxed)).filter(|n| *n > 0)
    }
    /// The rows on the screen are connected from the top down, a few at a time: any of them may be clicked next.
    pub fn race_seen(&mut self, v: Vec<Src>) {
        if !self.cfg.ask_src || !self.quick() || self.pl.is_some() { return }
        let Some(r) = self.race.as_ref().filter(|r| Some(&r.video) == self.det.video.as_ref()) else { return };
        let on = r.lanes.iter().filter(|l| l.state.load(Relaxed) == RUN && (l.task.is_some() || l.hot)).count();
        // Silent ones do not hold up the rest for long.
        if on >= 7 || on >= 3 && r.last.elapsed().as_millis() < 1100 { return }
        let next = v.into_iter().filter(|s| s.playable && needs_server(&s.stream)).find(|s| { let h = hash_of(&s.stream); !r.lanes.iter().any(|l| (l.task.is_some() || l.hot) && hash_of(&l.src.stream) == h) });
        if let Some(s) = next { self.race_heat(vec![s], false); self.dirty = true; }
    }
    /// Being connected right now.
    pub fn race_busy(&self, s: &Src) -> bool {
        let h = hash_of(&s.stream);
        h.is_some() && self.race.as_ref().is_some_and(|r| Some(&r.video) == self.det.video.as_ref() && r.lanes.iter().any(|l| l.task.is_some() && l.state.load(Relaxed) == RUN && hash_of(&l.src.stream) == h))
    }
    /// Width and height of the picture, once its file was looked into.
    pub fn race_size(&self, s: &Src) -> Option<(u32, u32)> {
        let h = hash_of(&s.stream)?;
        let r = self.race.as_ref().filter(|r| Some(&r.video) == self.det.video.as_ref())?;
        r.lanes.iter().find(|l| hash_of(&l.src.stream).as_ref() == Some(&h)).map(|l| l.size.load(Relaxed)).filter(|n| *n > 0).map(|n| ((n >> 32) as u32, n as u32))
    }
    /// Sources from the fastest to the slowest. The row under the pointer stays where it is, or a click would hit another.
    pub fn by_speed(&mut self, mut v: Vec<Src>, only: u32) -> Vec<Src> {
        let sig = (self.det.video.clone().unwrap_or_default(), v.len(), only);
        if let Some(s) = &self.sorted && s.1 == sig && s.0.elapsed().as_millis() < 400 { return s.2.clone() }
        let last = self.played.get(&self.det.id).and_then(|l| l.hash.clone());
        let lanes: Vec<(Option<String>, u8, u64, bool)> = self.race.iter().filter(|r| Some(&r.video) == self.det.video.as_ref()).flat_map(|r| &r.lanes)
            .map(|l| (hash_of(&l.src.stream), l.state.load(Relaxed), l.speed.load(Relaxed), l.size.load(Relaxed) > 0)).collect();
        v.sort_by_cached_key(|s| {
            let h = hash_of(&s.stream);
            let l = lanes.iter().find(|l| h.is_some() && l.0 == h);
            std::cmp::Reverse((s.playable, swift(l.map(|l| l.1), l.map_or(0, |l| l.2), !needs_server(&s.stream), crate::about::about(&s.stream).seeds.unwrap_or(0), l.is_some_and(|l| l.3) || h.is_some() && h == last)))
        });
        if let Some((i, o)) = &self.src_over && let Some(at) = v.iter().position(|s| s.stream.source == *o) { let s = v.remove(at); v.insert((*i).min(v.len()), s); }
        self.sorted = Some((Instant::now(), sig, v.clone()));
        v
    }
    /// The pointer rests on this source in the list: it is connected right away, so that a click finds it ready.
    pub fn race_hover(&mut self, s: &Src) {
        let Some(h) = hash_of(&s.stream) else { return };
        if self.src_rest.as_ref().is_none_or(|r| r.0 != h) { self.src_rest = Some((h, Instant::now())); return }
        if self.src_rest.as_ref().is_some_and(|r| r.1.elapsed().as_millis() < 150) { self.animating = true; return }
        let Some(r) = self.race.as_mut().filter(|r| Some(&r.video) == self.det.video.as_ref() && self.cfg.ask_src) else { return self.warm_source(s, true) };
        if let Some(l) = r.lanes.iter_mut().find(|l| hash_of(&l.src.stream).as_ref() == Some(&h)) { l.hot = true; return }
        // One the pointer has moved on from no longer takes a share of the line.
        let base = self.server.url();
        r.lanes.retain(|l| {
            if !l.guest || l.state.load(Relaxed) != RUN { return true }
            if let Some(t) = &l.task { t.abort(); forget(&base, hash_of(&l.src.stream)); }
            false
        });
        if r.lanes.len() > 20 { return }
        let mut s = s.clone();
        add_trackers(&mut s.stream);
        r.lanes.push(Lane { src: s, state: Arc::new(AtomicU8::new(RUN)), task: None, began: None, ready_at: None, hot: true, guest: true, speed: Default::default(), size: Default::default() });
    }
    /// The server ended by itself: a new one is started, and whatever was being fetched is asked for again at once.
    pub fn tick_server(&mut self) {
        if !self.server.crashed() { return }
        // One that ends over and over is left to the usual retries.
        if self.revived.is_some_and(|t| t.elapsed().as_secs() < 5) { return }
        self.revived = Some(Instant::now());
        self.server.stop();
        if let Err(e) = self.server.ensure(self.cfg.torrent) { eprintln!("{e}"); return }
        crate::env::note("the server ended by itself and was started again");
        if let Some(r) = &mut self.race { for l in r.lanes.iter_mut().filter(|l| needs_server(&l.src.stream)) {
            if let Some(t) = l.task.take() { t.abort(); }
            (l.state, l.ready_at) = (Arc::new(AtomicU8::new(RUN)), None);
        } }
        self.reopen();
    }
    pub fn race_tick(&mut self) {
        // The user picks: the likeliest few are kept connected, and whatever the pointer rests on.
        let few = self.cfg.ask_src && !self.keeps();
        let q = self.wished();
        let Some(r) = &self.race else { return };
        // Sources of slower addons join late.
        // While one is opened by hand or already plays, only those called for join.
        let calm = self.pl.as_ref().is_some_and(|p| p.visible || p.by_hand());
        if !calm && self.det.video.as_ref() == Some(&r.video) && r.lanes.len() < 14 {
            for s in self.lineup() { self.race_add(s); }
        }
        let video = self.race.as_ref().unwrap().video.clone();
        let secs = self.race.as_ref().and_then(|r| r.secs).unwrap_or_else(|| self.resume_secs(&video));
        if self.race.as_ref().unwrap().lanes.iter().any(|l| l.task.is_none() && needs_server(&l.src.stream)) { let _ = self.server.ensure(self.cfg.torrent); }
        let base = self.server.url();
        // The list shows who is ready.
        if self.show_src && self.race.as_ref().is_some_and(|r| r.lanes.iter().any(|l| l.ready_at.is_none() && l.state.load(Relaxed) == READY)) { self.dirty = true; self.sorted = None; }
        let Some(r) = &mut self.race else { return };
        let sized = r.lanes.iter().filter(|l| l.size.load(Relaxed) > 0).count();
        if sized != r.sized { r.sized = sized; self.dirty = true; }
        // A direct link is opened by the player at once; the rest wait to see whether it works.
        let direct = r.lanes.first().is_some_and(|l| !needs_server(&l.src.stream));
        let late = r.at.elapsed().as_secs_f32() > 2.5 || r.lanes.first().is_some_and(|l| l.state.load(Relaxed) == DEAD);
        if direct && !late { return }
        for i in 0..r.lanes.len() {
            // One that has sent nothing for a while no longer keeps others from being tried.
            let busy = |l: &Lane| l.task.is_some() && l.state.load(Relaxed) == RUN && (l.size.load(Relaxed) > 0 || l.began.is_none_or(|t| t.elapsed().as_millis() < 2000));
            let running = r.lanes.iter().filter(|l| busy(l)).count();
            let l = &mut r.lanes[i];
            if l.task.is_some() {
                if l.ready_at.is_none() && l.state.load(Relaxed) == READY { l.ready_at = Some(Instant::now()); eprintln!("race: source {} ({}p) ready after {} ms", i + 1, l.src.res, r.at.elapsed().as_millis()); }
                continue;
            }
            // Four swarms at once; more join only while those stay silent.
            // A better one that joined late does not wait behind those already running.
            let best = !few && r.lanes[i].src.tongue >= 0 && r.lanes[i].src.res == q && running < 7 && r.lanes.iter().filter(|l| l.task.is_some() && l.state.load(Relaxed) == RUN && l.src.res == q && l.src.tongue >= r.lanes[i].src.tongue).count() < 3;
            if !r.lanes[i].hot && (calm || !best) && (calm || few && r.lanes.iter().filter(|l| l.task.is_some() && (l.src.res == q) == (r.lanes[i].src.res == q)).count() >= if r.lanes[i].src.res == q { 4 } else { 1 } || running >= 4 && r.last.elapsed().as_secs_f32() < 0.7 || running >= 6 || r.lanes.iter().filter(|l| l.task.is_some()).count() >= 8) { continue }
            let l = &mut r.lanes[i];
            let (url, create) = match &l.src.stream.source {
                StreamSource::Torrent { .. } => {
                    let Some(b) = &base else { continue };
                    let Some(u) = torrent_url(b, &l.src.stream) else { l.state.store(DEAD, Relaxed); continue };
                    (u, create_req(b, &l.src.stream))
                }
                // Links are opened by the player itself. Another one is touched only once the first is late: opening it can use up an account's quota.
                StreamSource::Url { url } if !needs_server(&l.src.stream) => { if few || (i == 0 && direct) || !late { continue } (url.to_string(), None) }
                _ => continue,
            };
            r.last = Instant::now();
            l.began = Some(r.last);
            let state = l.state.clone();
            l.task = Some(RT.spawn(probe(url, create, secs, l.speed.clone(), l.size.clone(), move |ok| { state.store(if ok { READY } else { DEAD }, Relaxed); wake(); })).abort_handle());
        }
    }
    /// The best source that already delivers. A better ranked one gets `grace` ms to catch up.
    pub fn race_winner(&self, video: &str, grace: u128) -> Option<(Src, VecDeque<Src>)> {
        let r = self.race.as_ref().filter(|r| r.video == video)?;
        let first = r.lanes.iter().filter_map(|l| l.ready_at).min()?;
        // A file may turn out larger than its name says.
        let wq = self.want_quality();
        let most = match wq { 2160.. => u32::MAX, 1440 => 2700, 1080 => 2100, 720 => 1400, _ => 1000 };
        let eligible = |l: &Lane| self.auto_resolution(&self.det.ty, &self.det.id, l.src.res);
        let fine = |l: &Lane| eligible(l) && ((l.size.load(Relaxed) >> 32) as u32) < most && (l.src.res <= wq || l.hot);
        let more = r.at.elapsed().as_millis() < 8000 && r.lanes.iter().any(|l| fine(l) && l.state.load(Relaxed) == RUN && needs_server(&l.src.stream));
        let i = r.lanes.iter().position(|l| l.ready_at.is_some() && fine(l)).or_else(|| if more { None } else { r.lanes.iter().position(|l| l.ready_at.is_some() && eligible(l)) })?;
        // Whoever had this long and is still silent is not worth more waiting.
        let grace = if grace < 1000 && r.at.elapsed().as_millis() > 2500 { 0 } else { grace };
        // 4K takes longer to come in; without this a 1080p source would win every time. The same goes for the language.
        // After a moment only those that already send something are worth it, or one that nobody shares would hold up everything.
        let (want, cur, at) = (wq, &r.lanes[i].src, r.at.elapsed().as_millis());
        let higher = want >= 2160 && cur.res < want;
        let near = |l: &Lane| at < 1800 || higher && at < 5000 && l.size.load(Relaxed) > 0;
        if r.lanes[..i].iter().any(|l| (cur.tongue < 0 && l.src.tongue >= 0 || higher && l.src.res == want && l.src.tongue >= cur.tongue) && l.task.is_some() && l.state.load(Relaxed) == RUN && near(l)) { return None }
        // Add-ons that have not answered may still bring one.
        if self.det.pending > 0 && self.det.video.as_deref() == Some(video) && (higher && at < 2200 || self.cfg.src_lang && cur.tongue < 0 && at < 1200) { return None }
        // Ready, in the quality and the language asked for: a better one could only have more people.
        let grace = if grace < 1000 && cur.res == want && cur.tongue >= 0 { grace.min(100) } else { grace };
        let better_running = r.lanes[..i].iter().any(|l| l.task.is_some() && l.state.load(Relaxed) == RUN);
        if better_running && first.elapsed().as_millis() < grace { return None }
        let mut rest: Vec<&Lane> = r.lanes.iter().enumerate().filter(|(j, l)| *j != i && eligible(l) && l.state.load(Relaxed) != DEAD).map(|x| x.1).collect();
        rest.sort_by_key(|l| l.ready_at.is_none());
        Some((r.lanes[i].src.clone(), rest.into_iter().map(|l| l.src.clone()).collect()))
    }
    /// Another source than `cur` already delivers, whatever its rank.
    pub fn race_other(&self, video: &str, cur: Option<&StreamSource>) -> bool {
        self.race.as_ref().is_some_and(|r| r.video == video && r.lanes.iter().any(|l| l.ready_at.is_some() && Some(&l.src.stream.source) != cur))
    }
    /// The player gave up on this source.
    pub fn race_drop(&mut self, s: &Stream) {
        if let Some(l) = self.race.as_mut().and_then(|r| r.lanes.iter_mut().find(|l| l.src.stream.source == s.source)) { l.state.store(DEAD, Relaxed); l.ready_at = None; }
    }
    pub fn racing(&self, video: &str) -> bool { self.race.as_ref().is_some_and(|r| r.video == video) }
    /// Nothing left to wait for.
    pub fn race_lost(&self, video: &str) -> bool {
        self.race.as_ref().filter(|r| r.video == video).is_none_or(|r| r.lanes.iter().all(|l| l.state.load(Relaxed) == DEAD) || r.at.elapsed().as_secs() > 45)
    }
    /// One was chosen. The others stop fetching but stay connected, ready to take over.
    /// Up to three of quality `spare` go on trying until there is a picture.
    pub fn race_park(&mut self, keep: Option<&Stream>, spare: Option<u32>) {
        let (mut left, mut ready) = (3, 5);
        let (keep, base) = (keep.and_then(hash_of), self.server.url());
        let Some(r) = &mut self.race else { return };
        r.lanes.retain_mut(|l| {
            l.hot = false;
            let h = hash_of(&l.src.stream);
            if l.task.is_none() || (h.is_some() && h == keep) { return true }
            // A handful of prepared ones is plenty beside a film that plays.
            if l.state.load(Relaxed) == READY && ready > 0 { ready -= 1; return true }
            // One that already sends something may be needed in a moment.
            if spare.is_some() && l.size.load(Relaxed) > 0 { return true }
            if spare == Some(l.src.res) && left > 0 { left -= 1; return true }
            if let Some(t) = l.task.take() { t.abort(); }
            forget(&base, h);
            false
        });
    }
    /// Tells the server which torrent matters now; the one before falls silent.
    pub fn in_use(&self, s: Option<&Stream>, playing: bool) {
        let h = s.and_then(hash_of).unwrap_or_default();
        let old = std::mem::replace(&mut *USE.lock().unwrap(), (h.clone(), playing));
        let Some(b) = self.server.url() else { return };
        RT.spawn(async move {
            if !old.0.is_empty() && old.0 != h { hold(&b, &old.0, true).await; }
            if h.is_empty() || !playing { return }
            pace(&b, &h, true).await;
        });
    }
    /// The first picture is prepared, and a little more: enough until the click.
    pub fn in_reserve(&self, s: &Stream) {
        let (Some(h), Some(b)) = (hash_of(s), self.server.url()) else { return };
        RT.spawn(async move { tokio::time::sleep(Duration::from_secs(3)).await; hold(&b, &h, true).await; });
    }
    /// A source that keeps the user waiting is replaced by one of the same quality that does better.
    pub fn tick_rescue(&mut self) {
        if !self.cfg.swap { return }
        let Some(p) = self.pl.as_ref().filter(|p| !p.chosen) else { return };
        let (Some(cur), Some(want)) = (p.source().filter(|c| needs_server(&c.stream)).cloned(), p.want.clone()) else { return };
        if self.det.video.as_ref() != Some(&want) || self.swaps.as_ref().is_some_and(|s| s.0 == want && s.1 >= 2) { return }
        let Some(wait) = p.waiting() else { if let Some(r) = &mut self.race && r.secs.is_some() && p.visible { (r.secs, r.heated) = (None, false); } return };
        // One that just won the race stands ready: it gets a moment to show its picture.
        if !p.visible && !p.by_hand() && p.since.elapsed().as_millis() < 600 { return }
        // The server has no figures for a torrent nobody has answered for yet.
        let still = !p.visible && match p.flow { Some(f) => f < 150e3, None => wait > 700 };
        let (mid, known, flow, time) = (p.visible, p.length_known(), p.flow.unwrap_or(0.), p.place());
        if wait < if mid { 1500 } else { 250 } { return }
        if self.race.as_ref().is_none_or(|r| r.video != want) {
            self.race_end(None);
            let now = Instant::now();
            self.race = Some(Race { video: want.clone(), at: now, last: now, lanes: vec![], secs: None, heated: false, sized: 0 });
        }
        let ch = hash_of(&cur.stream);
        if !std::mem::replace(&mut self.race.as_mut().unwrap().heated, true) {
            if mid { self.race.as_mut().unwrap().secs = Some((time - 3.).max(0.)); }
            let v: Vec<Src> = self.det.srcs.iter().filter(|s| s.playable && s.res == cur.res && needs_server(&s.stream) && hash_of(&s.stream) != ch).take(3).cloned().collect();
            // Those that were being tried before the click go on; new ones only fill up.
            let on = if mid { 0 } else { self.race.as_ref().unwrap().lanes.iter().filter(|l| l.src.res == cur.res && hash_of(&l.src.stream) != ch && l.task.is_some() && l.state.load(Relaxed) != DEAD).count() };
            self.race_heat(v.into_iter().take(3usize.saturating_sub(on)).collect(), mid);
        }
        // Nothing comes in from it: no reason to look on.
        if wait < if mid { 3000 } else if still { 300 } else if known { 2200 } else { 1200 } { return }
        // One that stays silent gives way even to another quality, if nothing else is ready.
        let any = still && wait > 1500;
        let wq = self.want_quality();
        let best = self.race.as_ref().unwrap().lanes.iter().filter(|l| l.ready_at.is_some() && (any && l.src.res <= cur.res.max(wq) || l.src.res == cur.res) && l.src.tongue >= cur.tongue.min(0) && hash_of(&l.src.stream) != ch).max_by_key(|l| (l.src.res == cur.res, l.src.res <= cur.res.max(1080), l.speed.load(Relaxed))).map(|l| (l.src.clone(), l.speed.load(Relaxed) as f64));
        // One that is ready shows its picture at once, so before the first picture it need not be faster, only fast enough to go on.
        let least = if mid { flow * 1.5 } else { (flow * 0.6).clamp(if still { 80e3 } else { 300e3 }, 1500e3) };
        let Some((s, speed)) = best.filter(|b| b.1 > least) else { return };
        eprintln!("swapped after {wait} ms: {:.0} KB/s for {:.0} KB/s", speed / 1e3, flow / 1e3);
        crate::env::note(&format!("swapped a slow source after {wait} ms, {:.0} KB/s for {:.0} KB/s", speed / 1e3, flow / 1e3));
        let n = self.swaps.take().filter(|s| s.0 == want).map_or(0, |s| s.1);
        self.swaps = Some((want, n + 1));
        let same = s.res == cur.res;
        self.change_src(s);
        if let Some(r) = &mut self.race { (r.heated, r.secs) = (false, None); }
        self.say(if same { "المصدر كان بطيء، بدّلناه بأسرع منه بنفس الجودة" } else { "المصدر ما يستجيب، شغّلنا لك مصدر جاهز بجودة ثانية" });
    }
    /// Stops everybody but `keep`, so the whole line goes to what is playing.
    pub fn race_end(&mut self, keep: Option<&Stream>) { self.race_stop(keep.and_then(hash_of).into_iter().collect(), true) }
    fn race_stop(&mut self, keep: Vec<String>, same: bool) {
        let Some(r) = self.race.take() else { return };
        for l in r.lanes {
            let Some(t) = l.task else { continue };
            let h = hash_of(&l.src.stream);
            let kept = h.as_ref().is_some_and(|h| keep.contains(h));
            if kept && same { continue }
            t.abort();
            if kept || h.as_ref().is_some_and(|h| self.greeted(h)) { continue }
            forget(&self.server.url(), h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fastest_first() {
        let mut v = [("tried in vain", swift(Some(DEAD), 0, false, 900, false)), ("few", swift(None, 0, false, 5, false)), ("ready", swift(Some(READY), 900_000, false, 3, true)), ("many", swift(Some(RUN), 0, false, 500, false)), ("ready, faster", swift(Some(READY), 2_000_000, false, 2, true)), ("link", swift(None, 0, true, 0, false)), ("coming in", swift(Some(RUN), 0, false, 9, true))];
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        assert_eq!(v.map(|x| x.0), ["ready, faster", "ready", "coming in", "link", "many", "few", "tried in vain"]);
    }
}
