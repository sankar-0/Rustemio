//! Turns the film's own English subtitle into Arabic while it plays. The lines are read ahead of the picture and keep
//! the times they have in the file, so the result needs no syncing.
use crate::{app::*, player::*, said::*, subs::Cue};
use std::{rc::Rc, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// Stands for the translation among the addresses of subtitle files.
pub const MARK: &str = "ai:";

pub struct Ai { on: Arc<Mutex<bool>>, key: String, todo: Vec<Cue>, since: Instant, busy: u8, wait: Option<Instant>, fails: u32,
    /// Lines still to be put into the words of the conversation, and when that may be asked for again.
    deep: Vec<Cue>, deep_at: Instant, deep_busy: bool, told: bool }
impl Drop for Ai { fn drop(&mut self) { *self.on.lock().unwrap_or_else(|e| e.into_inner()) = false; } }

impl App {
    /// The file's English subtitle, if its lines are text. Full ones before those that only cover signs.
    pub fn ai_track(&self) -> Option<i64> {
        let part = |t: &Track| { let n = t.title.to_lowercase(); t.forced || n.contains("forced") || n.contains("sign") || n.contains("song") };
        self.pl.as_ref()?.tracks.iter().filter(|t| t.kind == "sub" && t.ext.is_none() && same_lang(&t.lang, "eng") && !is_picture(&t.codec))
            .min_by_key(|t| (part(t), t.title.to_lowercase().contains("sdh"))).map(|t| t.id)
    }
    pub fn ai_start(&mut self) {
        let Some(id) = self.ai_track() else { return };
        self.ai_stop();
        let (Some(m), Some(p)) = (&self.mpv, &mut self.pl) else { return };
        m.set("sub-visibility", "no");
        m.set("sid", &id.to_string());
        // Another file of the same episode has other times.
        let key = format!("{MARK}{}:{}:{id}", p.want.as_deref().unwrap_or(""), p.current().unwrap_or_default());
        (p.native, p.sub_done) = (false, true);
        p.own = Some((key.clone(), "ara".into()));
        p.cue.clear();
        p.seen.clear();
        self.cues.entry(key.clone()).or_insert_with(|| Some(Rc::new(vec![])));
        let on = Arc::new(Mutex::new(true));
        p.ai = Some(Ai { on: on.clone(), key: key.clone(), todo: vec![], since: Instant::now(), busy: 0, wait: None, fails: 0, deep: vec![], deep_at: Instant::now(), deep_busy: false, told: false });
        if !self.read_sub(id, key) { self.ai_ask_engine(); }
    }
    /// For files whose index does not list the lines: the engine is walked through them ahead of the picture.
    pub fn ai_ask_engine(&mut self) {
        let (Some(m), Some(ai)) = (&self.mpv, self.pl.as_ref().and_then(|p| p.ai.as_ref())) else { return };
        let (on, key) = (ai.on.clone(), ai.key.clone());
        let tx = self.tx.clone();
        m.read_ahead(on, move |c| { let key = key.clone(); let _ = tx.send(Box::new(move |a: &mut App| a.ai_lines(&key, vec![c]))); crate::env::wake(); });
    }
    pub fn ai_stop(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if p.ai.is_some() { p.reader = None; }
        if p.ai.take().is_some() && let Some(m) = &self.mpv { m.set("sub-delay", &(p.sub_delay + self.cfg.sub_shift).to_string()); }
    }
    pub fn ai_lines(&mut self, key: &str, v: Vec<Cue>) {
        for c in v { if !c.text.trim().is_empty() { self.ai_read(key, c); } }
        self.tick_ai();
    }
    fn ai_read(&mut self, key: &str, c: Cue) {
        let known = self.cues.get(key).and_then(|v| v.as_ref()).is_some_and(|v| v.iter().any(|x| (x.at - c.at).abs() < 0.02));
        let Some(ai) = self.pl.as_mut().and_then(|p| p.ai.as_mut()).filter(|a| a.key == key && !known) else { return };
        if ai.todo.is_empty() { ai.since = Instant::now(); }
        if !self.cfg.ai_key.is_empty() { ai.deep.push(c.clone()); }
        ai.todo.push(c);
    }
    /// Sends what has been read in small bundles, the lines due next before the others.
    pub fn tick_ai(&mut self) {
        self.tick_deep();
        let Some(p) = &mut self.pl else { return };
        let (time, Some(ai)) = (p.time, &mut p.ai) else { return };
        if ai.todo.is_empty() || ai.busy >= 3 || ai.wait.is_some_and(|w| w > Instant::now()) || (ai.todo.len() < 25 && ai.since.elapsed().as_millis() < 200) { return }
        ai.todo.sort_by(|a, b| (a.at < time - 6.).cmp(&(b.at < time - 6.)).then(a.at.total_cmp(&b.at)));
        // A sentence is not cut in two between bundles.
        let mut n = 0;
        for g in groups(&ai.todo[..ai.todo.len().min(40)]) { if n >= 30 { break } n += g.len(); }
        let v: Vec<Cue> = ai.todo.drain(..n).collect();
        ai.busy += 1;
        ai.since = Instant::now();
        let key = ai.key.clone();
        self.spawn(async move { let r = translate(&v).await; Box::new(move |a: &mut App| a.ai_said(&key, v, r)) as Job });
    }
    /// The quick translation is on the screen first; this one replaces it, ahead of the picture.
    fn tick_deep(&mut self) {
        let Some(p) = &mut self.pl else { return };
        let (time, Some(ai)) = (p.time, &mut p.ai) else { return };
        // What was jumped over stays in the list, for when the user comes back to it.
        let due = ai.deep.iter().filter(|c| c.at > time - 1.).count();
        if due == 0 || ai.deep_busy || ai.deep_at > Instant::now() || (due < 40 && ai.since.elapsed().as_millis() < 500) { return }
        ai.deep.sort_by(|a, b| (a.at <= time - 1.).cmp(&(b.at <= time - 1.)).then(a.at.total_cmp(&b.at)));
        let n = due.min(40);
        let v: Vec<Cue> = ai.deep.drain(..n).collect();
        ai.deep_busy = true;
        // The free plan allows fifteen questions a minute.
        ai.deep_at = Instant::now() + Duration::from_millis(4500);
        let key = ai.key.clone();
        let old = self.cues.get(&key).and_then(|c| c.clone()).unwrap_or_default();
        let before: Vec<String> = old[..old.partition_point(|c| c.at < v[0].at - 0.02)].iter().rev().take(8).rev().map(|c| flat(&c.text)).collect();
        let (title, api) = (self.det.name.clone(), self.cfg.ai_key.clone());
        self.spawn(async move { let r = deep(&api, &title, &before, &v).await; Box::new(move |a: &mut App| a.deep_said(&key, v, r)) as Job });
    }
    fn deep_said(&mut self, key: &str, asked: Vec<Cue>, said: Result<Vec<Cue>, u16>) {
        let Some(p) = self.pl.as_mut() else { return };
        let time = p.time - p.sub_delay - self.cfg.sub_shift;
        let Some(ai) = p.ai.as_mut().filter(|a| a.key == key) else { return };
        ai.deep_busy = false;
        match said {
            Ok(new) => if let Some(Some(v)) = self.cues.get(key) {
                let mut v = (**v).clone();
                for c in new {
                    // A line is not changed while it is being read.
                    if c.at <= time && time < c.end { continue }
                    match v.iter_mut().find(|x| (x.at - c.at).abs() < 0.02) { Some(x) => x.text = c.text, None => add(&mut v, vec![c]) }
                }
                self.cues.insert(key.into(), Some(Rc::new(v)));
            },
            Err(code) => {
                eprintln!("gemini answered {code}");
                let bad = matches!(code, 400 | 401 | 403);
                ai.deep_at = Instant::now() + Duration::from_secs(if bad { 3600 } else { 20 });
                if !bad { ai.deep.extend(asked); }
                if bad && !std::mem::replace(&mut ai.told, true) { self.say("مفتاح Gemini مب صحيح"); }
            }
        }
        self.dirty = true;
    }
    pub fn save_ai_key(&mut self) {
        self.cfg.ai_key = self.texts.get(&Field::AiKey).cloned().unwrap_or_default().trim().to_string();
        self.save_cfg();
        self.focus = None;
        if self.cfg.ai_key.is_empty() { return self.say("تم الحفظ") }
        let k = self.cfg.ai_key.clone();
        self.spawn(async move {
            let r = deep(&k, "", &[], &[Cue { at: 0., end: 1., text: "Break a leg!".into() }]).await;
            Box::new(move |a: &mut App| a.say(match r { Ok(_) => "المفتاح شغّال، والترجمة صارت تفهم السياق", Err(400 | 401 | 403) => "مفتاح Gemini مب صحيح", _ => "ما قدرنا نتأكد من المفتاح الآن" })) as Job
        });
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
