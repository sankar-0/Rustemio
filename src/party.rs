//! Watching together: everybody plays their own source, and the room keeps them on the same second.
//! The room has one state that everyone holds a copy of; whoever changes it last has the say. Between changes one
//! member who is watching sets the time, and the others go a little faster or slower until they are level.
use stremio_core::types::{addon::{ResourcePath, ResourceRequest}, resource::{Stream, StreamSource}};
use crate::{app::*, gfx::*, icons, lang::pick, mpv::Mpv, player::{Menu, Phase}, relay::{self, Line, Seal}};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Instant};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Media { ty: String, id: String, video: String, title: String }
impl Media { fn same(&self, o: &Media) -> bool { self.id == o.id && self.video == o.video } }

/// The file the title was opened from, so that everyone has the same cut. A direct link is never passed on, as it may
/// belong to somebody's account: then only the file's name is, for the others to find it in their own list.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
struct Share { hash: String, file: Option<u16>, name: String, res: u32 }
impl Share {
    fn of(s: &Src) -> Share {
        let file = match &s.stream.source { StreamSource::Torrent { file_idx, .. } => *file_idx, _ => None };
        Share { hash: crate::race::hash_of(&s.stream).unwrap_or_default(), file, name: s.stream.behavior_hints.filename.clone().unwrap_or_default(), res: s.res }
    }
    fn stream(&self) -> Option<Stream> {
        if self.hash.len() != 40 || !self.hash.bytes().all(|b| b.is_ascii_hexdigit()) { return None }
        serde_json::from_value(serde_json::json!({ "infoHash": self.hash, "fileIdx": self.file })).ok()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct State {
    /// Number of the change and who made it: the higher one holds.
    rev: u64, by: u64,
    media: Option<Media>, src: Option<Share>, play: bool, pos: f64, speed: f64,
    host: u64, lock: bool,
    /// Members nobody waits for any more.
    past: Vec<u64>,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Here { Away, Busy, Watching }
#[derive(Serialize, Deserialize, Debug)]
struct Packet { id: u64, seq: u64, name: String, #[serde(default)] avatar: u8, #[serde(default)] avatar_url: String, rtt: f64, here: Here, run: bool, st: State, said: Vec<(u64, String)>, bye: bool }

struct Member { id: u64, name: String, avatar: u8, avatar_url: String, here: Here, seen: Instant }
#[derive(Clone)]
pub struct Said { pub by: u64, pub name: String, pub text: String, pub at: Instant, no: u64 }

pub struct Room {
    pub code: String, me: u64, no: u64, line: Option<Line>, seal: Option<Seal>,
    st: State, anchor: Instant, run: bool, here: Here,
    /// This member opened the title and knows where it goes on from; the others wait for that.
    opener: bool,
    /// The room's title is being opened here, since when.
    joining: Option<Instant>,
    /// Waiting for the source the others have, and whether that is what plays here.
    pending: bool, shared: bool,
    /// The room's title was open here, and since when nobody has it open any more.
    was: bool, idle: Option<Instant>,
    /// Told of a title by someone who does not have it open: it is opened once there is a member who does.
    owed: bool,
    /// The room ended the title while it was being opened or played here: then it is this member's to start again.
    lost: bool,
    last: Option<Media>, members: Vec<Member>, seqs: HashMap<u64, u64>, seq: u64, sent: Instant, flying: Vec<(u64, Instant)>,
    rtt: f64, heard: Option<Instant>, since: Instant, pushed: Instant, sought: Instant, nudge: f64,
    pub chat: Vec<Said>, pub unread: usize, mine: Vec<(u64, String, Instant)>,
}

impl State {
    fn beats(&self, o: &State) -> bool { (self.rev, self.by) > (o.rev, o.by) }
}
/// Speed for someone `d` seconds ahead of the room: left alone when level, and let go only once really level.
fn pace(d: f64, now: f64) -> f64 {
    if d.abs() < 0.04 || (now == 1. && d.abs() < 0.12) { 1. } else { 1. - (d * 0.3).clamp(-0.12, 0.12) }
}
fn clean(s: &str, n: usize) -> String { s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_string() }

impl Room {
    fn at(&self) -> f64 { self.st.pos + if self.run { self.anchor.elapsed().as_secs_f64() * self.st.speed } else { 0. } }
    fn set_at(&mut self, t: f64) { (self.st.pos, self.anchor) = (t.max(0.), Instant::now()); }
    fn name_of(&self, id: u64) -> Option<String> { self.members.iter().find(|m| m.id == id).map(|m| m.name.clone()) }
    fn host_here(&self) -> bool { self.st.host == self.me || self.members.iter().any(|m| m.id == self.st.host) }
    /// Whether `id` may change what everyone sees.
    fn may(&self, id: u64) -> bool { !self.st.lock || id == self.st.host || !self.host_here() }
    pub fn member_names(&self) -> Vec<String> { self.members.iter().map(|x| x.name.clone()).collect() }
    pub fn count(&self) -> usize { self.members.len() + 1 }
    fn waits_for(&self) -> Vec<String> {
        let mut v: Vec<String> = self.members.iter().filter(|m| m.here == Here::Busy && !self.st.past.contains(&m.id)).map(|m| m.name.clone()).collect();
        if self.here == Here::Busy && !self.st.past.contains(&self.me) { v.push(String::new()); }
        v
    }
    /// Whose clock counts: the host's, or the first by number of those watching.
    fn leader(&self) -> Option<u64> {
        let on = self.members.iter().filter(|m| m.here == Here::Watching).map(|m| m.id).chain((self.here == Here::Watching).then_some(self.me));
        on.min_by_key(|i| (*i != self.st.host, *i))
    }
    /// Nobody has the title open. Whoever closes it last ends it for the room at once; where that one just vanished, the
    /// others do so after a while.
    fn over(&mut self, open: bool) -> bool {
        let idle = self.st.media.is_some() && !open && self.joining.is_none() && self.members.iter().all(|m| m.here == Here::Away);
        if !idle { self.idle = None; return false }
        let since = *self.idle.get_or_insert_with(Instant::now);
        self.may(self.me) && since.elapsed().as_millis() > if self.was { 1500 } else { 20_000 }
    }
    fn clear(&mut self) {
        (self.st.media, self.st.src, self.st.play) = (None, None, true);
        self.st.past.clear();
        (self.opener, self.was, self.idle, self.owed, self.pending, self.shared) = (false, false, None, false, false, false);
        self.set_at(0.);
    }
    pub fn linked(&self) -> bool { self.heard.is_some_and(|t| t.elapsed().as_secs() < 9) }
    fn send(&mut self, name: &str, avatar: u8, avatar_url: &str, bye: bool) {
        // Goes on counting after a restart.
        self.seq = (self.seq + 1).max(chrono::Utc::now().timestamp_millis() as u64);
        self.sent = Instant::now();
        self.mine.retain(|m| m.2.elapsed().as_secs() < 40);
        let st = State { pos: self.at(), ..self.st.clone() };
        let said = self.mine.iter().rev().take(4).rev().map(|m| (m.0, m.1.clone())).collect();
        let p = Packet { id: self.me, seq: self.seq, name: name.into(), avatar, avatar_url: avatar_url.into(), rtt: self.rtt, here: self.here, run: self.run, st, said, bye };
        if let (Some(l), Some(s)) = (&self.line, &self.seal) && let Some(m) = serde_json::to_vec(&p).ok().and_then(|j| s.close(&j)) {
            l.send(m);
            self.flying.push((self.seq, self.sent));
            if self.flying.len() > 20 { self.flying.remove(0); }
        }
    }
}

impl App {
    fn party_name(&self) -> String { Some(clean(&self.profile_name(), 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| pick("ضيف", "Guest").into()) }
    pub fn party_open_ui(&mut self) {
        self.texts.remove(&Field::PartyCode);
        self.modal = Modal::Party;
        if self.party.is_none() { self.focus = Some(Field::PartyCode); }
    }
    /// Opens a room, or enters one by its code.
    pub fn party_start(&mut self, code: Option<String>) {
        if self.cfg.party_id == 0 { self.cfg.party_id = relay::random_id(); self.save_cfg(); }
        self.party_leave();
        self.focus = None;
        let (me, no, now) = (self.cfg.party_id, relay::random_id(), Instant::now());
        let new = code.is_none();
        let code = code.unwrap_or_else(relay::new_code);
        let mut st = State { rev: new as u64, by: me * new as u64, media: None, src: None, play: true, pos: 0., speed: 1., host: me * new as u64, lock: false, past: vec![] };
        let cur = self.party_media();
        // Whoever opens a room while watching brings the film along.
        if new && let Some(p) = &self.pl && cur.is_some() { (st.media, st.pos, st.play, st.speed) = (cur.clone(), p.place(), !p.paused || p.phase != Phase::Playing, p.speed); st.src = p.source().map(Share::of); }
        let opener = st.media.is_some() && self.pl.as_ref().is_some_and(|p| p.phase != Phase::Playing);
        self.party = Some(Room { code: code.clone(), me, no, line: None, seal: None, st, anchor: now, run: false, here: Here::Away, opener, joining: None, pending: false, shared: false, was: false, idle: None, owed: false, lost: false, last: cur, members: vec![], seqs: HashMap::new(), seq: 0, sent: now, flying: vec![], rtt: 0.2, heard: None, since: now, pushed: now, sought: now, nudge: 1., chat: vec![], unread: 0, mine: vec![] });
        let tx = self.tx.clone();
        self.spawn(async move {
            let seal = tokio::task::spawn_blocking(move || Seal::new(&code)).await.ok().flatten();
            Box::new(move |a: &mut App| {
                let Some(r) = a.party.as_mut().filter(|r| r.no == no) else { return };
                let Some(s) = seal else { a.party = None; return a.say("ما قدرنا نفتح الغرفة") };
                (r.line, r.seal) = (Some(Line::new(s.clone(), tx, |a, m, at, no| a.party_got(m, at, no), no)), Some(s));
            }) as Job
        });
    }
    pub fn party_leave(&mut self) {
        let (name, av) = (self.party_name(), self.cfg.avatar);
        let Some(mut r) = self.party.take() else { return };
        r.send(&name, av, &self.cfg.avatar_url, true);
        if let Some(p) = &self.pl && r.nudge != 1. && let Some(m) = &self.mpv { m.set("speed", &p.speed.to_string()); }
        // Nobody is waited for any more.
        if self.pl.as_ref().is_some_and(|p| p.phase == Phase::Playing && p.paused && !p.asking) && r.st.play && !r.run { self.set_paused(false); }
        self.dirty = true;
    }
    /// Whether this member may skip for everyone.
    pub fn party_free(&self) -> bool { !self.party_on() || self.party.as_ref().is_some_and(|r| r.may(r.me)) }
    fn party_send(&mut self) { let (n, av) = (self.party_name(), self.cfg.avatar); if let Some(r) = &mut self.party { r.send(&n, av, &self.cfg.avatar_url, false); } }
    /// What plays here, as others can open it too: trailers and pasted links are not.
    fn party_media(&self) -> Option<Media> {
        let p = self.pl.as_ref()?;
        let video = p.want.clone().filter(|w| !w.is_empty())?;
        if p.source().is_some_and(|s| s.req.is_none()) { return None }
        Some(Media { ty: self.det.ty.clone(), id: self.det.id.clone(), video, title: self.det.name.clone() })
    }
    /// The room's own title is open here.
    pub fn party_on(&self) -> bool { self.party.as_ref().is_some_and(|r| r.st.media.as_ref().zip(self.party_media().as_ref()).is_some_and(|(a, b)| a.same(b))) }
    /// Second that `video` starts from when the room is already watching it.
    pub fn party_from(&self, video: &str) -> Option<f64> {
        let r = self.party.as_ref().filter(|r| !r.opener && r.st.media.as_ref().is_some_and(|m| m.video == video && m.id == self.det.id))?;
        let t = r.at();
        Some(if t > 5. { t - 3. } else { 0. })
    }
    /// A change by the user, passed on to everyone. False when it may not be made.
    pub fn party_do(&mut self, f: impl FnOnce(&mut PartyChange)) -> bool {
        if !self.party_on() { return true }
        let r = self.party.as_mut().unwrap();
        if !r.may(r.me) { self.say("التحكم عند صاحب الغرفة"); return false }
        // Still finding its own place: nothing to tell yet.
        if r.opener { return true }
        let mut c = PartyChange { play: r.st.play, pos: r.at(), speed: r.st.speed };
        f(&mut c);
        r.set_at(c.pos);
        (r.st.play, r.st.speed) = (c.play, c.speed);
        self.party_changed();
        true
    }
    fn party_changed(&mut self) {
        let Some(r) = &mut self.party else { return };
        (r.st.rev, r.st.by) = (r.st.rev + 1, r.me);
        self.party_send();
        self.dirty = true;
    }
    /// Pausing and going on in a room: what counts is what the room does, as this member may only be waiting.
    pub fn party_pause(&mut self) -> bool {
        if !self.party_on() || self.party.as_ref().is_some_and(|r| r.opener) { return false }
        if self.party_do(|c| c.play = !c.play) { self.party_tick(); }
        true
    }
    pub fn party_go_on(&mut self) {
        let Some(r) = &mut self.party else { return };
        if !r.may(r.me) { return self.say("التحكم عند صاحب الغرفة") }
        let busy: Vec<u64> = r.members.iter().filter(|m| m.here == Here::Busy).map(|m| m.id).collect();
        let t = r.at();
        r.set_at(t);
        for i in busy { if !r.st.past.contains(&i) { r.st.past.push(i); } }
        self.party_changed();
    }
    fn party_lock(&mut self) {
        if let Some(r) = self.party.as_mut().filter(|r| r.st.host == r.me) { r.st.lock = !r.st.lock; let t = r.at(); r.set_at(t); self.party_changed(); }
    }
    pub fn party_say(&mut self) {
        let s = clean(&self.texts.remove(&Field::PartyChat).unwrap_or_default(), 300);
        let name = self.party_name();
        let Some(r) = self.party.as_mut().filter(|_| !s.is_empty()) else { return };
        let no = (chrono::Utc::now().timestamp_millis() as u64).max(r.mine.last().map_or(0, |m| m.0 + 1));
        r.mine.push((no, s.clone(), Instant::now()));
        r.chat.push(Said { by: r.me, name, text: s, at: Instant::now(), no });
        self.scrolls.remove("party");
        self.party_send();
    }
    /// Opens the room's title here.
    fn party_follow(&mut self) {
        let Some(m) = self.party.as_ref().and_then(|r| r.st.media.clone()) else { return };
        if self.party_on() { return }
        self.close_player();
        eprintln!("party: follows {}", m.title);
        self.modal = Modal::None;
        if let Some(r) = &mut self.party { (r.joining, r.last, r.opener) = (Some(Instant::now()), Some(m.clone()), false); (r.pending, r.shared) = (self.cfg.party_same, false); }
        self.open(&m.ty, &m.id, Some(m.video), !self.cfg.party_same);
        self.dirty = true;
    }
    /// Opens the source the others have, or the best one here when that cannot be had.
    fn party_source(&mut self) {
        let Some(r) = &mut self.party else { return };
        let Some(m) = r.st.media.clone().filter(|m| m.id == self.det.id) else { r.pending = false; return };
        let secs = r.joining.map_or(99., |t| t.elapsed().as_secs_f32());
        let Some(s) = r.st.src.clone() else { if secs > 12. { r.pending = false; self.play_party(m.video, None); } return };
        if !self.det.ready && secs < 6. { return }
        let mine = self.det.srcs.iter().filter(|x| x.playable && x.req.is_some()).find(|x| if s.hash.is_empty() { !s.name.is_empty() && x.stream.behavior_hints.filename.as_ref() == Some(&s.name) } else { let o = Share::of(x); o.hash == s.hash && (o.file == s.file || s.file.is_none()) }).cloned();
        // Only a name to go by: the add-ons may still be answering.
        if mine.is_none() && s.hash.is_empty() && !s.name.is_empty() && secs < 7. && (self.det.pending > 0 || self.det.addons_asked == 0) { return }
        let found = mine.or_else(|| {
            let base = self.det.srcs.iter().find_map(|x| x.req.as_ref().map(|r| r.base.clone())).or_else(|| url::Url::parse("https://v3-cinemeta.strem.io/manifest.json").ok())?;
            let req = ResourceRequest::new(base, ResourcePath::without_extra("stream", &m.ty, &m.video));
            Some(Src { stream: s.stream()?, req: Some(req), addon: String::new(), title: s.name.clone(), desc: String::new(), score: 900., playable: true, res: s.res, tongue: 0, thin: false })
        });
        if let Some(r) = &mut self.party { (r.pending, r.shared, r.joining) = (false, found.is_some(), Some(Instant::now())); }
        eprintln!("party: same source {}", found.is_some());
        self.play_party(m.video, found);
    }
    fn play_party(&mut self, video: String, s: Option<Src>) {
        self.close_player();
        self.show_src = false;
        match s { Some(s) => { let at = self.party.as_ref().map_or(0., |r| r.at()).max(0.01); self.play_from(s, Some(video), at) } None => self.play(Some(video)) }
    }

    fn party_got(&mut self, m: Option<Vec<u8>>, at: Instant, no: u64) {
        if self.party.as_ref().is_none_or(|r| r.no != no) { return }
        let Some(p) = m else { return self.party_send() };
        let Ok(p) = serde_json::from_slice::<Packet>(&p) else { return };
        let r = self.party.as_mut().unwrap();
        if p.id == r.me {
            // Our own, back from the relay: that tells how long the way is.
            if let Some(i) = r.flying.iter().position(|f| f.0 == p.seq) {
                let d = at.saturating_duration_since(r.flying[i].1).as_secs_f64();
                r.flying.drain(..=i);
                r.rtt = if r.heard.is_none() { d } else { r.rtt * 0.7 + d * 0.3 };
                r.heard = Some(at);
            }
            return;
        }
        // Everything comes twice, once from each relay.
        if r.seqs.get(&p.id).is_some_and(|s| p.seq <= *s) { return }
        r.seqs.insert(p.id, p.seq);
        self.dirty = true;
        let name = Some(clean(&p.name, 24)).filter(|n| !n.is_empty()).unwrap_or_else(|| pick("ضيف", "Guest").into());
        if p.bye {
            if r.members.iter().any(|m| m.id == p.id) { r.members.retain(|m| m.id != p.id); self.say(pick(format!("{name} طلع من الغرفة"), format!("{name} left the party"))); }
            return;
        }
        let fresh = !r.members.iter().any(|m| m.id == p.id);
        if fresh {
            if r.members.len() >= 30 { return }
            r.members.push(Member { id: p.id, name: name.clone(), avatar: p.avatar, avatar_url: String::new(), here: p.here, seen: at });
        }
        let m = r.members.iter_mut().find(|m| m.id == p.id).unwrap();
        (m.name, m.avatar, m.avatar_url, m.here, m.seen) = (name.clone(), p.avatar, if crate::friends::safe_picture(&p.avatar_url) { p.avatar_url } else { String::new() }, p.here, at);
        for (no, text) in p.said.iter().take(4) {
            let text = clean(text, 300);
            if text.is_empty() || r.chat.iter().any(|c| c.by == p.id && c.no >= *no) { continue }
            r.chat.push(Said { by: p.id, name: name.clone(), text, at: Instant::now(), no: *no });
            if r.chat.len() > 200 { r.chat.remove(0); }
            r.unread += 1;
        }
        // Where the sender is by now.
        let late = ((r.rtt + p.rtt.clamp(0., 3.)) / 2.).clamp(0., 3.) + at.elapsed().as_secs_f64();
        let mut st = p.st;
        if !st.pos.is_finite() || !st.speed.is_finite() { return }
        st.speed = st.speed.clamp(0.25, 3.);
        let pos = st.pos.max(0.) + if p.run { late * st.speed } else { 0. };
        let mut note = None;
        if st.beats(&r.st) {
            if r.st.lock && st.by != r.st.host && r.host_here() { if fresh { self.party_send(); } return }
            let old = std::mem::replace(&mut r.st, st);
            r.set_at(pos);
            r.opener = false;
            let by = r.name_of(r.st.by);
            let other = r.st.media.as_ref().is_some_and(|m| old.media.as_ref().is_none_or(|o| !o.same(m)));
            if let Some(n) = by.filter(|_| old.rev > 0) {
                note = if r.st.media.is_none() { None } else if other { let t = r.st.media.as_ref().unwrap().title.clone(); Some(pick(format!("{n} شغّل {t}"), format!("{n} started {t}"))) }
                    else if old.play != r.st.play { Some(if r.st.play { pick(format!("{n} كمّل"), format!("{n} resumed")) } else { pick(format!("{n} وقّف"), format!("{n} paused")) }) }
                    else if (r.st.pos - old.pos).abs() > 3. && r.st.speed == old.speed && (r.st.pos - (old.pos + if r.run { r.anchor.elapsed().as_secs_f64() } else { 0. })).abs() > 3. && r.st.past == old.past && r.st.lock == old.lock { let c = crate::player::clock(pos); Some(pick(format!("{n} انتقل إلى {c}"), format!("{n} jumped to {c}"))) }
                    else { None };
            }
            // The one who opened it had to take another source.
            else if self.cfg.party_same && r.st.src.is_some() && r.st.src != old.src && r.st.by != r.me { (r.pending, r.joining) = (true, Some(Instant::now())); }
            if other || self.party.as_ref().is_some_and(|r| r.st.media.is_none()) { let r = self.party.as_mut().unwrap(); (r.owed, r.was, r.idle, r.lost) = (other, false, None, !other && r.last.is_some() && r.last == old.media); }
        } else if (st.rev, st.by) == (r.st.rev, r.st.by) && p.here == Here::Watching && r.leader() == Some(p.id) && p.run == r.run && (pos - r.at()).abs() > 0.05 { r.set_at(pos); }
        // A room keeps what was last watched in it: somebody who comes in later is only taken along when it is still on.
        if p.here != Here::Away && self.party.as_mut().is_some_and(|r| std::mem::take(&mut r.owed)) { self.party_follow(); }
        if let Some(n) = note { self.say(n); }
        if fresh { if self.party.as_ref().is_some_and(|r| r.since.elapsed().as_secs() > 3) { self.say(pick(format!("{name} دخل الغرفة"), format!("{name} joined the party"))); } self.party_send(); }
    }

    pub fn party_tick(&mut self) {
        // For measuring: RUSTEMIO_PARTY="new" opens a room, a code enters one.
        if self.t0.elapsed().as_millis() > 1500 && !std::mem::replace(&mut self.party_asked, true) && let Ok(c) = std::env::var("RUSTEMIO_PARTY") { self.party_start(relay::find_code(&c)); if let Some(r) = &self.party { eprintln!("party code {}", r.code); } }
        // RUSTEMIO_CLOSE="30" closes the player after that many seconds.
        if self.pl.is_some() && !self.party_shut && std::env::var("RUSTEMIO_CLOSE").ok().and_then(|s| s.parse().ok()).is_some_and(|s| self.t0.elapsed().as_secs() > s) { self.party_shut = true; eprintln!("party: closed here"); self.close_player(); }
        if self.party.is_none() { return }
        if !self.cfg.party { return self.party_leave() }
        let (cur, on) = (self.party_media(), self.party_on());
        let failed = self.pl.as_ref().is_some_and(|p| matches!(p.phase, Phase::Failed(_)));
        let open = self.pl.is_some();
        let r = self.party.as_mut().unwrap();
        if on { r.was = true; }
        r.members.retain(|m| m.seen.elapsed().as_secs() < 12);
        // Something else was opened here: the room goes along.
        if cur.is_some() && (r.lost && !failed && r.may(r.me) || !cur.as_ref().zip(r.last.as_ref()).is_some_and(|(a, b)| a.same(b))) {
            r.last = cur.clone();
            r.lost = false;
            if !on && r.joining.is_none() {
                if r.may(r.me) {
                    (r.st.media, r.st.play, r.opener) = (cur, true, true);
                    r.st.past.clear();
                    r.st.src = None;
                    (r.pending, r.shared) = (false, false);
                    r.set_at(0.);
                    r.here = Here::Busy;
                    self.party_changed();
                } else { self.say("صاحب الغرفة هو اللي يختار، وأنت تتابع هذا لحالك"); }
                return;
            }
        }
        if cur.is_none() { r.last = None; }
        if r.over(open && (on || cur.is_none())) { eprintln!("party: the title is over"); r.clear(); self.party_changed(); return }
        if r.pending { return self.party_source() }
        // What the others have does not come in here.
        if on && r.shared && let Some(p) = &self.pl {
            if p.phase == Phase::Playing { r.shared = false; }
            else if matches!(p.phase, Phase::Failed(_)) || r.joining.is_some_and(|t| t.elapsed().as_secs() > if p.flow.is_none_or(|f| f < 50e3) { 9 } else { 25 }) { r.shared = false; if let Some(v) = p.want.clone() { eprintln!("party: own source"); self.play_party(v, None); } return }
        }
        if (on && !r.shared) || r.joining.is_some_and(|t| t.elapsed().as_secs() > 60) { r.joining = None; }
        let dragging = self.dragging();
        let r = self.party.as_mut().unwrap();
        let here = match &self.pl {
            Some(p) if on => match p.phase {
                Phase::Failed(_) => Here::Away,
                Phase::Playing if p.stalled(dragging) => Here::Busy,
                Phase::Playing => Here::Watching,
                _ => Here::Busy,
            },
            _ if r.joining.is_some() => Here::Busy,
            _ => Here::Away,
        };
        let changed = std::mem::replace(&mut r.here, here) != here;
        if on && r.opener && let Some(s) = self.pl.as_ref().and_then(|p| p.source()).map(Share::of) && r.st.src.as_ref() != Some(&s) { r.st.src = Some(s); self.party_changed(); }
        let r = self.party.as_mut().unwrap();
        if on && r.opener && here == Here::Watching && let Some(p) = &self.pl {
            // Found its place; from here on the room has a time.
            r.opener = false;
            r.st.speed = p.speed;
            r.set_at(p.place().max(p.resume));
            self.party_changed();
        } else if changed { self.party_send(); }
        let r = self.party.as_mut().unwrap();
        let run = r.st.play && r.st.media.is_some() && r.waits_for().is_empty() && !r.opener;
        if run != r.run { let t = r.at(); r.set_at(t); r.run = run; self.dirty = true; }
        if r.sent.elapsed().as_millis() > if r.st.media.is_some() { 2000 } else { 4000 } { self.party_send(); }
        if self.party.as_ref().is_some_and(|r| r.chat.last().is_some_and(|c| c.at.elapsed().as_secs() < 9)) { self.dirty = true; }
        if on { self.party_keep(dragging); }
    }
    /// Keeps the player here on the room's second.
    fn party_keep(&mut self, dragging: bool) {
        let Some(r) = &mut self.party else { return };
        let Some(p) = &mut self.pl else { return };
        if r.opener { return }
        if p.phase != Phase::Playing { p.start_at(r.at()); return }
        let time = self.mpv.as_ref().and_then(|m: &Mpv| m.ask("time-pos")).and_then(|t| t.parse::<f64>().ok()).unwrap_or(p.time);
        if p.speed != r.st.speed { p.speed = r.st.speed; r.nudge = 0.; }
        if p.paused == r.run && r.pushed.elapsed().as_millis() > 250 {
            r.pushed = Instant::now();
            let stop = !r.run;
            return self.set_paused(stop);
        }
        if dragging || p.seek_to.is_some() || r.here != Here::Watching { return }
        let (t, d) = (r.at(), time - r.at());
        let end = p.length() > 0. && t > p.length() - 3.;
        if d.abs() > if r.run { 1.3 } else { 0.4 } {
            if r.sought.elapsed().as_millis() > 1500 && !end { r.sought = Instant::now(); let ahead = if r.run { 0.2 } else { 0. }; eprintln!("party: {d:+.2} s off, jump to {t:.2}"); self.seek_quiet(t + ahead); }
            return;
        }
        if !r.run { return }
        let want = if r.leader() == Some(r.me) {
            // The one who sets the time just plays.
            if d.abs() > 0.03 { r.set_at(time); }
            1.
        } else { pace(d, r.nudge) };
        if std::env::var_os("RUSTEMIO_TEST").is_some() && r.sent.elapsed().as_millis() < 150 { eprintln!("party: at {} {time:.3}, {d:+.3} s off, pace {want:.3}, way {:.0} ms", chrono::Utc::now().timestamp_millis(), r.rtt * 1000.); }
        if (want - r.nudge).abs() > 0.004 || (want == 1. && r.nudge != 1.) { r.nudge = want; let v = p.speed * want; if let Some(m) = &self.mpv { m.set("speed", &format!("{v:.3}")); } }
    }

    // ------------------------------------------------------------ interface

    fn party_status(&self, i: Option<usize>) -> &'static str {
        let r = self.party.as_ref().unwrap();
        match i.map_or(r.here, |i| r.members[i].here) { Here::Busy => "يحمّل", Here::Watching if !r.st.play => "موقّف", Here::Watching => "يتابع", Here::Away => "في الغرفة" }
    }
    fn party_copy(&mut self) {
        let Some(r) = &self.party else { return };
        let c = relay::show_code(&r.code);
        let s = pick(format!("تعال نتابع سوا في Rustemio. كود الغرفة: {c}"), format!("Watch with me in Rustemio. Party code: {c}"));
        if crate::copy_text(&s) { self.say("تم نسخ الدعوة"); }
    }
    pub fn party_enter(&mut self) {
        match relay::find_code(self.texts.get(&Field::PartyCode).map_or("", |s| s)) {
            Some(c) => self.party_start(Some(c)),
            None => self.say("الكود ناقص أو فيه خطأ"),
        }
    }
    pub fn party_height(&self) -> f32 {
        let invite_h = if self.party_invite_open {
            44. + (self.friends.list.len().clamp(1, 4) as f32 * 52.)
        } else { 0. };
        invite_h + match &self.party {
            None => 476.,
            Some(r) => 356. + r.count().min(5) as f32 * 40. + if r.st.media.is_some() { 48. } else { 0. },
        }
    }
    pub fn party_modal(&mut self, b: R) {
        let i = r(b.x + 36., b.y, b.w - 72., b.h);
        let half = (i.w - 12.) / 2.;

        // At least six places, one of them always free, until the row is full.
        let named = self.party_faces((i.x + i.w / 2., b.y + 104.), 66., 46., i.w, 6);
        self.g.text("نتابع سوا", r(i.x, b.y + 20., i.w, 40.), t(27., W::Black, HI.a(1. - named)).center());

        // Expandable Friend Invite Picker when user clicks '+'
        let mut dy = 0f32;
        if self.party_invite_open {
            let flist = self.friends.list.clone();
            let panel_h = 34. + (flist.len().clamp(1, 4) as f32 * 52.);
            let pb = r(i.x, b.y + 148., i.w, panel_h);
            self.g.fill(pb, 14., C(0xffffff, 0.055));
            self.g.text("دعوة الأصدقاء", r(pb.x + 14., pb.y + 6., pb.w - 28., 22.), t(14., W::Black, ACC));
            if flist.is_empty() {
                self.g.text("ما عندك أصدقاء مضافين للحين", r(pb.x + 14., pb.y + 34., pb.w - 28., 44.), t(13.5, W::Medium, DIM).center().mid());
            } else {
                let area = r(pb.x, pb.y + 30., pb.w, pb.h - 32.);
                let mut py = area.y + 2. - self.scroll("invite", area, flist.len() as f32 * 52., false);
                self.clip(area);
                for f in flist {
                    if py + 52. < area.y || py > area.bottom() { py += 52.; continue }
                    let live = self.friends.live.get(&f.code).cloned().unwrap_or_default();
                    let name = if !live.name.is_empty() { live.name.clone() } else { f.name.clone() };
                    let av = if live.seen.is_some() { live.avatar } else { f.avatar };
                    let row = r(pb.x + 8., py, pb.w - 16., 46.);
                    self.g.fill(row, 10., C(0xffffff, 0.04));
                    crate::friends::draw_avatar(&self.g, &mut self.img, r(row.right() - 42., row.y + 7., 32., 32.), av, if live.seen.is_some() { &live.avatar_url } else { &f.avatar_url }, &name, Some(live.online), false);
                    self.g.text(&name, r(row.x + 92., row.y + 11., row.w - 142., 24.), t(14.5, W::Bold, HI).verbatim());
                    let fc = f.code.clone();
                    self.button(r(row.x + 8., row.y + 7., 76., 32.), "", "دعوة", true, move |a| {
                        a.invite_friend_to_party(fc.clone());
                    });
                    py += 52.;
                }
                self.unclip();
            }
            dy = panel_h + 10.;
        }

        if self.party.is_none() {
            self.g.text("انضم لغرفة نتابع سوا", r(i.x, b.y + 150. + dy, i.w, 34.), t(23., W::Black, HI).center());
            self.g.text("أدخل كود الغرفة اللي أرسله لك خويك", r(i.x, b.y + 186. + dy, i.w, 24.), t(14.5, W::Medium, MUTED).body().center());

            // Segmented underline code slots (10 characters: 5 + 5), clicking focuses Field::PartyCode.
            let raw_code: String = self.texts.get(&Field::PartyCode).map(|s| s.as_str()).unwrap_or("")
                .chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).take(10).collect();
            let chars: Vec<char> = raw_code.chars().collect();
            let on_code = self.focus == Some(Field::PartyCode);
            let slot_area = r(i.x, b.y + 224. + dy, i.w, 52.);
            let gap = 7.;
            let mid_gap = 12.;
            let sw = (i.w - 9. * gap - mid_gap) / 10.;
            // Draw slots left-to-right regardless of RTL mirroring so English codes read naturally.
            let m = self.g.mirror(None);
            let mut sx = slot_area.x;
            for idx in 0..10 {
                if idx == 5 { sx += mid_gap; }
                let sr = r(sx, slot_area.y, sw, 46.);
                let active = on_code && idx == chars.len().min(9);
                let filled = idx < chars.len();
                self.g.fill(r(sr.x, sr.bottom() - 3., sr.w, 3.), 1.5, if active { ACC } else if filled { C(0xffffff, 0.55) } else { C(0xffffff, 0.2) });
                if let Some(&ch) = chars.get(idx) {
                    self.g.text(&ch.to_string(), sr, t(22., W::Black, HI).center().mid().verbatim());
                } else if active {
                    self.g.fill(r(sr.x + sr.w / 2. - 1., sr.y + 10., 2., 24.), 1., ACC);
                }
                sx += sw + gap;
            }
            self.g.mirror(m);
            self.hit(slot_area, |a| { a.focus = Some(Field::PartyCode); a.sel_all = false; });

            let can_join = chars.len() >= 10;
            self.button(r(i.x, b.y + 292. + dy, i.w, 50.), "", "ادخل", can_join, |a| a.party_enter());
            self.button(r(i.x, b.y + 352. + dy, i.w, 46.), icons::PARTY, "سوّ غرفة جديدة", !can_join, |a| a.party_start(None));

            self.g.text("الدردشة والأسماء واللي تتابعونه كله مشفّر بالكود", r(i.x, b.y + 412. + dy, i.w, 38.), t(13., W::Medium, DIM).body().center().lines(2));
            return;
        }

        let r0 = self.party.as_ref().unwrap();
        let (code, linked, slow, host, lock, media) = (relay::show_code(&r0.code), r0.linked(), r0.since.elapsed().as_secs() > 15, r0.st.host == r0.me, r0.st.lock, r0.st.media.clone());
        let alone = r0.members.is_empty();
        self.g.text(&code, r(i.x, b.y + 148. + dy, i.w, 46.), t(34., W::Black, HI).center().verbatim());
        let s = if !linked { if slow { "ما قدرنا نتصل. تأكد من النت، ونحاول مرة ثانية" } else { "نتصل بالغرفة" } } else if alone { if host { "أرسل الكود لأخوياك، وشغّل أي فلم أو حلقة" } else { "ما فيه أحد في الغرفة للحين" } } else { "أي فلم أو حلقة تشغّلها تنفتح عندكم كلكم" };
        self.g.text(s, r(i.x, b.y + 196. + dy, i.w, 24.), t(14., W::Medium, MUTED).body().center());
        self.button(r(i.x + half + 12., b.y + 228. + dy, half, 44.), "", "انسخ الدعوة", true, |a| a.party_copy());
        let web_lbl = match &self.web_party {
            Some(w) if w.public_url.is_some() => "نسخ رابط الويب",
            Some(w) if w.failed() => "حاول مرة ثانية",
            Some(_) => "جاري تجهيز الرابط…",
            None => "رابط للمتصفح (Web)",
        };
        self.button(r(i.x, b.y + 228. + dy, half, 44.), icons::GLOBE, web_lbl, false, |a| a.start_web_party());
        let mut y = b.y + 284. + dy;
        y = self.party_people(i.x, y, i.w, 5);
        if let Some(m) = media {
            self.g.icon(icons::FILM, i.right() - 14., y + 20., 20., MUTED, false);
            self.g.text(&m.title, r(i.x + 170., y, i.w - 206., 40.), t(15.5, W::Bold, HI).mid());
            if !self.party_on() { self.button(r(i.x, y + 1., 160., 38.), icons::PLAY, "ادخل معهم", true, |a| a.party_follow()); }
            y += 48.;
        }
        y += 6.;
        if host { self.button(r(i.x + half + 12., y, half, 44.), icons::LOCK, if lock { "افتح التحكم للكل" } else { "التحكم لي أنا بس" }, false, |a| a.party_lock()); }
        self.button(r(i.x, y, if host { half } else { i.w }, 44.), "", "اطلع من الغرفة", false, |a| { a.web_party = None; a.party_invite_open = false; a.party_leave(); a.modal = Modal::None; });
    }
    pub fn party_web_say(&mut self, name: String, text: String) {
        let Some(r0) = &mut self.party else { return };
        let (name, text) = (clean(&name, 24), clean(&text, 240));
        // Whoever has the link may write; not without end, though.
        if text.is_empty() || r0.chat.iter().rev().take(12).filter(|m| m.by == 0 && m.at.elapsed().as_secs() < 10).count() >= 6 { return }
        let no = (chrono::Utc::now().timestamp_millis() as u64).max(r0.mine.last().map_or(0, |m| m.0 + 1));
        // The others in the room do not see the page: it is passed on to them, with the writer's name in front.
        r0.mine.push((no, format!("{name}: {text}"), Instant::now()));
        r0.chat.push(Said { by: 0, no, name, text, at: Instant::now() });
        if r0.chat.len() > 200 { r0.chat.remove(0); }
        r0.unread += 1;
        self.party_send();
        self.dirty = true;
    }
    /// Everybody in the room, oneself first: number, name, picture, whether it is oneself, and what they are doing.
    fn party_all(&self) -> Vec<(u64, String, u8, String, bool, &'static str)> {
        let me = self.party_name();
        let Some(r0) = &self.party else { return vec![(0, me, self.cfg.avatar, self.cfg.avatar_url.clone(), true, "")] };
        let mut v = vec![(r0.me, pick(format!("{me} (أنت)"), format!("{me} (you)")), self.cfg.avatar, self.cfg.avatar_url.clone(), true, self.party_status(None))];
        v.extend((0..r0.members.len()).map(|i| (r0.members[i].id, r0.members[i].name.clone(), r0.members[i].avatar, r0.members[i].avatar_url.clone(), false, self.party_status(Some(i)))));
        v
    }
    /// The pictures of everybody in a row, each over the next, around the middle `c`. The one under the pointer springs up
    /// and a name tag glides after it; after https://animate-ui.com (avatar group), our own code. Free places ask friends in.
    /// Returns how far the name tag is there.
    fn party_faces(&mut self, c: (f32, f32), d: f32, step: f32, wide: f32, least: usize) -> f32 {
        let people = self.party_all();
        let most = 10;
        // The last place tells how many more there are.
        let shown = if people.len() >= most { most - 1 } else { people.len() };
        let more = people.len() - shown;
        let n = if more > 0 { most } else { (people.len() + 1).clamp(least, most) };
        let step = step.min((wide - d) / (n - 1) as f32);
        // From the right like the writing; the mirror turns it for English.
        let x0 = c.0 + (n - 1) as f32 * step / 2.;
        let mut at = vec![];
        for i in 0..n {
            let id = people.get(i).filter(|_| i < shown).map_or(1000 + i, |p| (p.0 % 1_000_003) as usize + 2000);
            // They spread out from the middle, and move over when somebody comes or goes.
            let off = self.spring(key("facex", id), 0., x0 - i as f32 * step - c.0, 0.45, 0.25);
            at.push((id, c.0 + off));
        }
        // A raised picture keeps the pointer on its old place too, or it would fall and rise again without end.
        let over = (0..n).find(|&i| {
            let (x, up) = (at[i].1, self.anims_at(key("faceup", at[i].0)).max(0.) * d * 0.3);
            let q = r(x - d / 2., c.1 - d / 2. - up, d, d + up);
            self.hov(q) && { let m = self.g.place(q); let (mx, my) = (self.mouse.0 - m.x - d / 2., self.mouse.1); let low = c.1.min(my.max(c.1 - up)); mx.hypot(my - low) <= d / 2. }
        });
        for i in (0..n).rev() {
            let (id, x) = at[i];
            let up = self.spring(key("faceup", id), 0., (over == Some(i)) as u8 as f32, 0.363, 0.51);
            let y = c.1 - up * d * 0.3;
            // A gap of the window's own colour between one and the next.
            self.g.circle(x, y, d / 2. + 3.5, C(0x0b0b0d, 0.94));
            let slot = r(x - d / 2., y - d / 2., d, d);
            let lit = self.party_invite_open || over == Some(i);
            if i < shown {
                let (_, name, av, url, me, state) = &people[i];
                crate::friends::draw_avatar(&self.g, &mut self.img, slot, *av, url, name, (!state.is_empty()).then_some(*state == "يتابع"), *me);
            } else {
                self.g.circle(x, y, d / 2., if lit { ACC } else { C(0xffffff, 0.36) });
                self.g.circle(x, y, d / 2. - 1.8, C(0x0b0b0d, 1.));
                if more > 0 { self.g.text(&format!("+{more}"), slot, t(d * 0.28, W::Black, HI).center().mid().verbatim()); }
                else { self.g.icon(icons::PLUS, if i > 0 { x - (d - step) * 0.4 } else { x }, y, d * 0.3, if lit { ACC } else { C(0xffffff, 0.78) }, false); }
            }
            self.hit(r(x - step / 2., c.1 - d / 2., step, d), move |a| if i >= shown && more == 0 {
                let on = a.modal != Modal::Party || !a.party_invite_open;
                if a.modal != Modal::Party { a.close_menu(); a.party_open_ui(); }
                a.party_invite_open = on;
            });
        }
        let seen = self.anim(key("facetag", 0), over.is_some() as u8 as f32);
        let Some(i) = over.or(self.face.filter(|i| *i < n && seen > 0.02)) else { self.face = None; for i in 0..8 { self.anims.remove(&key("facetag", 110 + i)); } return 0. };
        self.face = Some(i);
        let s = if i < shown { let p = &people[i]; if p.5.is_empty() { p.1.clone() } else { format!("{} · {}", p.1, crate::lang::tl(p.5)) } }
            else if more > 0 { people[shown..].iter().take(4).map(|p| p.1.clone()).collect::<Vec<_>>().join(crate::lang::comma()) }
            else { crate::lang::tl("دعوة الأصدقاء").to_string() };
        let st = t(14., W::Bold, ONA.a(seen)).center().mid().verbatim();
        let w = (self.g.measure(&s, wide - 24., st).0 + 26.).min(wide);
        let mid = at[i].1.clamp(c.0 - wide / 2. + w / 2., c.0 + wide / 2. - w / 2.);
        let top = c.1 - d * 0.8 - 40.;
        let q = self.glide("facetag", c, r(mid - w / 2., top, w, 30.));
        let q = r(q.x, q.y + 8. * (1. - seen), q.w, q.h);
        // Its point stays over the picture.
        for k in 0..6 { let e = 5.5 - k as f32; self.g.fill(r(at[i].1 - e, q.bottom() - 0.5 + k as f32, 2. * e, 1.3), 0., ACC.a(seen)); }
        self.g.fill(q, 9., ACC.a(seen));
        self.g.text(&s, q, st);
        seen
    }
    fn party_people(&mut self, x: f32, mut y: f32, w: f32, most: usize) -> f32 {
        let host = self.party.as_ref().unwrap().st.host;
        let v = self.party_all();
        let more = v.len().saturating_sub(most);
        for (id, n, av, url, is_self, s) in v.into_iter().take(most) {
            let c = r(x + w - 32., y + 4., 30., 30.);
            crate::friends::draw_avatar(&self.g, &mut self.img, c, av, &url, &n, None, is_self);
            self.g.text(&n, r(x + 130., y, w - 174., 38.), t(15.5, W::Bold, HI).mid().verbatim());
            self.g.text(if id == host && s == "في الغرفة" { "صاحب الغرفة" } else { s }, r(x, y, 126., 38.), t(13.5, W::Bold, MUTED).left().mid());
            y += 40.;
        }
        if more > 0 { self.g.text(&format!("+{more}"), r(x, y - 38., 126., 38.), t(13.5, W::Bold, HI).center().mid()); }
        y
    }
    /// The room beside the film: who is there and what they say.
    pub fn party_menu(&mut self) {
        let (w, h) = (400f32.min(self.g.w - 56.), (self.g.h - 210.).min(560.));
        let b = r(self.g.w - 28. - w, self.g.h - self.osd_h() - h, w, h);
        if !self.popup_at(b) { self.hit(b, |_| {}); return; }
        self.hit(b, |_| {});
        let m = self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
        let i = r(b.x + 18., b.y, b.w - 36., b.h);
        let code = relay::show_code(&self.party.as_ref().unwrap().code);
        self.button(r(i.x, b.y + 14., 40., 40.), icons::GEAR, "", false, |a| { a.close_menu(); a.party_open_ui() });
        self.button(r(i.x + 48., b.y + 14., 40., 40.), icons::LINK, "", false, |a| a.party_copy());
        self.g.text(&code, r(i.x + 96., b.y + 14., i.w - 96., 40.), t(20., W::Black, HI).mid().verbatim());
        let y = b.y + 128.;
        self.g.fill(r(i.x, y, i.w, 1.), 0., LINE);
        let area = r(i.x, y + 8., i.w, b.bottom() - 74. - y - 8.);
        let r0 = self.party.as_mut().unwrap();
        r0.unread = 0;
        let (me, chat) = (r0.me, r0.chat.clone());
        if chat.is_empty() { self.g.text("اكتب لأخوياك هنا", area, t(15., W::Medium, DIM).body().center().mid()); }
        // From the newest at the bottom upwards.
        let st = t(15., W::Medium, HI).body().lines(8);
        let tall: Vec<f32> = chat.iter().map(|c| self.g.measure(&c.text, area.w - 24., st).1.max(20.) + 34.).collect();
        let len: f32 = tall.iter().sum();
        // Counted from the bottom, so that new lines come into view.
        let wheel = self.wheel;
        self.wheel = -wheel;
        let up = self.scroll("party", area, len, false);
        self.wheel = 0.;
        self.clip(area);
        let mut y = area.bottom() + up;
        for (c, h) in chat.iter().zip(tall).rev() {
            y -= h;
            if y > area.bottom() || y + h < area.y { continue }
            let q = r(area.x, y + 2., area.w, h - 6.);
            self.g.fill(q, 12., C(0xffffff, if c.by == me { 0.13 } else { 0.06 }));
            self.g.text(&c.name, r(q.x + 12., q.y + 4., q.w - 24., 18.), t(12., W::Bold, MUTED));
            self.g.text(&c.text, r(q.x + 12., q.y + 22., q.w - 24., h - 30.), st);
        }
        self.unclip();
        // Last, as the name tag goes over what is above it.
        self.party_faces((i.x + i.w / 2., b.y + 94.), 46., 34., i.w, 5);
        self.field(Field::PartyChat, r(i.x, b.bottom() - 60., i.w, 44.), "اكتب رسالة", icons::PEN);
        self.g.mirror(m);
    }
    /// Over the film even while the controls are hidden: whom the room waits for, and what was just said.
    pub fn party_over(&mut self, menu: bool) {
        let Some(r0) = &self.party else { return };
        if menu || !self.party_on() { return }
        let w = self.g.w;
        let who: Vec<String> = r0.waits_for();
        let news: Vec<Said> = r0.chat.iter().filter(|c| c.by != r0.me && c.at.elapsed().as_secs() < 8).rev().take(3).cloned().collect();
        let (others, me) = (who.iter().filter(|n| !n.is_empty()).cloned().collect::<Vec<_>>(), who.iter().any(|n| n.is_empty()));
        if !others.is_empty() && !me && self.party.as_ref().is_some_and(|r| r.st.play) {
            let n = others.iter().take(3).cloned().collect::<Vec<_>>().join(crate::lang::comma());
            let s = pick(format!("ننتظر {n}"), format!("Waiting for {n}"));
            let st = t(17., W::Black, HI).mid().center();
            let tw = self.g.measure(&s, 420., st).0.min(420.);
            let bw = tw + 230.;
            let b = r((w - bw) / 2., 96., bw, 58.);
            self.sheet(b, 29., C(0x101012, 0.92));
            self.hit(b, |_| {});
            let m = self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
            self.g.text(&s, r(b.x + 186., b.y, tw + 20., b.h), st);
            self.button(r(b.x + 10., b.y + 9., 160., 40.), "", "كمّل بدونهم", false, |a| a.party_go_on());
            self.g.mirror(m);
        }
        if !self.cfg.party_pop { return }
        let mut y = 100.;
        for c in news.into_iter().rev() {
            let left = 8. - c.at.elapsed().as_secs_f32();
            let k = left.clamp(0., 1.);
            let st = t(16., W::Medium, HI.a(k)).body().lines(3);
            let (tw, th) = self.g.measure(&c.text, 300., st);
            let nw = self.g.measure(&c.name, 300., t(12.5, W::Bold, HI)).0;
            let b = r(28., y, tw.max(nw).min(300.) + 34., th.max(20.) + 38.);
            self.g.fill(b, 14., C(0x0b0b0d, 0.82 * k));
            let m = self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
            self.g.text(&c.name, r(b.x + 16., b.y + 7., b.w - 32., 20.), t(12.5, W::Bold, MUTED.a(k)));
            self.g.text(&c.text, r(b.x + 14., b.y + 27., b.w - 28., th + 8.), st);
            self.g.mirror(m);
            let open = b;
            self.hit(open, |a| a.party_chat());
            y = b.bottom() + 8.;
            if left < 1.1 { self.animating = true; }
        }
    }
    /// Opens the room in the player with the pen ready.
    pub fn party_chat(&mut self) {
        if self.party.is_none() { return self.party_open_ui() }
        self.menu(Menu::Party);
        self.focus = self.pl.as_ref().is_some_and(|p| p.menu == Menu::Party).then_some(Field::PartyChat);
    }
}
/// What a member can change for all.
pub struct PartyChange { pub play: bool, pub pos: f64, pub speed: f64 }

#[cfg(test)]
mod tests {
    use super::*;
    fn st(rev: u64, by: u64) -> State { State { rev, by, media: None, src: None, play: true, pos: 0., speed: 1., host: 1, lock: false, past: vec![] } }
    fn room(me: u64, members: &[(u64, Here)]) -> Room {
        let now = Instant::now();
        Room { code: String::new(), me, no: 0, line: None, seal: None, st: st(1, 1), anchor: now, run: false, here: Here::Watching, opener: false, joining: None, pending: false, shared: false, was: false, idle: None, owed: false, lost: false, last: None,
            members: members.iter().map(|m| Member { id: m.0, name: m.0.to_string(), avatar: 0, avatar_url: String::new(), here: m.1, seen: now }).collect(), seqs: HashMap::new(), seq: 0, sent: now, flying: vec![], rtt: 0., heard: None, since: now, pushed: now, sought: now, nudge: 1., chat: vec![], unread: 0, mine: vec![] }
    }
    #[test]
    fn last_change_holds() {
        assert!(st(3, 1).beats(&st(2, 9)) && st(2, 9).beats(&st(2, 1)) && !st(2, 1).beats(&st(2, 1)));
    }
    #[test]
    fn who_leads_and_who_is_waited_for() {
        let mut r = room(5, &[(1, Here::Busy), (3, Here::Watching)]);
        assert_eq!(r.leader(), Some(3));
        assert_eq!(r.waits_for(), ["1"]);
        r.st.past.push(1);
        assert!(r.waits_for().is_empty());
        r.members[0].here = Here::Watching;
        assert_eq!(r.leader(), Some(1));
        r.st.lock = true;
        assert!(!r.may(5) && r.may(1));
        // Once the host is gone the others are free again.
        r.members.remove(0);
        assert!(r.may(5));
    }
    #[test]
    fn a_title_everyone_has_left_is_over() {
        let long = |r: &mut Room, s: u64| r.idle = Some(Instant::now() - std::time::Duration::from_secs(s));
        let mut r = room(5, &[(1, Here::Watching)]);
        r.st.media = Some(Media::default());
        r.was = true;
        long(&mut r, 99);
        // Somebody is still watching, and then it is still open here.
        assert!(!r.over(false) && r.idle.is_none());
        r.members[0].here = Here::Away;
        long(&mut r, 99);
        assert!(!r.over(true) && !r.over(false));
        long(&mut r, 3);
        assert!(r.over(false));
        // One who never had it open leaves the others time to come back.
        r.was = false;
        assert!(!r.over(false));
        long(&mut r, 30);
        assert!(r.over(false));
        r.st.lock = true;
        r.members[0].id = r.st.host;
        assert!(!r.over(false));
        r.clear();
        assert!(r.st.media.is_none() && !r.over(false));
    }
    #[test]
    fn pace_settles() {
        assert_eq!(pace(0.1, 1.), 1.);
        assert!(pace(0.5, 1.) < 1. && pace(-0.5, 1.) > 1. && pace(0.1, 0.97) < 1.);
        let (mut d, mut p) = (1.2f64, 1.);
        for _ in 0..300 { p = pace(d, p); d += (p - 1.) * 0.2; }
        assert!(d.abs() < 0.12 && p == 1., "{d} {p}");
    }
}
