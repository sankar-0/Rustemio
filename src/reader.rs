//! Reads an embedded text subtitle straight out of the film file. The file's own index says where every line lies and
//! when it is due, so the lines carry exactly the times they were given, and the video engine is not touched for it.
use crate::{app::*, env::{HTTP, RT, wake}, index::*, player::*, subs::{Cue, plain, tidy_cue}};
use futures::StreamExt;
use std::{rc::Rc, sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}}, time::Duration};

/// One line: when, for how long if the index says so, and where. `len` 0 means an MKV block, counted from inside its cluster.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot { pub at: f64, pub dur: Option<f64>, pos: u64, rel: u64, len: u64 }
#[derive(Default)]
struct Plan { spots: Vec<Spot>, ass: bool, scale: f64, strip: Option<Vec<u8>>, zip: bool, zero: f64 }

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

/// Subtitle track in an MKV's list: the one with this number, or else the `nth`.
fn mkv_plan(head: &[u8], cues: &[u8], nth: usize, src: i64) -> Option<Plan> {
    let base = segment(head)?;
    let top = kids(&head[base..]);
    let part = |id: u64| top.iter().find(|k| k.0 == id).map(|k| k.1);
    let scale = part(0x1549A966).and_then(|i| get(i, 0x2AD7B1)).map_or(1_000_000, be) as f64 / 1e9;
    let subs: Vec<&[u8]> = kids(part(0x1654AE6B)?).into_iter().filter(|k| k.0 == 0xAE && get(k.1, 0x83).map(be) == Some(17)).map(|k| k.1).collect();
    let tr = subs.iter().find(|t| get(t, 0xD7).map(be) == Some(src as u64)).or(subs.get(nth))?;
    let number = get(tr, 0xD7).map(be)?;
    let codec = String::from_utf8_lossy(get(tr, 0x86)?).to_string();
    if !codec.starts_with("S_TEXT") && !matches!(&*codec, "S_ASS" | "S_SSA") { return None }
    let mut p = Plan { ass: codec.contains("ASS") || codec.contains("SSA"), scale, ..Default::default() };
    if let Some(e) = get(tr, 0x6D80) {
        let all: Vec<&[u8]> = kids(e).into_iter().filter(|k| k.0 == 0x6240).map(|k| k.1).collect();
        let [one] = all[..] else { return None };
        let c = get(one, 0x5034)?;
        match get(c, 0x4254).map_or(0, be) { 0 => p.zip = true, 3 => p.strip = Some(get(c, 0x4255)?.to_vec()), _ => return None }
    }
    let (id, s, n) = element(cues, 0)?;
    if id != 0x1C53BB6B { return None }
    for (_, q) in kids(cues.get(s..s + n?)?).into_iter().filter(|k| k.0 == 0xBB) {
        let at = get(q, 0xB3).map_or(0, be) as f64 * scale;
        for (_, t) in kids(q).into_iter().filter(|k| k.0 == 0xB7) {
            if get(t, 0xF7).map(be) != Some(number) { continue }
            // Without the place inside the cluster all of it would have to be read.
            p.spots.push(Spot { at, dur: get(t, 0xB2).map(|d| be(d) as f64 * scale), pos: base as u64 + be(get(t, 0xF1)?), rel: be(get(t, 0xF0)?), len: 0 });
        }
    }
    (p.spots.len() > 2).then_some(p)
}
/// Where the first cluster lies; its time is what the engine counts from.
fn first_cluster(head: &[u8], cues: &[u8]) -> Option<u64> {
    let (_, s, n) = element(cues, 0)?;
    Some(segment(head)? as u64 + kids(cues.get(s..s + n?)?).into_iter().filter(|k| k.0 == 0xBB).filter_map(|k| Some(be(get(get(k.1, 0xB7)?, 0xF1)?))).min()?)
}
fn mp4_plan(moov: &[u8], nth: usize, src: i64) -> Option<Plan> {
    let moov = child(moov, &[b"moov"])?;
    let subs: Vec<&[u8]> = boxes(moov).into_iter().filter(|b| b.0 == b"trak" && child(b.1, &[b"mdia", b"hdlr"]).is_some_and(|h| matches!(h.get(8..12), Some(b"sbtl" | b"text")))).map(|b| b.1).collect();
    let id = |t: &[u8]| child(t, &[b"tkhd"]).and_then(|h| at(h, if h.first() == Some(&1) { 20 } else { 12 }, 4));
    let tr = subs.iter().find(|t| id(t) == Some(src as u64)).or(subs.get(nth))?;
    // An edited track starts elsewhere than its table says.
    if child(tr, &[b"edts", b"elst"]).is_some_and(|e| at(e, 4, 4) != Some(1) || (e.first() == Some(&0) && at(e, 12, 4) != Some(0))) { return None }
    let mdia = child(tr, &[b"mdia"])?;
    let mdhd = child(mdia, &[b"mdhd"])?;
    let scale = at(mdhd, if mdhd.first() == Some(&1) { 20 } else { 12 }, 4)?.max(1) as f64;
    let st = child(mdia, &[b"minf", b"stbl"])?;
    if child(st, &[b"stsd"])?.get(12..16) != Some(b"tx3g") { return None }
    let stsz = child(st, &[b"stsz"])?;
    let (fixed, count) = (at(stsz, 4, 4)?, at(stsz, 8, 4)? as usize);
    if count > 100_000 { return None }
    let stts = child(st, &[b"stts"])?;
    let durs: Vec<u64> = (0..at(stts, 4, 4)? as usize).filter_map(|i| Some((at(stts, 8 + i * 8, 4)?, at(stts, 12 + i * 8, 4)?))).flat_map(|(n, d)| std::iter::repeat_n(d, n.min(100_000) as usize)).take(count).collect();
    let stsc = child(st, &[b"stsc"])?;
    let runs: Vec<(u64, u64)> = (0..at(stsc, 4, 4)? as usize).filter_map(|i| Some((at(stsc, 8 + i * 12, 4)?, at(stsc, 12 + i * 12, 4)?))).collect();
    let (o4, o8) = (child(st, &[b"stco"]), child(st, &[b"co64"]));
    let chunk = |c: usize| match (o4, o8) { (Some(o), _) => at(o, 8 + c * 4, 4), (_, Some(o)) => at(o, 8 + c * 8, 8), _ => None };
    let (mut p, mut s, mut t, mut c, mut run) = (Plan::default(), 0, 0, 0, 0);
    while s < count {
        while runs.get(run + 1).is_some_and(|r| r.0 <= c as u64 + 1) { run += 1; }
        let mut pos = chunk(c)?;
        for _ in 0..runs.get(run)?.1 {
            if s >= count { break }
            let (len, d) = (if fixed > 0 { fixed } else { at(stsz, 12 + s * 4, 4)? }, *durs.get(s)?);
            // Two bytes are an empty text: the pause between lines.
            if len > 2 { p.spots.push(Spot { at: t as f64 / scale, dur: Some(d as f64 / scale), pos, rel: 0, len }); }
            pos += len;
            t += d;
            s += 1;
        }
        c += 1;
    }
    (p.spots.len() > 2).then_some(p)
}
/// Text of an MKV block group (or simple block), and how long it stays.
fn block(b: &[u8], p: &Plan) -> Option<(String, Option<f64>)> {
    let (id, s, n) = element(b, 0)?;
    let d = b.get(s..s + n?)?;
    let (d, dur) = match id { 0xA0 => (get(d, 0xA1)?, get(d, 0x9B).map(|d| be(d) as f64 * p.scale)), 0xA3 => (d, None), _ => return None };
    let i = d.first()?.leading_zeros() as usize + 1;
    if d.get(i + 2)? & 6 != 0 { return None }
    let d = d.get(i + 3..)?;
    let mut text = p.strip.clone().unwrap_or_default();
    if p.zip { std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(d), &mut text).ok()?; } else { text.extend_from_slice(d); }
    let text = String::from_utf8_lossy(&text).trim_matches(['\0', '\r', '\n', ' ']).replace('\r', "");
    // Styled lines have eight fields in front of the words.
    let text = if p.ass { text.splitn(9, ',').nth(8)?.to_string() } else { text };
    Some((tidy_cue(&plain(&text)), dur))
}
fn tx3g(b: &[u8]) -> Option<String> { Some(tidy_cue(&plain(&String::from_utf8_lossy(b.get(2..2 + at(b, 0, 2)? as usize)?).replace('\r', "\n")))) }

async fn bytes(url: &str, from: u64, len: u64) -> Option<Vec<u8>> {
    let r = HTTP.get(url).header("range", format!("bytes={from}-{}", from + len - 1)).timeout(Duration::from_secs(20)).send().await.ok().filter(|r| r.status().as_u16() == 206)?;
    r.bytes().await.ok().map(|b| b.to_vec())
}
async fn plan(url: &str, nth: usize, src: i64) -> Option<Plan> {
    let head = bytes(url, 0, 1 << 20).await?;
    let i = index_at(&head)?;
    let first = bytes(url, i, 16).await?;
    let n = index_len(&first)? as u64;
    if n > 40 << 20 { return None }
    let idx = bytes(url, i, n).await.filter(|b| b.len() as u64 == n)?;
    if segment(&head).is_none() { return mp4_plan(&idx, nth, src) }
    let mut p = mkv_plan(&head, &idx, nth, src)?;
    let c = bytes(url, first_cluster(&head, &idx)?, 64).await?;
    let (id, s, _) = element(&c, 0)?;
    if id != 0x1F43B675 { return None }
    p.zero = get(&c[s..], 0xE7).map_or(0, be) as f64 * p.scale;
    for s in &mut p.spots { s.at -= p.zero; }
    p.spots.sort_by(|a, b| a.at.total_cmp(&b.at));
    Some(p)
}
/// When the lines of every embedded subtitle start, from the index alone; pictures serve as well as letters.
pub async fn beats(url: &str) -> Option<Vec<crate::fit::Beat>> {
    let head = bytes(url, 0, 1 << 20).await?;
    let i = index_at(&head)?;
    let n = index_len(&bytes(url, i, 16).await?)? as u64;
    if n > 40 << 20 { return None }
    let idx = bytes(url, i, n).await.filter(|b| b.len() as u64 == n)?;
    if segment(&head).is_none() { return Some((0..12).filter_map(|nth| mp4_plan(&idx, nth, -1)).map(|p| crate::fit::Beat { at: p.spots.iter().map(|s| s.at).collect(), exact: true }).collect()) }
    let c = bytes(url, first_cluster(&head, &idx)?, 64).await?;
    let (_, s, _) = element(&c, 0).filter(|e| e.0 == 0x1F43B675)?;
    mkv_beats(&head, &idx, get(&c[s..], 0xE7).map_or(0, be))
}
fn mkv_beats(head: &[u8], cues: &[u8], zero: u64) -> Option<Vec<crate::fit::Beat>> {
    let top = kids(&head[segment(head)?..]);
    let part = |id: u64| top.iter().find(|k| k.0 == id).map(|k| k.1);
    let scale = part(0x1549A966).and_then(|i| get(i, 0x2AD7B1)).map_or(1_000_000, be) as f64 / 1e9;
    let mut subs: Vec<(u64, crate::fit::Beat)> = kids(part(0x1654AE6B)?).into_iter().filter(|k| k.0 == 0xAE && get(k.1, 0x83).map(be) == Some(17))
        .filter_map(|k| Some((get(k.1, 0xD7).map(be)?, crate::fit::Beat { at: vec![], exact: get(k.1, 0x86)?.starts_with(b"S_TEXT") }))).collect();
    let (id, s, n) = element(cues, 0)?;
    if id != 0x1C53BB6B { return None }
    for (_, q) in kids(cues.get(s..s + n?)?).into_iter().filter(|k| k.0 == 0xBB) {
        let at = (get(q, 0xB3).map_or(0, be) as f64 - zero as f64) * scale;
        for (_, t) in kids(q).into_iter().filter(|k| k.0 == 0xB7) { let id = get(t, 0xF7).map(be); if let Some(s) = subs.iter_mut().find(|s| Some(s.0) == id) { s.1.at.push(at); } }
    }
    Some(subs.into_iter().map(|mut s| { s.1.at.sort_by(f64::total_cmp); s.1.at.dedup(); s.1 }).filter(|b| b.at.len() >= 20).collect())
}
/// `None`: could not be fetched. An inner `None`: it is not what the index promised.
async fn line(url: &str, s: &Spot, p: &Plan) -> Option<Option<Cue>> {
    let (text, dur) = if s.len > 0 { (tx3g(&bytes(url, s.pos, s.len.min(1 << 16)).await?), None) } else {
        let h = bytes(url, s.pos, 16).await?;
        let Some((0x1F43B675, inner, _)) = element(&h, 0) else { return Some(None) };
        let from = s.pos + inner as u64 + s.rel;
        let mut b = bytes(url, from, 1024).await?;
        if let Some((_, h, Some(n))) = element(&b, 0) && h + n > b.len() { if n > 1 << 20 { return Some(None) } b = bytes(url, from, (h + n) as u64).await?; }
        match block(&b, p) { Some(x) => (Some(x.0), x.1), None => (None, None) }
    };
    Some(text.map(|text| Cue { at: s.at, end: s.at + dur.or(s.dur).unwrap_or(3.), text }))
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

#[cfg(test)]
mod tests {
    use super::*;
    fn el(id: &[u8], d: &[u8]) -> Vec<u8> { [id, &[0x40 | (d.len() >> 8) as u8, d.len() as u8], d].concat() }
    #[test]
    fn mkv_lines() {
        let track = |n: u8, codec: &[u8]| el(&[0xAE], &[el(&[0xD7], &[n]), el(&[0x83], &[17]), el(&[0x86], codec)].concat());
        let body = [el(&[0x15, 0x49, 0xA9, 0x66], &el(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40])), el(&[0x16, 0x54, 0xAE, 0x6B], &[track(3, b"S_HDMV/PGS"), track(4, b"S_TEXT/UTF8"), track(5, b"S_TEXT/ASS")].concat())].concat();
        let head = [el(&[0x1A, 0x45, 0xDF, 0xA3], &[0; 4]), vec![0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff], body].concat();
        let base = segment(&head).unwrap() as u64;
        let cue = |t: u16, n: u8, pos: u16, rel: u8| el(&[0xBB], &[el(&[0xB3], &t.to_be_bytes()), el(&[0xB7], &[el(&[0xF7], &[n]), el(&[0xF1], &pos.to_be_bytes()), el(&[0xF0], &[rel]), el(&[0xB2], &[0x07, 0xD0])].concat())].concat());
        let cues = el(&[0x1C, 0x53, 0xBB, 0x6B], &[cue(500, 1, 300, 9), cue(1000, 4, 500, 7), cue(1200, 5, 500, 8), cue(4000, 4, 900, 9), cue(8000, 4, 990, 1)].concat());
        let p = mkv_plan(&head, &cues, 0, 4).unwrap();
        assert_eq!(p.spots.len(), 3);
        assert_eq!(p.spots[1], Spot { at: 4., dur: Some(2.), pos: base + 900, rel: 9, len: 0 });
        assert_eq!(first_cluster(&head, &cues), Some(base + 300));
        assert!(mkv_plan(&head, &cues, 0, 3).is_none()); // pictures
        assert!(mkv_plan(&head, &cues, 2, -1).is_none()); // too few lines to trust
        assert_eq!(mkv_beats(&head, &cues, 0).unwrap().len(), 0); // too few to go by
        let b = |t: &[u8]| el(&[0xA0], &[el(&[0xA1], &[&[0x84, 0, 0, 0][..], t].concat()), el(&[0x9B], &[0x05, 0xDC])].concat());
        assert_eq!(block(&b("<i>أهلًا</i>\r\nبك".as_bytes()), &p), Some(("أهلًا\nبك".into(), Some(1.5))));
        let ass = Plan { ass: true, scale: 0.001, ..Default::default() };
        assert_eq!(block(&b(b"3,0,Default,,0,0,0,,{\\an8}Well, yes\\NNo"), &ass).unwrap().0, "Well, yes\nNo");
        assert_eq!(block(&b(b"i!"), &Plan { strip: Some(b"H".to_vec()), scale: 0.001, ..Default::default() }).unwrap().0, "Hi!");
        assert_eq!(tx3g(b"\0\x03Yes\0\0\0\x08hclr"), Some("Yes".into()));
    }
}
