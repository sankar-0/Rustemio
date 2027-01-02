//! Reads an embedded text subtitle straight out of the film file. The file's own index says where every line lies and
//! when it is due, so the lines carry exactly the times they were given, and the video engine is not touched for it.
use crate::{app::*, env::{RT, wake}, inside::*, player::*, subs::Cue};
use futures::StreamExt;
use std::{rc::Rc, sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}}, time::Duration};

/// The embedded subtitle being read, for as long as this lives.
pub struct Reader { pub id: i64, pub key: String, task: tokio::task::JoinHandle<()>, now: Arc<(AtomicU64, AtomicU64)>,
    /// When there is something to be read, known before the lines themselves are.
    pub due: Rc<Vec<(f64, f64)>>, pub lines: Rc<Vec<Cue>>, pub ok: bool }
impl Drop for Reader { fn drop(&mut self) { self.task.abort(); } }
impl Reader {
    pub fn place(&self, t: f64, loaded: f64) { self.now.0.store(t.to_bits(), Relaxed); self.now.1.store(loaded.to_bits(), Relaxed); }
    /// How far the engine's own moment for this text is from the one in the file; for checking.
    pub fn off(&self, text: &str, t: f64) -> Option<f64> { self.lines.iter().filter(|c| c.text == text).map(|c| t - c.at).min_by(|a, b| a.abs().total_cmp(&b.abs())) }
    /// A line is due at `t` and has not been read yet.
    pub fn misses(&self, t: f64) -> bool {
        let upto = self.due.partition_point(|d| d.0 <= t);
        self.due[upto.saturating_sub(8)..upto].iter().any(|d| t < d.1 && !self.lines.iter().any(|c| (c.at - d.0).abs() < 0.02))
    }
}

impl App {
    /// Address of the film when it comes from our own server; reading a distant one twice would take from its speed.
    pub fn film(&self) -> Option<String> {
        let s = &self.pl.as_ref()?.source()?.stream;
        needs_server(s).then(|| self.server.url().and_then(|b| crate::race::torrent_url(&b, s)))?
    }
    /// Starts to read embedded subtitle `id`. What it finds goes to `read_in`; when it cannot be done, `read_failed` hears of it.
    pub fn read_sub(&mut self, id: i64, key: String) -> bool {
        let Some(url) = self.film() else { return false };
        let Some(p) = &mut self.pl else { return false };
        let Some(nth) = p.tracks.iter().filter(|t| t.kind == "sub" && t.ext.is_none()).position(|t| t.id == id) else { return false };
        let src = p.tracks.iter().find(|t| t.kind == "sub" && t.id == id).map_or(-1, |t| t.src);
        let now = Arc::new((AtomicU64::new(p.time.to_bits()), AtomicU64::new(p.cache.to_bits())));
        let (n, k, tx) = (now.clone(), key.clone(), self.tx.clone());
        let task = RT.spawn(async move {
            let tell = |f: Job| { let _ = tx.send(f); wake(); };
            let mut made = None;
            // The index may still be on its way.
            for _ in 0..3 { made = plan(&url, nth, src).await; if made.is_some() { break } tokio::time::sleep(Duration::from_millis(700)).await; }
            let Some(p) = made else { let k = k.clone(); return tell(Box::new(move |a: &mut App| a.read_failed(&k))) };
            let due: Vec<(f64, f64)> = p.spots.iter().map(|s| (s.at, s.at + s.dur.unwrap_or(2.))).collect();
            { let k = k.clone(); tell(Box::new(move |a: &mut App| a.read_planned(&k, due))); }
            let (mut done, mut bad, mut good) = (vec![false; p.spots.len()], 0, 0);
            loop {
                let (t, loaded) = (f64::from_bits(n.0.load(Relaxed)), f64::from_bits(n.1.load(Relaxed)));
                let from = p.spots.partition_point(|s| s.at < t - 12.);
                // What has not come in yet is left to the picture to ask for, but for the next moments.
                let todo: Vec<usize> = (from..p.spots.len()).take_while(|i| p.spots[*i].at < (t + 240.).min((loaded - 0.5).max(t + 2.))).filter(|i| !done[*i]).take(40).collect();
                if todo.is_empty() { tokio::time::sleep(Duration::from_millis(200)).await; continue }
                let work = futures::stream::iter(todo).map(|i| { let (u, p) = (&url, &p); async move { (i, line(u, &p.spots[i], p).await) } }).buffered(4).collect::<Vec<_>>();
                // After a jump, what was being fetched no longer matters.
                let jumped = async { loop { tokio::time::sleep(Duration::from_millis(150)).await; let x = f64::from_bits(n.0.load(Relaxed)); if x < t - 2. || x > t + 25. { break } } };
                let got = match futures::future::select(std::pin::pin!(work), std::pin::pin!(jumped)).await { futures::future::Either::Left((v, _)) => v, _ => continue };
                let mut new = vec![];
                let mut lost = false;
                for (i, c) in got {
                    match c { Some(Some(c)) => { done[i] = true; good += 1; new.push(c); } Some(None) => { done[i] = true; bad += 1; } None => lost = true }
                }
                if bad > 3 && bad > good { let k = k.clone(); return tell(Box::new(move |a: &mut App| a.read_failed(&k))) }
                eprintln!("read {} lines, {:?} to {:?}, film at {t:.0}, loaded to {loaded:.0}", new.len(), new.first().map(|c| c.at as u64), new.last().map(|c| c.at as u64));
                if !new.is_empty() { let k = k.clone(); tell(Box::new(move |a: &mut App| a.read_in(&k, new))); }
                if lost { tokio::time::sleep(Duration::from_millis(500)).await; }
            }
        });
        p.reader = Some(Reader { id, key, task, now, due: Default::default(), lines: Default::default(), ok: false });
        true
    }
    fn read_planned(&mut self, key: &str, due: Vec<(f64, f64)>) {
        let Some(r) = self.pl.as_mut().and_then(|p| p.reader.as_mut()).filter(|r| r.key == key) else { return };
        eprintln!("subtitle read from the file: {} lines", due.len());
        (r.due, r.ok) = (Rc::new(due), true);
        self.own_cue();
    }
    fn read_in(&mut self, key: &str, new: Vec<Cue>) {
        let Some(p) = self.pl.as_mut().filter(|p| p.reader.as_ref().is_some_and(|r| r.key == key)) else { return };
        if p.ai.is_some() { return self.ai_lines(key, new) }
        let r = p.reader.as_mut().unwrap();
        let mut v = (*r.lines).clone();
        v.extend(new);
        v.sort_by(|a, b| a.at.total_cmp(&b.at));
        r.lines = Rc::new(v);
        self.own_cue();
    }
    /// An older file without such an index: the engine is asked instead, as before.
    fn read_failed(&mut self, key: &str) {
        let Some(p) = self.pl.as_mut().filter(|p| p.reader.as_ref().is_some_and(|r| r.key == key)) else { return };
        eprintln!("subtitle left to the engine");
        if p.ai.is_some() { p.reader = None; self.ai_ask_engine(); } else if let Some(r) = &mut p.reader { (r.ok, r.due, r.lines) = (false, Default::default(), Default::default()); }
    }
    /// Keeps the reader on the embedded subtitle that is chosen, and tells it where the film stands.
    pub fn tick_reader(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if let Some(r) = &p.reader { r.place(p.seek_to.unwrap_or(p.time), p.cache); }
        if p.ai.is_some() { return }
        let want = if p.own.is_some() || p.native { None } else { p.tracks.iter().find(|t| t.kind == "sub" && t.on && t.ext.is_none() && !is_picture(&t.codec)).map(|t| t.id) };
        if p.reader.as_ref().map(|r| r.id) == want { return }
        p.reader = None;
        if let Some(id) = want { self.read_sub(id, format!("in:{id}")); }
    }
}
