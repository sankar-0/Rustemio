//! Turns the film's own English subtitle into Arabic while it plays. The lines are read ahead of the picture and keep
//! the times they have in the file, so the result needs no syncing.
use crate::{app::*, env::HTTP, player::*, subs::{Cue, tidy_cue}};
use std::{rc::Rc, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// Stands for the translation among the addresses of subtitle files.
pub const MARK: &str = "ai:";

pub struct Ai { on: Arc<Mutex<bool>>, key: String, todo: Vec<Cue>, since: Instant, busy: u8, wait: Option<Instant>, fails: u32 }
impl Drop for Ai { fn drop(&mut self) { *self.on.lock().unwrap_or_else(|e| e.into_inner()) = false; } }

/// Lines that carry one sentence are translated together: half a sentence on its own comes out wrong.
fn groups(v: &[Cue]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    for (i, c) in v.iter().enumerate() {
        let goes_on = |p: &Cue| !talk(&p.text) && !talk(&c.text) && c.at - p.end < 1.5 && !p.text.trim_end().ends_with(|c: char| ".?!…\"”♪:)]-".contains(c))
            && c.text.trim_start().starts_with(|c: char| c.is_lowercase());
        match out.last_mut() { Some(g) if g.len() < 3 && goes_on(&v[g[g.len() - 1]]) => g.push(i), _ => out.push(vec![i]) }
    }
    out
}
/// Two people speaking, one on each line.
fn talk(s: &str) -> bool { s.lines().count() > 1 && s.lines().skip(1).any(|l| l.trim_start().starts_with(['-', '–', '—'])) }
fn flat(s: &str) -> String { if talk(s) { s.into() } else { s.split_whitespace().collect::<Vec<_>>().join(" ") } }
/// Shares a sentence out over the lines it came from, by their length.
fn share(s: &str, lens: &[usize]) -> Vec<String> {
    if lens.len() == 1 { return vec![s.into()] }
    let w: Vec<&str> = s.split_whitespace().collect();
    if w.len() < lens.len() { return vec![s.into(); lens.len()] }
    let (all, mut sum, mut from) = (lens.iter().sum::<usize>().max(1), 0, 0);
    lens.iter().enumerate().map(|(i, l)| {
        sum += l;
        let left = lens.len() - 1 - i;
        let to = if left == 0 { w.len() } else { (sum * w.len()).div_ceil(all).clamp(from + 1, w.len() - left) };
        let part = w[from..to].join(" ");
        from = to;
        part
    }).collect()
}
async fn translate(v: &[Cue]) -> Option<Vec<Cue>> {
    let g = groups(v);
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(g.iter().map(|g| ("q", g.iter().map(|i| flat(&v[*i].text)).collect::<Vec<_>>().join(" ")))).finish();
    let mut said: Option<Vec<String>> = None;
    for client in ["gtx", "dict-chrome-ex"] {
        let to = format!("https://translate.googleapis.com/translate_a/t?client={client}&sl=en&tl=ar&format=text");
        let r = HTTP.post(to).header("content-type", "application/x-www-form-urlencoded").body(body.clone()).timeout(Duration::from_secs(8)).send().await;
        let Some(r) = r.ok().filter(|r| r.status().is_success()) else { continue };
        said = r.bytes().await.ok().and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()).filter(|s| s.len() == g.len());
        if said.is_some() { break }
    }
    let mut out = vec![];
    for (g, s) in g.iter().zip(said?) {
        let lens: Vec<usize> = g.iter().map(|i| v[*i].text.chars().count()).collect();
        for (i, s) in g.iter().zip(share(&s, &lens)) { out.push(Cue { text: tidy_cue(&s), ..v[*i].clone() }); }
    }
    Some(out)
}
/// Adds lines in order of time, once each.
fn add(all: &mut Vec<Cue>, new: Vec<Cue>) {
    for c in new {
        if c.text.trim().is_empty() { continue }
        let i = all.partition_point(|x| x.at < c.at);
        if [i.checked_sub(1), Some(i)].into_iter().flatten().any(|j| all.get(j).is_some_and(|x| (x.at - c.at).abs() < 0.02)) { continue }
        all.insert(i, c);
    }
}

impl App {
    /// The file's English subtitle, if its lines are text. Full ones before those that only cover signs.
    pub fn ai_track(&self) -> Option<i64> {
        let part = |t: &Track| { let n = t.title.to_lowercase(); t.forced || n.contains("forced") || n.contains("sign") || n.contains("song") };
        self.pl.as_ref()?.tracks.iter().filter(|t| t.kind == "sub" && t.ext.is_none() && same_lang(&t.lang, "eng") && !is_picture(&t.codec))
            .min_by_key(|t| (part(t), t.title.to_lowercase().contains("sdh"))).map(|t| t.id)
    }
    /// Whether it should start by itself: the user wants it, and the file has English but no Arabic.
    pub fn ai_wanted(&self) -> bool {
        self.cfg.ai_sub == 2 && self.ai_track().is_some() && !self.pl.as_ref().is_some_and(|p| p.tracks.iter().any(|t| t.kind == "sub" && t.ext.is_none() && same_lang(&t.lang, "ara")))
    }
    pub fn ai_start(&mut self) {
        let Some(id) = self.ai_track() else { return };
        self.ai_stop();
        let (Some(m), Some(p)) = (&self.mpv, &mut self.pl) else { return };
        m.set("sub-visibility", "no");
        m.set("sid", &id.to_string());
        let key = format!("{MARK}{}:{id}", p.want.as_deref().unwrap_or(""));
        (p.native, p.sub_done) = (false, true);
        p.own = Some((key.clone(), "ara".into()));
        p.cue.clear();
        p.seen.clear();
        self.cues.entry(key.clone()).or_insert_with(|| Some(Rc::new(vec![])));
        let on = Arc::new(Mutex::new(true));
        p.ai = Some(Ai { on: on.clone(), key: key.clone(), todo: vec![], since: Instant::now(), busy: 0, wait: None, fails: 0 });
        let tx = self.tx.clone();
        m.read_ahead(on, move |c| { let key = key.clone(); let _ = tx.send(Box::new(move |a: &mut App| a.ai_read(&key, c))); crate::env::wake(); });
    }
    pub fn ai_stop(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if p.ai.take().is_some() && let Some(m) = &self.mpv { m.set("sub-delay", &p.sub_delay.to_string()); }
    }
    fn ai_read(&mut self, key: &str, c: Cue) {
        let known = self.cues.get(key).and_then(|v| v.as_ref()).is_some_and(|v| v.iter().any(|x| (x.at - c.at).abs() < 0.02));
        let Some(ai) = self.pl.as_mut().and_then(|p| p.ai.as_mut()).filter(|a| a.key == key && !known) else { return };
        if ai.todo.is_empty() { ai.since = Instant::now(); }
        ai.todo.push(c);
        self.tick_ai();
    }
    /// Sends what has been read in small bundles, the lines due next before the others.
    pub fn tick_ai(&mut self) {
        let Some(p) = &mut self.pl else { return };
        let (time, Some(ai)) = (p.time, &mut p.ai) else { return };
        if ai.todo.is_empty() || ai.busy >= 3 || ai.wait.is_some_and(|w| w > Instant::now()) || (ai.todo.len() < 25 && ai.since.elapsed().as_millis() < 200) { return }
        ai.todo.sort_by(|a, b| (a.at < time - 6.).cmp(&(b.at < time - 6.)).then(a.at.total_cmp(&b.at)));
        let n = ai.todo.len().min(30);
        let v: Vec<Cue> = ai.todo.drain(..n).collect();
        ai.busy += 1;
        ai.since = Instant::now();
        let key = ai.key.clone();
        self.spawn(async move { let r = translate(&v).await; Box::new(move |a: &mut App| a.ai_said(&key, v, r)) as Job });
    }
    fn ai_said(&mut self, key: &str, asked: Vec<Cue>, said: Option<Vec<Cue>>) {
        let mut tell = false;
        let mut put = said;
        if let Some(p) = self.pl.as_mut() && let Some(ai) = p.ai.as_mut().filter(|a| a.key == key) {
            ai.busy = ai.busy.saturating_sub(1);
            if put.is_some() { (ai.fails, ai.wait) = (0, None); } else {
                ai.fails += 1;
                ai.wait = Some(Instant::now() + Duration::from_secs((2 * ai.fails as u64).min(20)));
                tell = ai.fails == 3;
                // English is better than nothing for what is being said right now.
                let (now, later): (Vec<Cue>, Vec<Cue>) = asked.into_iter().partition(|c| ai.fails > 2 && c.at < p.time + 4.);
                ai.todo.extend(later);
                put = Some(now);
            }
        }
        if let Some(new) = put && let Some(Some(v)) = self.cues.get(key) {
            let mut v = (**v).clone();
            add(&mut v, new);
            self.cues.insert(key.into(), Some(Rc::new(v)));
        }
        if tell { self.say("خدمة الترجمة ما ترد، نعرض الإنجليزية لين ترجع"); }
        self.own_cue();
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(at: f64, s: &str) -> Cue { Cue { at, end: at + 2., text: s.into() } }
    #[test]
    fn sentences_over_lines() {
        let v = [c(0., "I was going"), c(2.1, "to the office."), c(5., "Yes."), c(7., "- Who?\n- me"), c(9.2, "and you"), c(20., "later on")];
        assert_eq!(groups(&v), vec![vec![0, 1], vec![2], vec![3], vec![4], vec![5]]);
        assert_eq!(flat("Hi\nthere"), "Hi there");
        assert_eq!(flat("- Hi\n- Yo"), "- Hi\n- Yo");
        assert_eq!(share("a b c d", &[10, 30]), ["a", "b c d"]);
        assert_eq!(share("a b", &[1, 90]), ["a", "b"]);
        assert_eq!(share("a", &[5, 5]), ["a", "a"]);
        let mut all = vec![c(1., "x"), c(5., "y")];
        add(&mut all, vec![c(3., "m"), c(5.01, "again"), c(0.5, "f")]);
        assert_eq!(all.iter().map(|c| c.text.as_str()).collect::<String>(), "fxmy");
    }
}
