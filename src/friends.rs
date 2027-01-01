//! User profile avatars, two-way friend requests, party invites, and encrypted online/offline presence via Dual-MQTT.
use crate::{app::{App, Job}, env::{DATA, RT, load, store}, gfx::*, relay::{Line, Seal}};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::mpsc, time::Instant};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Friend {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub avatar: u8,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FriendReq {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub avatar: u8,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Clone, Debug)]
pub struct PartyInvite {
    pub from_code: String,
    pub from_name: String,
    pub from_avatar: u8,
    pub from_avatar_url: String,
    pub party_code: String,
    pub title: String,
    pub at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct FriendLive {
    pub online: bool,
    pub name: String,
    pub avatar: u8,
    pub avatar_url: String,
    pub watching: String,
    pub seen: Option<Instant>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Pulse {
    code: String,
    name: String,
    avatar: u8,
    #[serde(default)]
    avatar_url: String,
    online: bool,
    #[serde(default)]
    watching: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "kind")]
enum InboxMsg {
    Req { code: String, name: String, avatar: u8, #[serde(default)] avatar_url: String },
    Accept { code: String, name: String, avatar: u8, #[serde(default)] avatar_url: String },
    Decline { code: String },
    Invite { from_code: String, from_name: String, from_avatar: u8, #[serde(default)] from_avatar_url: String, party_code: String, title: String },
}

#[derive(Serialize, Deserialize, Default)]
struct SavedFriends {
    #[serde(default)]
    list: Vec<Friend>,
    #[serde(default)]
    requests: Vec<FriendReq>,
    #[serde(default)]
    pending_out: Vec<String>,
}

pub struct FriendsHub {
    pub list: Vec<Friend>,
    pub requests: Vec<FriendReq>,
    pub pending_out: Vec<String>,
    pub invite: Option<PartyInvite>,
    pub live: HashMap<String, FriendLive>,
    self_line: Option<Line>,
    self_seal: Option<Seal>,
    self_starting: bool,
    inbox_line: Option<Line>,
    inbox_starting: bool,
    watchers: HashMap<String, Line>,
    starting: HashSet<String>,
    /// Keep outgoing one-shot lines alive briefly so MQTT publishes flush cleanly on connect.
    outbox: Vec<(u64, Line, Vec<u8>, Instant)>,
    outbox_seq: u64,
    last_beat: Instant,
    last_sig: String,
}

/// Pictures come only from the places the gallery takes them from: an address of someone's own would tell them who looks at it.
pub fn safe_picture(u: &str) -> bool {
    const FROM: [&str; 5] = ["s4.anilist.co", "static.tvmaze.com", "images.metahub.space", "image.tmdb.org", "eapi.pcloud.com"];
    u.len() < 600 && url::Url::parse(u).is_ok_and(|x| x.scheme() == "https" && x.port().is_none() && x.username().is_empty() && x.host_str().is_some_and(|h| FROM.contains(&h)))
}
/// What others send is shown, so it is kept short and free of anything that is no letter.
fn tidy(s: &str, n: usize) -> String { s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_string() }
fn line_id(code: &str) -> u64 { crate::app::key(code, 0) }

fn on_self_ready(a: &mut App, msg: Option<Vec<u8>>, _at: Instant, _id: u64) {
    if msg.is_none() {
        // Relay connected: force immediate presence broadcast on next tick.
        a.friends.last_sig.clear();
    }
}

fn on_outbox_ready(a: &mut App, msg: Option<Vec<u8>>, _at: Instant, id: u64) {
    if msg.is_none() {
        if let Some((_, line, enc, _)) = a.friends.outbox.iter().find(|x| x.0 == id) {
            line.send(enc.clone());
        }
    }
}

fn on_friend_pulse(a: &mut App, msg: Option<Vec<u8>>, _at: Instant, id: u64) {
    let Some(plain) = msg else { return };
    let Ok(mut pulse) = serde_json::from_slice::<Pulse>(&plain) else { return };
    // Whose it is follows from the line it came on, not from what it says: a friend could speak for another otherwise.
    let Some(code) = a.friends.list.iter().map(|f| &f.code).find(|c| line_id(c) == id).cloned() else { return };
    (pulse.code, pulse.name, pulse.watching) = (code, tidy(&pulse.name, 24), tidy(&pulse.watching, 90));
    if !safe_picture(&pulse.avatar_url) { pulse.avatar_url.clear(); }
    let entry = a.friends.live.entry(pulse.code.clone()).or_default();
    entry.online = pulse.online;
    entry.name = pulse.name.clone();
    entry.avatar = pulse.avatar;
    entry.avatar_url = pulse.avatar_url.clone();
    entry.watching = pulse.watching;
    entry.seen = if pulse.online { Some(Instant::now()) } else { None };
    if !pulse.name.is_empty() {
        if let Some(f) = a.friends.list.iter_mut().find(|f| f.code == pulse.code)
            && (f.name != pulse.name || f.avatar != pulse.avatar || f.avatar_url != pulse.avatar_url)
        {
            f.name = pulse.name;
            f.avatar = pulse.avatar;
            f.avatar_url = pulse.avatar_url;
            a.friends.save();
        }
    }
}

fn on_inbox(a: &mut App, msg: Option<Vec<u8>>, _at: Instant, _id: u64) {
    let Some(plain) = msg else { return };
    let Ok(m) = serde_json::from_slice::<InboxMsg>(&plain) else { return };
    let pic = |u: String| if safe_picture(&u) { u } else { String::new() };
    match m {
        InboxMsg::Req { code, name, avatar, avatar_url } => {
            let Some(code) = FriendsHub::clean_code(&code) else { return };
            let (name, avatar_url) = (tidy(&name, 24), pic(avatar_url));
            if code == a.cfg.friend_code { return; }
            // Somebody who had removed us and asks again: to us they are a friend still.
            if a.friends.list.iter().any(|f| f.code == code) {
                let (mine, me) = (a.cfg.friend_code.clone(), a.profile_name());
                return send_inbox(&a.tx, code, InboxMsg::Accept { code: mine, name: me, avatar: a.cfg.avatar, avatar_url: a.cfg.avatar_url.clone() });
            }
            if a.friends.requests.len() >= 30 { return; }
            if let Some(r) = a.friends.requests.iter_mut().find(|r| r.code == code) {
                r.name = name.clone();
                r.avatar = avatar;
                r.avatar_url = avatar_url;
            } else {
                a.friends.requests.insert(0, FriendReq { code, name: name.clone(), avatar, avatar_url });
                a.say(crate::lang::pick(format!("طلب صداقة جديد من {name}"), format!("New friend request from {name}")));
            }
            a.friends.save();
        }
        InboxMsg::Accept { code, name, avatar, avatar_url } => {
            // Only an answer to our own question makes a friend: whoever knew the code could make themselves one.
            if !a.friends.pending_out.contains(&code) { return; }
            let (name, avatar_url) = (tidy(&name, 24), pic(avatar_url));
            a.friends.pending_out.retain(|c| *c != code);
            a.friends.requests.retain(|r| r.code != code);
            if !a.friends.list.iter().any(|f| f.code == code) {
                a.friends.list.push(Friend { code: code.clone(), name: name.clone(), avatar, avatar_url: avatar_url.clone() });
                a.say(crate::lang::pick(format!("قبل {name} طلب الصداقة"), format!("{name} accepted your friend request")));
            }
            // Mark friend online immediately & force immediate broadcast of our own presence.
            let entry = a.friends.live.entry(code).or_default();
            entry.online = true;
            entry.name = name;
            entry.avatar = avatar;
            entry.avatar_url = avatar_url;
            entry.seen = Some(Instant::now());
            a.friends.last_sig.clear();
            a.friends.save();
        }
        InboxMsg::Decline { code } => {
            a.friends.pending_out.retain(|c| *c != code);
            a.friends.save();
        }
        InboxMsg::Invite { from_code, from_name, from_avatar, from_avatar_url, party_code, title } => {
            // Friends only.
            if party_code.is_empty() || !a.friends.list.iter().any(|f| f.code == from_code) { return; }
            let (from_name, title, from_avatar_url) = (tidy(&from_name, 24), tidy(&title, 90), pic(from_avatar_url));
            if a.party.as_ref().is_some_and(|r| r.code == party_code) { return; }
            a.friends.invite = Some(PartyInvite {
                from_code, from_name: from_name.clone(), from_avatar, from_avatar_url, party_code, title, at: Instant::now(),
            });
            a.say(crate::lang::pick(format!("دعوة لنتابع سوا من {from_name}"), format!("Watch party invite from {from_name}")));
        }
    }
}

fn send_inbox(tx: &mpsc::Sender<Job>, target_code: String, payload: InboxMsg) {
    let Ok(bytes) = serde_json::to_vec(&payload) else { return };
    let tx2 = tx.clone();
    RT.spawn(async move {
        let key_s = format!("fr-in-{target_code}");
        let seal = tokio::task::spawn_blocking(move || Seal::new(&key_s)).await.ok().flatten();
        let Some(seal) = seal else { return };
        let Some(enc) = seal.close(&bytes) else { return };
        let _ = tx2.send(Box::new(move |a: &mut App| {
            a.friends.outbox_seq = a.friends.outbox_seq.wrapping_add(1).max(1);
            let id = a.friends.outbox_seq;
            let line = Line::new(seal, a.tx.clone(), on_outbox_ready, id);
            a.friends.outbox.push((id, line, enc, Instant::now()));
        }) as Job);
        crate::env::wake();
    });
}

impl FriendsHub {
    pub fn new() -> Self {
        let saved: SavedFriends = load("friends_v2").ok().flatten().unwrap_or_else(|| {
            // Migrate v1 list if present.
            let list: Vec<Friend> = load("friends").ok().flatten().unwrap_or_default();
            SavedFriends { list, ..Default::default() }
        });
        FriendsHub {
            list: saved.list,
            requests: saved.requests,
            pending_out: saved.pending_out,
            invite: None,
            live: HashMap::new(),
            self_line: None,
            self_seal: None,
            self_starting: false,
            inbox_line: None,
            inbox_starting: false,
            watchers: HashMap::new(),
            starting: HashSet::new(),
            outbox: vec![],
            outbox_seq: 0,
            last_beat: Instant::now() - std::time::Duration::from_secs(30),
            last_sig: String::new(),
        }
    }

    pub fn save(&self) {
        let s = SavedFriends {
            list: self.list.clone(),
            requests: self.requests.clone(),
            pending_out: self.pending_out.clone(),
        };
        store("friends_v2", serde_json::to_vec_pretty(&s).ok());
    }

    pub fn clean_code(s: &str) -> Option<String> {
        let raw: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
        let raw = raw.strip_prefix("RST").unwrap_or(&raw);
        if raw.len() == 8 { Some(format!("RST-{}-{}", &raw[..4], &raw[4..])) } else { None }
    }

    pub fn new_code() -> String {
        let raw = crate::relay::new_code();
        format!("RST-{}-{}", &raw[..4], &raw[4..8])
    }

    pub fn send_request(&mut self, tx: &mpsc::Sender<Job>, code: &str, my_code: &str, my_name: &str, my_avatar: u8, my_avatar_url: &str) -> Result<String, &'static str> {
        let Some(c) = Self::clean_code(code) else { return Err("كود الصديق غير صالح") };
        if c == my_code { return Err("هذا كودك أنت") }
        if self.list.iter().any(|f| f.code == c) { return Err("هذا الصديق مضاف من قبل") }
        if !self.pending_out.contains(&c) {
            self.pending_out.push(c.clone());
            self.save();
        }
        send_inbox(tx, c.clone(), InboxMsg::Req { code: my_code.into(), name: my_name.into(), avatar: my_avatar, avatar_url: my_avatar_url.into() });
        Ok(c)
    }

    pub fn accept_request(&mut self, tx: &mpsc::Sender<Job>, code: &str, my_code: &str, my_name: &str, my_avatar: u8, my_avatar_url: &str) {
        let Some(pos) = self.requests.iter().position(|r| r.code == code) else { return };
        let req = self.requests.remove(pos);
        self.pending_out.retain(|c| c != code);
        if !self.list.iter().any(|f| f.code == req.code) {
            self.list.push(Friend { code: req.code.clone(), name: req.name.clone(), avatar: req.avatar, avatar_url: req.avatar_url.clone() });
        }
        // Mark newly accepted friend online immediately & broadcast our own presence right away.
        let entry = self.live.entry(req.code.clone()).or_default();
        entry.online = true;
        entry.name = req.name;
        entry.avatar = req.avatar;
        entry.avatar_url = req.avatar_url;
        entry.seen = Some(Instant::now());
        self.last_sig.clear();
        self.save();
        send_inbox(tx, req.code, InboxMsg::Accept { code: my_code.into(), name: my_name.into(), avatar: my_avatar, avatar_url: my_avatar_url.into() });
    }

    pub fn decline_request(&mut self, tx: &mpsc::Sender<Job>, code: &str, my_code: &str) {
        self.requests.retain(|r| r.code != code);
        self.save();
        send_inbox(tx, code.into(), InboxMsg::Decline { code: my_code.into() });
    }

    pub fn send_party_invite(&self, tx: &mpsc::Sender<Job>, target_code: &str, my_code: &str, my_name: &str, my_avatar: u8, my_avatar_url: &str, party_code: &str, title: &str) {
        send_inbox(tx, target_code.into(), InboxMsg::Invite {
            from_code: my_code.into(),
            from_name: my_name.into(),
            from_avatar: my_avatar,
            from_avatar_url: my_avatar_url.into(),
            party_code: party_code.into(),
            title: title.into(),
        });
    }

    pub fn remove(&mut self, code: &str) {
        self.list.retain(|f| f.code != code);
        self.pending_out.retain(|c| c != code);
        self.watchers.remove(code);
        self.starting.remove(code);
        self.live.remove(code);
        self.save();
    }

    pub fn go_offline(&mut self, name: &str, avatar: u8, avatar_url: &str) {
        if let (Some(line), Some(seal)) = (&self.self_line, &self.self_seal) {
            let p = Pulse { code: String::new(), name: name.into(), avatar, avatar_url: avatar_url.into(), online: false, watching: String::new() };
            if let Ok(b) = serde_json::to_vec(&p) && let Some(enc) = seal.close(&b) { line.send(enc); }
        }
        self.last_sig.clear();
    }

    pub fn tick(&mut self, tx: &mpsc::Sender<Job>, my_code: &str, my_name: &str, my_avatar: u8, my_avatar_url: &str, appear_offline: bool, watching: &str) {
        // Prune finished one-shot outbox lines after 12s.
        self.outbox.retain(|(_, _, _, t)| t.elapsed().as_secs() < 12);
        // Expire incoming party invite banner after 45s.
        if self.invite.as_ref().is_some_and(|i| i.at.elapsed().as_secs() > 45) {
            self.invite = None;
        }

        // Start personal encrypted inbox listener for friend requests & party invites.
        if self.inbox_line.is_none() && !self.inbox_starting && !my_code.is_empty() {
            self.inbox_starting = true;
            let key_s = format!("fr-in-{my_code}");
            let tx2 = tx.clone();
            RT.spawn(async move {
                let seal = tokio::task::spawn_blocking(move || Seal::new(&key_s)).await.ok().flatten();
                let _ = tx2.send(Box::new(move |a: &mut App| {
                    a.friends.inbox_starting = false;
                    if let Some(seal) = seal {
                        a.friends.inbox_line = Some(Line::new(seal, a.tx.clone(), on_inbox, 0));
                    }
                }) as Job);
                crate::env::wake();
            });
        }

        // Connect encrypted watchers for each accepted friend asynchronously.
        for f in &self.list {
            if !self.watchers.contains_key(&f.code) && self.starting.insert(f.code.clone()) {
                let code = f.code.clone();
                let tx2 = tx.clone();
                RT.spawn(async move {
                    let key_s = format!("fr-{code}");
                    let seal = tokio::task::spawn_blocking(move || Seal::new(&key_s)).await.ok().flatten();
                    let _ = tx2.send(Box::new(move |a: &mut App| {
                        a.friends.starting.remove(&code);
                        if !a.friends.list.iter().any(|x| x.code == code) { return; }
                        if let Some(seal) = seal {
                            let line = Line::new(seal, a.tx.clone(), on_friend_pulse, line_id(&code));
                            a.friends.watchers.insert(code, line);
                        }
                    }) as Job);
                    crate::env::wake();
                });
            }
        }

        // Gone when nothing was heard for about three beats.
        for st in self.live.values_mut() {
            if st.online && st.seen.is_none_or(|t| t.elapsed().as_secs() > 65) {
                st.online = false;
                st.watching.clear();
            }
        }

        // Broadcast own presence unless appear_offline is enabled.
        if appear_offline {
            if !self.last_sig.is_empty() {
                if let (Some(line), Some(seal)) = (&self.self_line, &self.self_seal) {
                    let p = Pulse { code: my_code.into(), name: my_name.into(), avatar: my_avatar, avatar_url: my_avatar_url.into(), online: false, watching: String::new() };
                    if let Ok(b) = serde_json::to_vec(&p) && let Some(enc) = seal.close(&b) { line.send(enc); }
                }
                self.last_sig.clear();
            }
            return;
        }
        // Nobody to tell.
        if self.list.is_empty() { self.self_line = None; self.last_sig.clear(); return; }
        if self.self_line.is_none() && !self.self_starting && !my_code.is_empty() {
            self.self_starting = true;
            let key_s = format!("fr-{my_code}");
            let tx2 = tx.clone();
            RT.spawn(async move {
                let seal = tokio::task::spawn_blocking(move || Seal::new(&key_s)).await.ok().flatten();
                let _ = tx2.send(Box::new(move |a: &mut App| {
                    a.friends.self_starting = false;
                    if let Some(seal) = seal {
                        a.friends.self_seal = Some(seal.clone());
                        a.friends.self_line = Some(Line::new(seal, a.tx.clone(), on_self_ready, 0));
                        a.friends.last_sig.clear();
                    }
                }) as Job);
                crate::env::wake();
            });
            return;
        }
        let sig = format!("{my_name}|{my_avatar}|{my_avatar_url}|{watching}");
        if sig != self.last_sig || self.last_beat.elapsed().as_secs() >= 20 {
            self.last_sig = sig;
            self.last_beat = Instant::now();
            if let (Some(line), Some(seal)) = (&self.self_line, &self.self_seal) {
                let p = Pulse {
                    code: my_code.into(),
                    name: my_name.into(),
                    avatar: my_avatar,
                    avatar_url: my_avatar_url.into(),
                    online: true,
                    watching: watching.into(),
                };
                if let Ok(b) = serde_json::to_vec(&p) && let Some(enc) = seal.close(&b) { line.send(enc); }
            }
        }
    }
}

pub fn custom_avatar_path() -> std::path::PathBuf {
    DATA.join("avatar.png")
}

pub use crate::avatars::draw_avatar;

pub fn draw_status_dot(g: &Gfx, a: R, online: Option<bool>) {
    let Some(on) = online else { return };
    let dr = (a.w * 0.16).clamp(4.5, 8.);
    let (dx, dy) = (a.x + dr + 1., a.bottom() - dr - 1.);
    g.circle(dx, dy, dr + 2., C(0x0b0b0d, 1.));
    g.circle(dx, dy, dr, raw(if on { 0x22c55e } else { 0x6b7280 }));
}

/// Opens a native Windows file dialog to pick a custom profile picture (PNG/JPG/WEBP).
pub fn pick_avatar_file(a: &mut App) {
    if a.avatars.uploading { return; }
    a.avatars.uploading = true;
    let (owner, tx) = (a.hwnd.0 as isize, a.tx.clone());
    std::thread::spawn(move || {
        use windows::{Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::*, *}}, core::*};
        let picked = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let picked = (|| -> Option<std::path::PathBuf> {
                if !com { return None; }
                let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                let f = [COMDLG_FILTERSPEC { pszName: w!("Images"), pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp") }];
                dlg.SetFileTypes(&f).ok()?;
                dlg.Show(Some(HWND(owner as _))).ok()?;
                let item = dlg.GetResult().ok()?;
                let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as _));
                s.map(Into::into)
            })();
            if com { CoUninitialize(); }
            picked
        };
        let result = picked.map(|src| {
            use std::{fs, io::Read};
            let mut data = Vec::new();
            if fs::File::open(src).and_then(|f| f.take((15 << 20) + 1).read_to_end(&mut data)).is_err()
                || data.len() > 15 << 20 || !crate::img::valid_avatar(&data) { return false; }
            let dest = custom_avatar_path();
            let tmp = dest.with_extension("tmp");
            let ok = fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, &dest)).is_ok();
            if !ok { let _ = fs::remove_file(tmp); }
            ok
        });
        let _ = tx.send(Box::new(move |a: &mut App| {
            a.avatars.uploading = false;
            match result {
                Some(true) => {
                    a.cfg.avatar = 255;
                    a.cfg.avatar_url.clear();
                    a.save_cfg();
                    if a.modal == crate::app::Modal::Avatar { a.back(); }
                    a.say("تم تحديث صورة الحساب");
                }
                Some(false) => a.say("ما قدرنا نفتح الصورة أو نحفظها"),
                None => {}
            }
        }));
        crate::env::wake();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_from_known_places_only() {
        for u in ["https://evil.example/a.png", "http://static.tvmaze.com/a.jpg", "https://static.tvmaze.com@evil.example/a", "https://static.tvmaze.com.evil.example/a", "file:///C:/a.png", ""] { assert!(!safe_picture(u), "{u}"); }
        assert_eq!(tidy(" a\nb\u{7} ", 24), "ab");
        assert_eq!(tidy(&"x".repeat(99), 24).len(), 24);
    }
}
