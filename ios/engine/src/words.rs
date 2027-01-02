//! Subtitles for the phone: reading files, moving them onto the film's own times, and translating English into Arabic
//! while the film plays. What does the work is the same code that Rustemio for Windows uses.
use crate::{beat, cue::{self, Cue}, env::HTTP, inside, said};
use serde_json::{Value, json};
use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};
use tokio::{task::JoinHandle, time::sleep};

fn out(v: &[Cue]) -> Value { v.iter().map(|c| json!([c.at, c.end, c.text])).collect() }
fn web(u: &str) -> bool { u.starts_with("http://") || u.starts_with("https://") }

async fn file(url: &str) -> Vec<Cue> {
    if !web(url) { return vec![] }
    for wait in [0, 300, 1200] {
        sleep(Duration::from_millis(wait)).await;
        let got = async { HTTP.get(url).timeout(Duration::from_secs(12)).send().await.ok()?.error_for_status().ok()?.bytes().await.ok() }.await;
        if let Some(b) = got && b.len() < 20 << 20 { let v = cue::parse(&b); if !v.is_empty() { return v } }
    }
    vec![]
}
pub async fn cues(j: &Value) -> Value { json!({ "cues": out(&file(j["sub"].as_str().unwrap_or("")).await) }) }

/// The lines on the film's own times, and how far they went; nothing when the two do not clearly belong together.
async fn moved(film: &str, v: Vec<Cue>) -> Option<(Vec<Cue>, beat::Fit)> {
    if !web(film) || v.is_empty() { return None }
    let mut beats = None;
    for _ in 0..3 { beats = inside::beats(film).await; if beats.is_some() { break } sleep(Duration::from_secs(2)).await; }
    let beats = beats?;
    tokio::task::spawn_blocking(move || {
        let at: Vec<f64> = v.iter().map(|c| c.at).collect();
        let worth = |f: &beat::Fit, b: &beat::Beat| f.share + if b.exact { 0.05 } else { 0. };
        let (f, b) = beats.iter().filter_map(|b| Some((beat::fit(&at, &b.at)?, b))).max_by(|x, y| worth(&x.0, x.1).total_cmp(&worth(&y.0, y.1)))?;
        Some((beat::place(&v, f, b), f))
    }).await.ok().flatten()
}
pub async fn sync(j: &Value) -> Value {
    let v = file(j["sub"].as_str().unwrap_or("")).await;
    match moved(j["film"].as_str().unwrap_or(""), v).await { Some((v, f)) => json!({ "cues": out(&v), "off": f.off, "speed": f.k }), None => json!({}) }
}

// ---------------------------------------------------------------- translation

#[derive(Default)]
struct Work { t: f64, loaded: f64, todo: Vec<Cue>, deep: Vec<Cue>, done: Vec<Cue>, from: &'static str, read: usize, fails: u32, bad_key: bool,
    /// Once an add-on's file has its place in the film: where each line was, and where it is now.
    moved: Vec<(f64, f64, f64)> }
impl Work {
    fn settle(&self, v: &mut [Cue]) { for c in v { if let Some(m) = self.moved.iter().find(|m| (m.0 - c.at).abs() < 0.02) { (c.at, c.end) = (m.1, m.2); } } }
}
struct Job { no: u64, work: Arc<Mutex<Work>>, tasks: Vec<JoinHandle<()>> }
impl Drop for Job { fn drop(&mut self) { for t in &self.tasks { t.abort(); } } }
static JOB: Mutex<Option<Job>> = Mutex::new(None);
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

pub fn start(j: &Value, no: u64) -> Value {
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let work = Arc::new(Mutex::new(Work { t: j["t"].as_f64().unwrap_or(0.), from: "looking", ..Default::default() }));
    let (key, title) = (s("key"), s("title"));
    let mut tasks = vec![tokio::spawn(read(work.clone(), s("film"), j["nth"].as_u64().map(|n| n as usize), j["src"].as_i64().unwrap_or(-1), s("sub"), !key.is_empty())), tokio::spawn(quick(work.clone()))];
    if !key.is_empty() { tasks.push(tokio::spawn(careful(work.clone(), key, title))); }
    // The one before it ends here.
    *lock(&JOB) = Some(Job { no, work, tasks });
    json!({ "job": no })
}
/// Only the one it was meant for: another may have begun meanwhile.
pub fn stop(j: &Value) { let mut job = lock(&JOB); if job.as_ref().is_some_and(|x| Some(x.no) == j["job"].as_u64()) { *job = None; } }
/// The lines around this moment, and how the work stands.
pub fn at(j: &Value) -> Value {
    let job = lock(&JOB);
    let Some(job) = job.as_ref().filter(|x| Some(x.no) == j["job"].as_u64()) else { return json!({ "over": true }) };
    let mut w = lock(&job.work);
    (w.t, w.loaded) = (j["t"].as_f64().unwrap_or(w.t), j["loaded"].as_f64().unwrap_or(0.));
    let near: Vec<Cue> = w.done.iter().filter(|c| c.end > w.t - 60. && c.at < w.t + 300.).cloned().collect();
    json!({ "cues": out(&near), "from": w.from, "read": w.read, "fails": w.fails, "badKey": w.bad_key })
}
fn take_in(w: &mut Work, new: Vec<Cue>, deep: bool) {
    for c in new {
        if c.text.trim().is_empty() || w.todo.iter().chain(&w.done).any(|x| (x.at - c.at).abs() < 0.02) { continue }
        w.read += 1;
        if deep { w.deep.push(c.clone()); }
        w.todo.push(c);
    }
}
/// Where the English comes from: the subtitle inside the film, read ahead of the picture, or else an add-on's file.
async fn read(work: Arc<Mutex<Work>>, film: String, nth: Option<usize>, src: i64, sub: String, deep: bool) {
    if let Some(nth) = nth && web(&film) {
        let mut plan = None;
        for _ in 0..3 { plan = inside::plan(&film, nth, src).await; if plan.is_some() { break } sleep(Duration::from_millis(700)).await; }
        if let Some(p) = plan {
            lock(&work).from = "film";
            let (mut done, mut bad, mut good) = (vec![false; p.spots.len()], 0, 0);
            while bad <= 3 || bad <= good {
                let (t, loaded) = { let w = lock(&work); (w.t, w.loaded) };
                let from = p.spots.partition_point(|s| s.at < t - 12.);
                // What has not come in yet is left to the picture to ask for, but for the next moments.
                let todo: Vec<usize> = (from..p.spots.len()).take_while(|i| p.spots[*i].at < (t + 240.).min((loaded - 0.5).max(t + 2.))).filter(|i| !done[*i]).take(24).collect();
                if todo.is_empty() { sleep(Duration::from_millis(200)).await; continue }
                let got = futures::future::join_all(todo.chunks(6.max(todo.len().div_ceil(4))).map(|part| { let (film, p) = (&film, &p); async move {
                    let mut v = vec![];
                    for i in part { v.push((*i, inside::line(film, &p.spots[*i], p).await)); }
                    v
                } })).await;
                let (mut new, mut lost) = (vec![], false);
                for (i, c) in got.into_iter().flatten() {
                    match c { Some(Some(c)) => { done[i] = true; good += 1; new.push(c); } Some(None) => { done[i] = true; bad += 1; } None => lost = true }
                }
                take_in(&mut lock(&work), new, deep);
                if lost { sleep(Duration::from_millis(500)).await; }
            }
        }
    }
    let v = file(&sub).await;
    if v.is_empty() { lock(&work).from = "none"; return }
    take_in(&mut lock(&work), v.clone(), deep);
    lock(&work).from = "addon";
    // Once its place in this film is known, the lines move there; what is translated already moves along.
    if let Some((new, _)) = moved(&film, v.clone()).await {
        let mut w = lock(&work);
        // The lines keep their order, so the first stays the first.
        if new.len() != v.len() { return }
        w.moved = v.iter().zip(&new).map(|(a, b)| (a.at, b.at, b.end)).collect();
        for list in [std::mem::take(&mut w.todo), std::mem::take(&mut w.deep), std::mem::take(&mut w.done)].into_iter().enumerate() {
            let (n, mut list) = list;
            w.settle(&mut list);
            match n { 0 => w.todo = list, 1 => w.deep = list, _ => { list.sort_by(|a, b| a.at.total_cmp(&b.at)); w.done = list } }
        }
    }
}

/// Takes the lines due next, whole sentences only.
fn due(list: &mut Vec<Cue>, t: f64, most: usize) -> Vec<Cue> {
    list.sort_by(|a, b| (a.at < t - 6.).cmp(&(b.at < t - 6.)).then(a.at.total_cmp(&b.at)));
    let near = list.iter().take(most + 10).take_while(|c| c.at >= t - 6. && c.at < t + 240.).count();
    let mut n = 0;
    for g in said::groups(&list[..near]) { if n >= most { break } n += g.len(); }
    list.drain(..n).collect()
}
async fn quick(work: Arc<Mutex<Work>>) {
    let one = |work: Arc<Mutex<Work>>| async move { loop {
        let (v, still) = { let mut w = lock(&work); let t = w.t; (due(&mut w.todo, t, 30), w.moved.is_empty()) };
        if v.is_empty() { sleep(Duration::from_millis(200)).await; continue }
        match said::translate(&v).await {
            Some(mut new) => { let mut w = lock(&work); w.fails = 0; if still { w.settle(&mut new); } said::add(&mut w.done, new); }
            None => {
                let wait = {
                    let mut w = lock(&work);
                    w.fails += 1;
                    let mut v = v;
                    if still { w.settle(&mut v); }
                    // English is better than nothing for what is being said right now.
                    let (fails, t) = (w.fails, w.t);
                    let (now, later): (Vec<Cue>, Vec<Cue>) = v.into_iter().partition(|c| fails > 2 && c.at < t + 4.);
                    w.todo.extend(later);
                    said::add(&mut w.done, now);
                    (2 * fails as u64).min(20)
                };
                sleep(Duration::from_secs(wait)).await;
            }
        }
    } };
    futures::future::join3(one(work.clone()), one(work.clone()), one(work)).await;
}
/// With the user's own key the quick translation is replaced, ahead of the picture, by one that follows the conversation.
async fn careful(work: Arc<Mutex<Work>>, key: String, title: String) {
    let begun = Instant::now();
    loop {
        sleep(Duration::from_millis(if begun.elapsed().as_secs() < 3 { 500 } else { 4500 })).await;
        let (mut v, before, still) = {
            let mut w = lock(&work);
            let t = w.t;
            let v = due(&mut w.deep, t, 40);
            let before = v.first().map(|f| { let n = w.done.partition_point(|c| c.at < f.at - 0.02); w.done[n.saturating_sub(8)..n].iter().map(|c| said::flat(&c.text)).collect::<Vec<_>>() }).unwrap_or_default();
            (v, before, w.moved.is_empty())
        };
        if v.is_empty() { continue }
        match said::deep(&key, &title, &before, &v).await {
            Ok(mut new) => {
                let mut w = lock(&work);
                if still { w.settle(&mut new); }
                let t = w.t;
                for c in new {
                    // A line is not changed while it is being read.
                    if c.at <= t && t < c.end { continue }
                    match w.done.iter_mut().find(|x| (x.at - c.at).abs() < 0.02) { Some(x) => x.text = c.text, None => said::add(&mut w.done, vec![c]) }
                }
            }
            Err(400 | 401 | 403) => { lock(&work).bad_key = true; return }
            Err(_) => { { let mut w = lock(&work); if still { w.settle(&mut v); } w.deep.extend(v); } sleep(Duration::from_secs(20)).await; }
        }
    }
}
/// Whether a Gemini key is good: "ok", "bad" or "away".
pub async fn key(j: &Value) -> Value {
    let r = said::deep(j["key"].as_str().unwrap_or(""), "", &[], &[Cue { at: 0., end: 1., text: "Break a leg!".into() }]).await;
    json!({ "key": match r { Ok(_) => "ok", Err(400 | 401 | 403) => "bad", _ => "away" } })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(at: f64) -> Cue { Cue { at, end: at + 2., text: "Yes.".into() } }
    #[test]
    fn what_is_due_comes_first() {
        let mut v = vec![c(900.), c(10.), c(103.), c(100.), c(98.)];
        assert_eq!(due(&mut v, 100., 2).iter().map(|c| c.at).collect::<Vec<_>>(), [98., 100.]);
        assert_eq!(due(&mut v, 100., 9).iter().map(|c| c.at).collect::<Vec<_>>(), [103.]);
        // What is far off waits, and so does what is long past.
        assert!(due(&mut v, 100., 9).is_empty() && v.len() == 2);
        assert_eq!(due(&mut v, 12., 9).len(), 1);
    }
    #[test]
    fn lines_come_in_once() {
        let mut w = Work::default();
        take_in(&mut w, vec![c(1.), c(1.01), c(5.)], true);
        assert_eq!((w.todo.len(), w.deep.len(), w.read), (2, 2, 2));
    }
}
