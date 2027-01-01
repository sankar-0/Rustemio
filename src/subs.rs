//! Subtitles drawn by us: the look, the parsed lines, and syncing by picking the line just heard.
use crate::{app::*, env::{DATA, HTTP}, gfx::*, icons, player::*};
use serde::{Deserialize, Serialize};
use std::{rc::Rc, time::Duration};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct SubStyle {
    /// 0 regular letters, 1 stretched, 2 stretched and bold, 3 the user's own font.
    pub face: u8,
    pub size: f32,
    /// Distance from the bottom, as a share of the height.
    pub pos: f32,
    pub color: u32,
    pub edge: f32,
    pub edge_color: u32,
    pub shadow: f32,
    pub boxed: f32,
    pub box_color: u32,
}
impl Default for SubStyle { fn default() -> Self { SubStyle { face: 1, size: 1., pos: 0.06, color: 0xffffff, edge: 2., edge_color: 0, shadow: 0.5, boxed: 0., box_color: 0 } } }

#[derive(Clone, Debug, PartialEq)]
pub struct Cue { pub at: f64, pub end: f64, pub text: String }

static CP1256: [char; 128] = include!("cp1256.in");
fn decode(b: &[u8]) -> String {
    if b.starts_with(&[0xff, 0xfe]) { return String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) }
    match std::str::from_utf8(b) { Ok(s) => s.trim_start_matches('\u{feff}').into(), Err(_) => b.iter().map(|&c| if c < 128 { c as char } else { CP1256[c as usize - 128] }).collect() }
}
fn stamp(s: &str) -> Option<f64> {
    let mut t = 0.;
    for p in s.trim().split_whitespace().next()?.replace(',', ".").split(':') { t = t * 60. + p.parse::<f64>().ok()?; }
    Some(t)
}
/// Drops markup such as <i> and {\an8}.
pub fn plain(s: &str) -> String {
    let (mut o, mut skip) = (String::new(), None);
    for c in s.chars() {
        match (skip, c) { (None, '<') => skip = Some('>'), (None, '{') => skip = Some('}'), (Some(e), c) if c == e => skip = None, (None, c) => o.push(c), _ => {} }
    }
    o.replace("\\N", "\n").replace("&amp;", "&").replace("&nbsp;", " ").trim().to_string()
}
/// Repairs the usual damage in Arabic text: a quote closed by a bracket ("كلمة), brackets the wrong way round or without
/// a partner, Latin commas and question marks, and a full stop typed at the start of the line for players that show
/// Arabic left to right.
pub fn tidy(s: &str) -> String {
    if !crate::gfx::is_arabic(s) { return s.into() }
    let mut c: Vec<char> = s.chars().collect();
    for (o, e) in [('(', ')'), ('[', ']'), ('«', '»')] { pairs(&mut c, o, e); }
    // A lone quote may go on in the next line of a film, so only one stuck in the middle is a mistake.
    let quotes: Vec<usize> = (0..c.len()).filter(|i| c[*i] == '"').collect();
    if let [i] = quotes[..] && c[..i].iter().any(|c| c.is_alphanumeric()) && c[i + 1..].iter().any(|c| c.is_alphanumeric()) && !c[i - 1].is_ascii_digit() { c.remove(i); }
    let mut out: Vec<char> = Vec::with_capacity(c.len());
    let mut arabic = false;
    for i in 0..c.len() {
        if c[i].is_alphabetic() { arabic = crate::gfx::is_arabic(c[i].encode_utf8(&mut [0; 4])); }
        let number = i > 0 && c[i - 1].is_ascii_digit() && c.get(i + 1).is_some_and(|c| c.is_ascii_digit());
        let m = match c[i] { ',' if arabic && !number => '،', '?' if arabic => '؟', ';' if arabic => '؛', m => m };
        if matches!(m, '،' | '؟' | '؛') { while out.last() == Some(&' ') { out.pop(); } }
        out.push(m);
    }
    let line = |l: &str| {
        let l = l.trim();
        let mut it = l.chars();
        let mark = |c: char| matches!(c, '.' | ',' | '،' | '؟' | '?' | '!' | '؛' | ':');
        match it.next() {
            Some(m) if mark(m) && crate::gfx::is_arabic(l) && !it.as_str().starts_with(mark) && !it.as_str().starts_with(|c: char| c.is_ascii_digit()) && !l.ends_with(mark) => format!("{}{m}", it.as_str().trim_start()),
            _ => l.to_string(),
        }
    };
    out.into_iter().collect::<String>().lines().map(line).collect::<Vec<_>>().join("\n")
}
/// Makes every bracket of one kind part of a pair.
fn pairs(c: &mut Vec<char>, o: char, e: char) {
    let gap = |c: Option<&char>| c.is_none_or(|c| !c.is_alphanumeric());
    let (mut quote, mut open, mut lone) = (false, vec![], vec![]);
    for i in 0..c.len() {
        let next = c[i + 1..].iter().position(|x| *x == o || *x == e).map(|n| i + 1 + n);
        if c[i] == o { open.push(i); }
        else if c[i] == e {
            if open.pop().is_some() { continue }
            // "كلمة)
            if quote && e == ')' && !c[i - 1].is_ascii_digit() { c[i] = '"'; quote = false; }
            // )كلمة(
            else if let Some(n) = next && gap(i.checked_sub(1).map(|p| &c[p])) && c[n] == o && gap(c.get(n + 1)) { c[i] = o; c[n] = e; open.push(i); }
            // 1) is a list, :) a face.
            else if !(i > 0 && (c[i - 1].is_ascii_digit() || c[i - 1] == ':')) { lone.push(i); }
        } else if c[i] == '"' {
            // (كلمة"
            if !quote && o == '(' && let Some(p) = open.last().copied() && next.is_none_or(|n| c[n] == o) { c[p] = '"'; open.pop(); } else { quote = !quote; }
        }
    }
    lone.extend(open);
    lone.sort();
    for i in lone.into_iter().rev() { c.remove(i); }
}
/// The same for a subtitle line, without the invisible marks some files use to force a direction.
pub fn tidy_cue(s: &str) -> String {
    tidy(&s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect::<String>())
}
pub fn parse(bytes: &[u8]) -> Vec<Cue> {
    let s = decode(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let mut v = vec![];
    let lines: Vec<&str> = s.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        i += 1;
        if let Some((a, b)) = l.split_once("-->") {
            let from = i;
            while i < lines.len() && !lines[i].trim().is_empty() { i += 1; }
            if let (Some(at), Some(end)) = (stamp(a), stamp(b)) { v.push(Cue { at, end, text: plain(&lines[from..i].join("\n")) }); }
        } else if let Some(d) = l.strip_prefix("Dialogue:") {
            let f: Vec<&str> = d.splitn(10, ',').collect();
            if f.len() == 10 && let (Some(at), Some(end)) = (stamp(f[1]), stamp(f[2])) { v.push(Cue { at, end, text: plain(f[9]) }); }
        }
    }
    for c in &mut v { c.text = tidy_cue(&c.text); }
    v.retain(|c| !c.text.is_empty());
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    v
}
/// Everything said at second `t`; lines may overlap.
fn line_at(v: &[Cue], t: f64) -> String {
    let upto = v.partition_point(|c| c.at <= t);
    let on: Vec<&str> = v[upto.saturating_sub(12)..upto].iter().filter(|c| t < c.end).map(|c| c.text.as_str()).collect();
    on.join("\n")
}
/// Spelling differences that should not hide a match: hamza forms, ta marbuta, vowel marks, case.
fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !matches!(c, '\u{64b}'..='\u{652}' | '\u{640}' | '\u{200e}' | '\u{200f}')).map(|c| match c { 'أ' | 'إ' | 'آ' => 'ا', 'ة' => 'ه', 'ى' => 'ي', c => c }).collect()
}
fn stamp_ar(s: f64) -> String { let s = s.max(0.); format!("{}:{:02}:{:02}", s as u64 / 3600, s as u64 / 60 % 60, s as u64 % 60) }

const COLORS: [u32; 9] = [0xffffff, 0xffe066, 0xffb347, 0xff7a7a, 0x8fe388, 0x7cc7ff, 0xc9a6ff, 0x9a9a9a, 0x000000];
type Set = fn(&mut App, f32);

/// The moment a chosen line is measured against. A mark counts only while the film is still held on it, or, for
/// embedded subtitles (which cannot hold the film, as their lines appear while it runs), for half a minute.
fn moment(mark: Option<f64>, time: f64, paused: bool, whole: bool) -> f64 {
    let now = if paused { time } else { (time - REACT).max(0.) };
    mark.filter(|m| if whole { paused && (time - m).abs() < 1.5 } else { (0. ..30.).contains(&(time - m)) }).unwrap_or(now)
}
/// People press a moment after the line starts.
const REACT: f64 = 0.5;

/// Drops notes for the hard of hearing: [music], (laughs), ♪.
pub fn spoken(s: &str) -> String {
    let line = |l: &str| {
        let (mut out, mut deep) = (String::new(), 0);
        for c in l.chars() { match c { '[' | '(' | '（' | '【' => deep += 1, ']' | ')' | '）' | '】' => deep = (deep - 1).max(0), '♪' | '♫' => {} c if deep == 0 => out.push(c), _ => {} } }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    s.lines().map(line).filter(|l| l.chars().any(|c| c.is_alphanumeric())).collect::<Vec<_>>().join("\n")
}

fn ask_file(owner: isize) -> Option<std::path::PathBuf> {
    use windows::{core::w, Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH}}};
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let path = (|| {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Font (ttf, otf)"), pszSpec: w!("*.ttf;*.otf;*.ttc") }])?;
            d.Show(Some(HWND(owner as _)))?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            windows::core::Result::Ok(std::path::PathBuf::from(s))
        })().ok();
        CoUninitialize();
        path
    }
}

impl App {
    /// Draws `text` with the user's look at the bottom of `a`; `lift` keeps it clear of the controls.
    pub fn draw_cue(&mut self, text: &str, a: R, lift: f32) {
        if text.trim().is_empty() { return }
        let s = self.cfg.sub.clone();
        let size = a.h * 0.054 * s.size;
        let mut st = t(size, if s.face == 2 { W::Black } else { W::Medium }, raw(s.color)).center().lines(6).verbatim().thmanyah();
        st.wide = s.face > 0;
        if s.face == 3 && self.g.own_name().is_some() { st = st.mine(); }
        let w = a.w * 0.88;
        let (tw, th) = self.g.measure(text, w, st);
        let y = (a.bottom() - a.h * s.pos - th).min(a.bottom() - lift - th).max(a.y + 6.);
        let b = r(a.x + (a.w - w) / 2., y, w, th);
        if s.boxed > 0.01 {
            let (px, py) = (size * 0.5, size * 0.12);
            self.g.fill(r(a.x + (a.w - tw) / 2. - px, y - py, tw + 2. * px, th + 2. * py), size * 0.28, raw(s.box_color).a(s.boxed));
        }
        let at = |dx: f32, dy: f32| r(b.x + dx, b.y + dy, b.w, b.h + 8.);
        if s.shadow > 0.01 {
            let d = size * 0.07;
            // A few faint copies read as one soft shadow.
            for (i, k) in [(0.6, 0.5), (1., 0.35), (1.5, 0.22), (2.1, 0.12)] { self.g.text(text, at(d * i * 0.6, d * i), T { c: raw(0).a(k * s.shadow * 1.6), ..st }); }
        }
        if s.edge > 0.05 {
            let e = size * 0.022 * s.edge;
            for i in 0..16 { let q = i as f32 / 16. * std::f32::consts::TAU; self.g.text(text, at(q.cos() * e, q.sin() * e), T { c: raw(s.edge_color), ..st }); }
        }
        self.g.text(text, at(0., 0.), st);
    }

    // ---------------------------------------------------------------- the user's own font

    /// Asks for a font file. The window for it runs on its own thread, so a film goes on meanwhile.
    pub fn pick_font(&mut self) {
        let (tx, owner) = (self.tx.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let Some(p) = ask_file(owner) else { return };
            let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() < 80 << 20);
            let data = if ok { std::fs::read(&p).unwrap_or_default() } else { vec![] };
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let _ = tx.send(Box::new(move |a: &mut App| a.take_font(&data, &ext)) as Job);
            crate::env::wake();
        });
    }
    /// Keeps a copy, so the font stays when the original is moved or deleted.
    pub fn take_font(&mut self, data: &[u8], ext: &str) {
        let name = format!("subtitles.{}", if ext == "otf" || ext == "ttc" { ext } else { "ttf" });
        if data.is_empty() || !self.g.own_font(Some(data)) { return self.say("الملف هذا ما هو خط صالح") }
        let dir = DATA.join("fonts");
        let _ = std::fs::create_dir_all(&dir);
        if self.cfg.sub_font != name && !self.cfg.sub_font.is_empty() { let _ = std::fs::remove_file(dir.join(&self.cfg.sub_font)); }
        if std::fs::write(dir.join(&name), data).is_err() { self.say("ما قدرنا نحفظ الخط"); }
        self.cfg.sub_font = name;
        self.cfg.sub.face = 3;
        self.save_cfg();
    }
    pub fn load_font(&mut self) {
        if !self.cfg.sub_font.is_empty()
            && let Ok(d) = std::fs::read(DATA.join("fonts").join(&self.cfg.sub_font))
        {
            self.g.own_font(Some(&d));
        }
        if !self.cfg.ui_font_ar.is_empty()
            && let Ok(d) = std::fs::read(DATA.join("fonts").join(&self.cfg.ui_font_ar))
        {
            self.g.set_ar_font(Some(&d));
        }
        if !self.cfg.ui_font_en.is_empty()
            && let Ok(d) = std::fs::read(DATA.join("fonts").join(&self.cfg.ui_font_en))
        {
            self.g.set_en_font(Some(&d));
        }
    }
    pub fn pick_ui_font(&mut self, ar: bool) {
        let (tx, owner) = (self.tx.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let Some(p) = ask_file(owner) else { return };
            let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() < 80 << 20);
            let data = if ok { std::fs::read(&p).unwrap_or_default() } else { vec![] };
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let _ = tx.send(Box::new(move |a: &mut App| a.take_ui_font(ar, &data, &ext)) as Job);
            crate::env::wake();
        });
    }
    pub fn take_ui_font(&mut self, ar: bool, data: &[u8], ext: &str) {
        let kind = if ar { "ui_ar" } else { "ui_en" };
        let name = format!("{kind}.{}", if ext == "otf" || ext == "ttc" { ext } else { "ttf" });
        let ok = if ar { self.g.set_ar_font(Some(data)) } else { self.g.set_en_font(Some(data)) };
        if data.is_empty() || !ok { return self.say("الملف هذا ما هو خط صالح") }
        let dir = DATA.join("fonts");
        let _ = std::fs::create_dir_all(&dir);
        let old = if ar { self.cfg.ui_font_ar.clone() } else { self.cfg.ui_font_en.clone() };
        if old != name && !old.is_empty() { let _ = std::fs::remove_file(dir.join(&old)); }
        if std::fs::write(dir.join(&name), data).is_err() { self.say("ما قدرنا نحفظ الخط"); }
        if ar { self.cfg.ui_font_ar = name; } else { self.cfg.ui_font_en = name; }
        self.save_cfg();
        self.say("تم تغيير خط الواجهة");
    }
    pub fn drop_ui_font(&mut self, ar: bool) {
        if ar {
            self.g.set_ar_font(None);
            let _ = std::fs::remove_file(DATA.join("fonts").join(&self.cfg.ui_font_ar));
            self.cfg.ui_font_ar.clear();
        } else {
            self.g.set_en_font(None);
            let _ = std::fs::remove_file(DATA.join("fonts").join(&self.cfg.ui_font_en));
            self.cfg.ui_font_en.clear();
        }
        self.save_cfg();
        self.say("رجع الخط الافتراضي");
    }
    fn drop_font(&mut self) {
        self.g.own_font(None);
        let _ = std::fs::remove_file(DATA.join("fonts").join(&self.cfg.sub_font));
        self.cfg.sub_font.clear();
        if self.cfg.sub.face == 3 { self.cfg.sub.face = SubStyle::default().face; }
        self.save_cfg();
    }

    // ---------------------------------------------------------------- look

    fn style_slider(&mut self, a: R, label: &str, val: String, f: f32, set: Set) {
        self.g.text(label, r(a.right() - 120., a.y, 120., a.h), t(16., W::Bold, HI).mid());
        self.g.text(&val, r(a.x, a.y, 62., a.h), t(14., W::Bold, MUTED).left().mid());
        // The bar itself always fills left to right.
        let b = self.g.place(r(a.x + 70., a.y + a.h / 2. - 2.5, a.w - 204., 5.));
        let m = self.g.mirror(None);
        self.g.fill(b, 2.5, C(0xffffff, 0.18));
        self.g.fill(r(b.x, b.y, b.w * f, b.h), 2.5, ACC);
        let k = self.grip(label, r(b.x, a.y, b.w, a.h));
        self.knob(b.x + b.w * f, b.y + 2.5, 40., 26., k);
        self.g.mirror(m);
        self.slider(self.g.place(r(b.x, a.y, b.w, a.h)), move |a, f, done| { set(a, f); a.dirty = true; if done { a.save_cfg(); } });
    }
    fn swatches(&mut self, a: R, label: &str, cur: u32, set: fn(&mut App, u32)) {
        self.g.text(label, r(a.right() - 120., a.y, 120., a.h), t(16., W::Bold, HI).mid());
        for (i, c) in COLORS.into_iter().enumerate() {
            let q = r(a.right() - 162. - i as f32 * 34., a.y + a.h / 2. - 13., 26., 26.);
            if q.x < a.x { break }
            self.g.circle(q.x + 13., q.y + 13., 13., raw(c));
            self.g.stroke(q.grow(if c == cur { 3. } else { 0. }), 20., C(0xffffff, if c == cur { 1. } else { 0.25 }), if c == cur { 2. } else { 1. });
            self.hit(q.grow(4.), move |a| { set(a, c); a.save_cfg(); });
        }
    }
    /// Every control of the subtitle look, in the player's menu and in the settings alike. Returns the height used.
    pub fn style_rows(&mut self, x: f32, y0: f32, w: f32) -> f32 {
        let s = self.cfg.sub.clone();
        let mut y = y0;
        let mut row = |h: f32| { let a = r(x, y, w, h); y += h + 4.; a };
        let a = row(44.);
        self.g.text("نوع الخط", r(a.right() - 120., a.y, 120., a.h), t(16., W::Bold, HI).mid());
        // Each choice is written in its own letterforms.
        let mut px = a.right() - 130.;
        for (i, l) in ["عادي", "ممطط", "ممطط عريض"].into_iter().enumerate() {
            let mut st = t(17., if i == 2 { W::Black } else { W::Medium }, if s.face == i as u8 { ONA } else { HI }).center().mid();
            st.wide = i > 0;
            let pw = self.g.measure(l, 300., st).0 + 34.;
            let q = r(px - pw, a.y + 3., pw, 38.);
            let h = self.hov(q);
            self.g.fill(q, 19., if s.face == i as u8 { ACC } else { C(0xffffff, if h { 0.16 } else { 0.08 }) });
            self.g.text(l, q, st);
            self.hit(q, move |a| { a.cfg.sub.face = i as u8; a.save_cfg(); });
            px -= pw + 8.;
        }
        let a = row(44.);
        self.g.text("خطك الخاص", r(a.right() - 120., a.y, 120., a.h), t(16., W::Bold, HI).mid());
        let mut px = a.right() - 130.;
        if let Some(n) = self.g.own_name() {
            let on = s.face == 3;
            let st = t(17., W::Medium, if on { ONA } else { HI }).center().mid().verbatim().mine();
            let pw = (self.g.measure(&n, 400., st).0 + 34.).min(px - a.x - 96.);
            let q = r(px - pw, a.y + 3., pw, 38.);
            let h = self.hov(q);
            self.g.fill(q, 19., if on { ACC } else { C(0xffffff, if h { 0.16 } else { 0.08 }) });
            self.g.text(&n, r(q.x + 10., q.y, q.w - 20., q.h), st);
            self.hit(q, |a| { a.cfg.sub.face = 3; a.save_cfg(); });
            px -= pw + 8.;
            self.button(r(px - 38., a.y + 3., 38., 38.), icons::PLUS, "", false, |a| a.pick_font());
            self.button(r(px - 84., a.y + 3., 38., 38.), icons::TRASH, "", false, |a| a.drop_font());
        } else { self.button(r(px - 150., a.y + 3., 150., 38.), icons::PLUS, "اختر ملف خط", false, |a| a.pick_font()); }
        let a = row(38.); self.style_slider(a, "الحجم", format!("{:.0}%", s.size * 100.), (s.size - 0.5) / 1.7, |a, f| a.cfg.sub.size = 0.5 + f * 1.7);
        let a = row(38.); self.style_slider(a, "الارتفاع", format!("{:.0}%", s.pos * 100.), s.pos / 0.88, |a, f| a.cfg.sub.pos = f * 0.88);
        let a = row(38.); self.swatches(a, "لون الخط", s.color, |a, c| a.cfg.sub.color = c);
        let a = row(38.); self.style_slider(a, "سُمك الإطار", if s.edge < 0.1 { "بدون".into() } else { format!("{:.1}", s.edge) }, s.edge / 5., |a, f| a.cfg.sub.edge = if f < 0.02 { 0. } else { f * 5. });
        if s.edge > 0.05 { let a = row(38.); self.swatches(a, "لون الإطار", s.edge_color, |a, c| a.cfg.sub.edge_color = c); }
        let a = row(38.); self.style_slider(a, "الظل", if s.shadow < 0.02 { "بدون".into() } else { format!("{:.0}%", s.shadow * 100.) }, s.shadow, |a, f| a.cfg.sub.shadow = if f < 0.02 { 0. } else { f });
        let a = row(38.); self.style_slider(a, "الصندوق", if s.boxed < 0.02 { "بدون".into() } else { format!("{:.0}%", s.boxed * 100.) }, s.boxed, |a, f| a.cfg.sub.boxed = if f < 0.02 { 0. } else { f });
        if s.boxed > 0.01 { let a = row(38.); self.swatches(a, "لون الصندوق", s.box_color, |a, c| a.cfg.sub.box_color = c); }
        let a = row(42.);
        self.button(r(a.x, a.y + 2., 150., 38.), "", "رجّع الافتراضي", false, |a| { a.cfg.sub = SubStyle::default(); a.save_cfg(); });
        y - y0
    }

    // ---------------------------------------------------------------- sync

    /// Lines for the sync tab, whether they are the whole file, and the file to change over to when a line is picked.
    /// An embedded subtitle only gives up its lines as they pass, so an add-on's file in the same language stands in for it.
    fn cues_now(&mut self) -> (Option<Rc<Vec<Cue>>>, bool, Option<(String, String)>) {
        let Some(p) = &self.pl else { return (None, false, None) };
        if let Some(o) = &p.own { let u = o.0.clone(); return (self.matched(&u).or_else(|| self.load_cues(&u)), true, None) }
        let Some(t) = p.tracks.iter().find(|t| t.kind == "sub" && t.on) else { return (Some(Rc::new(vec![])), false, None) };
        let (seen, lang) = (Rc::new(p.seen.clone()), t.lang.clone());
        if let Some(u) = t.ext.clone() { return (self.load_cues(&u), true, None) }
        // A file that cannot be read makes room for the next one.
        for u in self.sub_files(&lang).into_iter().take(4) {
            match self.load_cues(&u.0) { Some(c) if c.is_empty() => continue, c => return (c, true, Some(u)) }
        }
        (Some(seen), false, None)
    }
    /// Lines of an add-on's file; None while it is on its way, empty when it cannot be read.
    pub fn load_cues(&mut self, url: &str) -> Option<Rc<Vec<Cue>>> {
        if let Some(c) = self.cues.get(url) { return c.clone() }
        self.cues.insert(url.into(), None);
        let url = url.to_string();
        self.spawn(async move {
            let mut v = vec![];
            for wait in [0, 300, 1200] {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                let got = async { HTTP.get(&url).timeout(Duration::from_secs(12)).send().await.ok()?.error_for_status().ok()?.bytes().await.ok() }.await;
                if let Some(b) = got { v = parse(&b); if !v.is_empty() { break } }
            }
            Box::new(move |a: &mut App| { a.got_cues(&url, v); a.dirty = true; }) as Job
        });
        None
    }
    fn got_cues(&mut self, url: &str, v: Vec<Cue>) {
        let bad = v.is_empty();
        self.cues.insert(url.into(), Some(Rc::new(v)));
        let Some(p) = &mut self.pl else { return };
        // A format we do not know is left to the video engine.
        if bad && let Some(o) = p.own.take_if(|o| o.0 == url) && let Some(m) = &self.mpv { m.cmd(&["sub-add", url, "select", "", &o.1]); }
        self.own_cue();
    }
    /// Shows an add-on's subtitle.
    pub fn use_file(&mut self, url: String, code: String) {
        // One that failed earlier gets another chance.
        if self.cues.get(&url).is_some_and(|c| c.as_ref().is_some_and(|c| c.is_empty())) { self.cues.remove(&url); }
        self.ai_stop();
        if let Some(m) = &self.mpv { m.set("sid", "no"); }
        let Some(p) = &mut self.pl else { return };
        p.own = Some((url.clone(), code));
        p.cue.clear();
        p.seen.clear();
        p.sub_done = true;
        self.load_cues(&url);
        self.own_cue();
    }
    /// Picks the line that belongs to this moment. True when it changed.
    pub fn own_cue(&mut self) -> bool {
        let Some(p) = &mut self.pl else { return false };
        let t = p.seek_to.unwrap_or(p.time) - p.sub_delay - self.cfg.sub_shift;
        let s = if let Some(o) = &p.own { p.fit.done.as_ref().filter(|d| d.0 == o.0).and_then(|d| d.1.as_ref()).or(self.cues.get(&o.0).and_then(|c| c.as_ref())).map(|c| line_at(c, t)).unwrap_or_default() }
            // An embedded one: by the times in the file, or what the engine says while a line is still on its way.
            else if let Some(r) = p.reader.as_ref().filter(|r| r.ok) { if r.misses(t) { p.raw.clone() } else { line_at(&r.lines, t) } } else { return false };
        if s == p.cue { return false }
        if std::env::var_os("RUSTEMIO_TEST").is_some() { eprintln!("shown  {:.2} {s:?}", p.time); }
        p.cue = s;
        self.dirty = true;
        true
    }
    /// "I just heard it": remembers the moment, and holds the film while the line is looked up.
    pub fn mark_heard(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if p.phase != Phase::Playing { return }
        p.mark = Some((p.time - if p.paused { 0. } else { REACT }).max(0.));
        p.menu = Menu::Subs;
        p.sub_tab = 2;
        self.scrolls.remove("cues");
        self.texts.remove(&Field::Cue);
        self.cue_jump = true;
        let whole = self.cues_now().1;
        if whole && self.pl.as_ref().is_some_and(|p| !p.paused) { self.pause(); }
    }
    /// Opens the tab. Embedded subtitles keep playing, so there the moment is marked only when asked for.
    pub fn open_sync(&mut self) {
        self.mark_heard();
        if !self.cues_now().1 { if let Some(p) = &mut self.pl { p.mark = None; } }
    }
    pub fn set_delay(&mut self, d: f64) {
        let Some(p) = &mut self.pl else { return };
        p.sub_delay = (d * 100.).round() / 100.;
        if p.ai.is_none() && let Some(m) = &self.mpv { m.set("sub-delay", &(p.sub_delay + self.cfg.sub_shift).to_string()); }
        self.own_cue();
        self.dirty = true;
    }
    /// A small step for what is being watched: earlier below zero, later above.
    pub fn shift_sub(&mut self, d: f64) {
        let Some(now) = self.pl.as_ref().map(|p| p.sub_delay + d) else { return };
        self.set_delay(now);
        self.say(format!("{} {}", crate::lang::pick("تأخير الترجمة", "Subtitle delay"), crate::lang::secs((now * 100.).round() / 100.)));
    }
    pub fn sync_tab(&mut self, b: R) {
        let (cues, whole, file) = self.cues_now();
        // Starting to search while the film runs means the line was just heard.
        if whole && self.focus == Some(Field::Cue) && self.pl.as_ref().is_some_and(|p| !p.paused) { self.mark_heard(); }
        let Some(p) = &self.pl else { return };
        let (delay, time) = (p.sub_delay, p.time);
        let mark = moment(p.mark, time, p.paused, whole);
        // What to do, then the moment the choice is measured against.
        let fitted = p.own.as_ref().is_some_and(|o| self.matched(&o.0).is_some());
        self.g.text(if fitted { "الترجمة مضبوطة على توقيت الملف. إذا بقى فرق، حرّكها من تحت" } else { "ابحث عن الجملة اللي سمعتها واضغطها، ويتعدل التأخير لحاله" }, r(b.x, b.y, b.w, 26.), t(15., W::Medium, MUTED).body());
        self.g.text(&format!("{} {}", crate::lang::pick("اللحظة", "Moment"), stamp_ar(mark)), r(b.x, b.y, 130., 26.), t(14., W::Bold, HI).left().body());
        self.button(r(b.x, b.y + 32., 158., 40.), "", "سمعتها الآن", true, |a| a.mark_heard());
        self.field(Field::Cue, r(b.x + 168., b.y + 32., b.w - 168., 40.), "اكتب كلمة، مثل: شكرا", icons::SEARCH);
        let list = r(b.x, b.y + 84., b.w, b.h - 84. - 54.);
        match cues {
            None => { self.g.spinner(list.x + list.w / 2., list.y + list.h / 2., 16., self.t0.elapsed().as_secs_f32()); self.animating = true; }
            Some(c) if c.is_empty() => {
                let s = if whole { "ما قدرنا نقرأ ملف هذه الترجمة. جرّب ترجمة ثانية" } else { "اختر ترجمة أول، أو خل الفيديو يمشي: أسطر الترجمة المدمجة تطلع هنا بعد ما تنعرض" };
                self.g.text(s, r(list.x + 40., list.y, list.w - 80., list.h), t(16., W::Bold, DIM).center().mid().lines(3));
            }
            Some(c) => {
                let q = norm(self.texts.get(&Field::Cue).map(|s| s.trim()).unwrap_or(""));
                let v: Vec<&Cue> = c.iter().filter(|c| q.is_empty() || norm(&c.text).contains(&q)).collect();
                let near = v.iter().enumerate().min_by(|a, b| (a.1.at + delay - mark).abs().total_cmp(&(b.1.at + delay - mark).abs())).map(|x| x.0).unwrap_or(0);
                // Matches start at the ones closest to the marked moment.
                if std::mem::take(&mut self.cue_jump) || self.cue_q != q { self.cue_q = q; let y = near as f32 * 46. - list.h / 2. + 23.; self.scrolls.insert("cues".into(), (y.max(0.), y.max(0.))); }
                if v.is_empty() { self.g.text("ما فيه سطر بهذه الكلمة", list, t(16., W::Bold, DIM).center().mid()); }
                let off = self.scroll("cues", list, v.len() as f32 * 46., false);
                self.clip(list);
                for (i, c) in v.iter().enumerate() {
                    let a = r(list.x, list.y + i as f32 * 46. - off, list.w, 42.);
                    if a.bottom() < list.y || a.y > list.bottom() { continue }
                    let on = delay + self.cfg.sub_shift;
                    let shown = time >= c.at + on && time < c.end + on;
                    let h = self.hov(a);
                    if h || i == near { self.g.fill(a, 10., C(0xffffff, if h { 0.13 } else { 0.06 })); }
                    let gap = mark - c.at - delay;
                    let tag = if h { crate::lang::secs(gap) } else { stamp_ar(c.at + delay) };
                    self.g.text(&tag, r(a.x + 12., a.y, 80., a.h), t(13., W::Bold, if h { HI } else { DIM }).left().mid().body());
                    self.g.text(&c.text.replace('\n', " "), r(a.x + 96., a.y, a.w - 110., a.h), t(16., W::Medium, if shown || i == near { HI } else { MUTED }).body().mid().verbatim());
                    let (at, file) = (c.at, file.clone());
                    self.hit(a, move |a| {
                        if let Some((u, code)) = file.clone() { a.use_file(u, code); }
                        a.set_delay(mark - at);
                        a.focus = None;
                        let d = a.pl.as_ref().map(|p| p.sub_delay).unwrap_or(0.);
                        // The film goes on from where it is; only the subtitles move.
                        if let Some(p) = &mut a.pl { p.mark = None; }
                        if a.pl.as_ref().is_some_and(|p| p.paused) { a.pause(); }
                        a.say(format!("{} {}", crate::lang::pick("تم الضبط. التأخير", "Done. Delay"), crate::lang::secs(d)));
                    });
                }
                self.unclip();
            }
        }
        let y = b.bottom() - 40.;
        self.g.text(&format!("{} {}", crate::lang::pick("التأخير", "Delay"), crate::lang::secs(delay)), r(b.right() - 150., y, 150., 38.), t(16., W::Bold, HI).mid());
        let mut x = b.right() - 160.;
        for (l, d, w) in [("+0.5", 0.5, 58.), ("أأخر شوي", 0.1, 102.), ("أبكر شوي", -0.1, 102.), ("−0.5", -0.5, 58.)] { self.button(r(x - w, y, w, 38.), "", l, false, move |a| { let c = a.pl.as_ref().map(|p| p.sub_delay).unwrap_or(0.); a.set_delay(c + d); }); x -= w + 6.; }
        self.button(r(b.x, y, 92., 38.), "", "تصفير", false, |a| a.set_delay(0.));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srt_vtt_ass_and_cp1256() {
        let v = parse("1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Thank you</i>\r\n\r\n2\r\n01:00:04,000 --> 01:00:05,000 align:start\r\n{\\an8}شكرًا\r\nلك\r\n".as_bytes());
        assert_eq!(v, vec![Cue { at: 1.5, end: 3., text: "Thank you".into() }, Cue { at: 3604., end: 3605., text: "شكرًا\nلك".into() }]);
        assert_eq!(parse(b"WEBVTT\n\n01:02.250 --> 01:03.000\nHi")[0].at, 62.25);
        assert_eq!(parse(b"Dialogue: 0,0:00:02.00,0:00:03.00,Default,,0,0,0,,{\\b1}a, b\\Nc")[0].text, "a, b\nc");
        assert_eq!(parse(b"1\n00:00:01,000 --> 00:00:02,000\n\xd4\xdf\xd1\xc7")[0].text, "شكرا");
        assert!(norm("شُكرًا").contains(&norm("شكرا")) && norm("إلى").contains("الي"));
    }
    #[test]
    fn arabic_marks() {
        assert_eq!(tidy("\"تريش) ذاهبة الى \"مونتريال)"), "\"تريش\" ذاهبة الى \"مونتريال\"");
        assert_eq!(tidy("(تريش\" ذاهبة الى (مونتريال\""), "\"تريش\" ذاهبة الى \"مونتريال\"");
        assert_eq!(tidy(")تريش( ذاهبة"), "(تريش) ذاهبة");
        assert_eq!(tidy("؟كيف حالك\n.بخير"), "كيف حالك؟\nبخير.");
        assert_eq!(tidy("كيفن), أنا أتحدث)"), "كيفن، أنا أتحدث");
        assert_eq!(tidy("قال ]نعم[ (وذهب"), "قال [نعم] وذهب");
        assert_eq!(tidy("وين رحت ? 1,500 ريال"), "وين رحت؟ 1,500 ريال");
        for ok in ["1) أول شي", "\"ثم ذهب", "أهلا :)", "(تريش) قالت \"نعم\"", "(قال \"نعم\")", "\"قال (نعم) وذهب\"", "...ثم ذهب", "Say \"hi)"] { assert_eq!(tidy(ok), *ok); }
    }
    #[test]
    fn line_of_the_moment() {
        let c = |at, end, s: &str| Cue { at, end, text: s.into() };
        let v = vec![c(1., 3., "a"), c(2., 5., "b"), c(10., 11., "c")];
        assert_eq!(line_at(&v, 0.5), "");
        assert_eq!(line_at(&v, 1.), "a");
        assert_eq!(line_at(&v, 2.5), "a\nb");
        assert_eq!(line_at(&v, 3.), "b");
        assert_eq!(line_at(&v, 7.), "");
        assert_eq!(line_at(&v, 10.9), "c");
        assert_eq!(line_at(&v, 11.), "");
    }
    #[test]
    fn sync_moment() {
        // Held on the mark.
        assert_eq!(moment(Some(99.5), 100., true, true), 99.5);
        // The film went on for 7 s: the old mark must not be used, playing or paused again.
        assert_eq!(moment(Some(99.5), 107., false, true), 106.5);
        assert_eq!(moment(Some(99.5), 107., true, true), 107.);
        // Embedded: the mark waits for the line to appear, then expires.
        assert_eq!(moment(Some(99.5), 107., false, false), 99.5);
        assert_eq!(moment(Some(99.5), 140., false, false), 139.5);
        assert_eq!(moment(None, 107., false, false), 106.5);
    }
    #[test]
    fn sound_notes() {
        assert_eq!(spoken("[موسيقى]\n- (يضحك) شكرًا لك"), "- شكرًا لك");
        assert_eq!(spoken("♪ la la ♪"), "la la");
        assert_eq!(spoken("- [door opens]"), "");
        assert_eq!(spoken("Wait... what?"), "Wait... what?");
    }
    #[test]
    fn chapter_names() {
        let s = crate::skip::chapters(r#"[{"title":"Prologue","time":0},{"title":"Opening","time":90},{"title":"Part A","time":180},{"title":"Ending","time":1300}]"#);
        assert_eq!((s.intro, s.outro), (Some((90., 180.)), Some(1300.)));
        assert!(crate::skip::chapters(r#"[{"title":"Chapter 1","time":0},{"title":"Chapter 2","time":300}]"#).intro.is_none());
    }
}
