//! The interface editor: a panel over the real home page, where every change shows at once. Also the user's own designs,
//! the code they are shared with, and the order of rows and menu entries.
use crate::{app::*, design::*, gfx::*, icons, lang};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// Everything the editor can change, as one piece: what undo goes back to, what is saved and what is shared.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Style { pub look: Look, pub theme: String, pub accent: u32, pub paint: [f32; 3], pub poster: u32, pub glass: u8, pub titles: bool,
    pub rows: Vec<String>, pub rows_off: Vec<String>, pub rows_alt: Vec<String>, pub nav: Vec<String>, pub nav_off: Vec<String> }

/// Ready themes, each a single touch: name, base, background of its own (hue, strength, brightness) and highlight.
const READY: [(&str, &str, [f32; 3], u32); 20] = [
    ("منتصف الليل", "midnight", [0.; 3], 0), ("فحم", "midnight", [0., 0., 0.03], 0xffffff), ("فضي", "midnight", [0.6, 0.06, 0.13], 0xe5e7eb),
    ("رمادي", "graphite", [0.; 3], 0), ("أبيض", "light", [0.; 3], 0), ("غيوم", "midnight", [0.58, 0.28, 0.16], 0xcbd5e1),
    ("أزرق ليلي", "navy", [0.; 3], 0), ("محيط", "midnight", [0.56, 0.7, 0.1], 0x38bdf8), ("كحلي", "midnight", [0.63, 0.62, 0.13], 0x818cf8),
    ("بنفسجي", "violet", [0.; 3], 0), ("شفق", "midnight", [0.78, 0.55, 0.1], 0xe879f9), ("نيون", "midnight", [0.76, 0.75, 0.06], 0x22d3ee),
    ("أخضر", "forest", [0.; 3], 0), ("زمرد", "midnight", [0.43, 0.6, 0.08], 0x34d399), ("نعناع", "midnight", [0.48, 0.35, 0.12], 0x5eead4),
    ("عنّابي", "crimson", [0.; 3], 0), ("ورد", "midnight", [0.94, 0.5, 0.1], 0xfb7185), ("خمري", "midnight", [0.96, 0.65, 0.09], 0xfda4af),
    ("رملي", "sand", [0.; 3], 0), ("ذهبي", "midnight", [0.12, 0.12, 0.05], 0xf4d58d),
];

pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let f = |n: f32| { let k = (n + h.rem_euclid(1.) * 6.) % 6.; ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u32 };
    f(5.) << 16 | f(3.) << 8 | f(1.)
}
pub fn sat(c: u32) -> f32 { let v = [16, 8, 0].map(|s| (c >> s & 255) as f32); let hi = v[0].max(v[1]).max(v[2]); if hi < 1. { 0. } else { (hi - v[0].min(v[1]).min(v[2])) / hi } }
pub fn bright(c: u32) -> f32 { (c >> 16 & 255).max(c >> 8 & 255).max(c & 255) as f32 / 255. }
pub fn hue(c: u32) -> f32 {
    let (r, g, b) = ((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi - lo < 1. { return 0. }
    let d = hi - lo;
    (if hi == r { (g - b) / d } else if hi == g { 2. + (b - r) / d } else { 4. + (r - g) / d }).rem_euclid(6.) / 6.
}
const MARK: &str = "RUSTEMIO-";
const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
fn pack(s: &Style) -> String {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
    let _ = z.write_all(&serde_json::to_vec(s).unwrap_or_default());
    let mut o = MARK.to_string();
    for c in z.finish().unwrap_or_default().chunks(3) {
        let n = c.iter().fold(0u32, |a, b| a << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..=c.len() { o.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char); }
    }
    o
}
fn unpack(s: &str) -> Option<Style> {
    use std::io::Read;
    let s = s.trim().strip_prefix(MARK).filter(|s| s.len() < 20_000)?;
    let v: Option<Vec<u32>> = s.bytes().map(|b| ABC.iter().position(|a| *a == b).map(|i| i as u32)).collect();
    let mut b = vec![];
    for c in v?.chunks(4) { let n = c.iter().fold(0, |a, x| a << 6 | x) << (6 * (4 - c.len())); b.extend((0..c.len() - 1).map(|i| (n >> (16 - 8 * i)) as u8)); }
    let mut j = vec![];
    flate2::read::ZlibDecoder::new(&b[..]).take(200_000).read_to_end(&mut j).ok()?;
    serde_json::from_slice::<Style>(&j).ok().map(sane)
}
/// Keeps values that came from outside within what the app can draw.
fn sane(mut s: Style) -> Style {
    let l = &mut s.look;
    let f = |v: f32, a: f32, b: f32| if v.is_finite() { v.clamp(a, b) } else { a };
    (l.nav, l.hero, l.corners, l.air, l.ambient, l.hover) = (l.nav.min(3), l.hero.min(3), l.corners.min(3), l.air.min(2), l.ambient.min(2), l.hover.min(2));
    (l.back, l.head, l.turn) = (l.back.min(2), l.head.min(2), l.turn.min(60));
    (l.round, l.space, l.tall) = (f(l.round, 0., 2.2), f(l.space, 0., 44.), f(l.tall, 0.7, 1.4));
    s.paint = [f(s.paint[0], 0., 1.), f(s.paint[1], 0., 0.8), f(s.paint[2], 0., 0.2)];
    (s.poster, s.glass, s.accent) = (s.poster.clamp(60, 170), s.glass.min(2), s.accent & 0xffffff);
    for v in [&mut s.rows, &mut s.rows_off, &mut s.rows_alt, &mut s.nav, &mut s.nav_off] { v.truncate(200); }
    s
}
/// `items` in the order the user gave them; what they have not placed keeps its turn at the end.
fn arrange<T>(mut items: Vec<T>, id: impl Fn(&T) -> String, order: &[String]) -> Vec<T> {
    if !order.is_empty() { items.sort_by_key(|x| { let i = id(x); order.iter().position(|o| *o == i).unwrap_or(usize::MAX) }); }
    items
}
fn flip(v: &mut Vec<String>, id: &str) { match v.iter().position(|x| x == id) { Some(i) => { v.remove(i); } None => v.push(id.into()) } }

/// What a row is called by, whatever its place among the add-ons.
pub fn row_id(r: &Row) -> String {
    match &r.more { Some(q) => format!("{}/{}@{}", q.path.r#type, q.path.id, q.base.host_str().unwrap_or("")), None => r.key.clone() }
}

impl App {
    pub fn style(&self) -> Style {
        let c = &self.cfg;
        Style { look: c.look, theme: c.theme.clone(), accent: c.accent, paint: c.paint, poster: c.poster, glass: c.glass, titles: c.titles, rows: c.rows.clone(), rows_off: c.rows_off.clone(), rows_alt: c.rows_alt.clone(), nav: c.nav.clone(), nav_off: c.nav_off.clone() }
    }
    fn wear(&mut self, s: Style) {
        let c = &mut self.cfg;
        c.look = s.look;
        c.theme = theme(&s.theme).id.into();
        (c.accent, c.paint, c.poster, c.glass, c.titles) = (s.accent, s.paint, s.poster, s.glass, s.titles);
        (c.rows, c.rows_off, c.rows_alt, c.nav, c.nav_off) = (s.rows, s.rows_off, s.rows_alt, s.nav, s.nav_off);
        self.save_cfg();
        crate::apply_theme(self);
        self.dirty = true;
    }
    /// Remembers how things are before a change.
    fn mark(&mut self) {
        let s = self.style();
        if self.undo.last() != Some(&s) { self.undo.push(s); }
        if self.undo.len() > 60 { self.undo.remove(0); }
    }
    pub fn open_studio(&mut self) {
        if self.page != Page::Home { self.go(Page::Home); }
        self.studio = true;
        self.undo.clear();
    }
    /// Every row the home page can have, in the user's order, shown or not.
    pub fn all_rows(&self) -> Vec<Row> {
        let row = |key: &str, title: &str, cards| Row { key: key.into(), title: title.into(), cards, ..Default::default() };
        let mut v = vec![row("cont", "أكمل المشاهدة", self.cont.clone()), row("services", "المنصات", Default::default())];
        v.extend(self.rows.iter().take(2).cloned());
        v.push(row("anime", "أنمي", self.anime[0].clone()));
        v.push(row("animef", "أفلام أنمي", self.anime[1].clone()));
        v.push(row("sets", "سلاسل الأفلام", self.sets.clone()));
        v.extend(self.ar_rows.iter().cloned());
        v.extend(self.rows.iter().skip(2).cloned());
        arrange(v, row_id, &self.cfg.rows)
    }
    pub fn row_on(&self, id: &str) -> bool { match id { "services" => self.cfg.services, "sets" => self.cfg.sets, "anime" | "animef" if !self.cfg.anime => false, i => !self.cfg.rows_off.iter().any(|x| x == i) } }
    /// Entries of the main menu; the settings and the home page are always there.
    pub fn nav_items(&self, all: bool) -> Vec<(Page, &'static str, &'static str)> {
        let v = vec![(Page::Home, icons::HOME, "الرئيسية"), (Page::Discover, icons::COMPASS, "استكشف"), (Page::Library, icons::LIBRARY, "مكتبتي"), (Page::Calendar, icons::CALENDAR, "التقويم"), (Page::Addons, icons::PUZZLE, "الإضافات"), (Page::Settings, icons::GEAR, "الإعدادات")];
        let mut v = arrange(v, |x| format!("{:?}", x.0), &self.cfg.nav);
        v.retain(|x| all || matches!(x.0, Page::Home | Page::Settings) || !self.cfg.nav_off.contains(&format!("{:?}", x.0)));
        v
    }

    // ------------------------------------------------------------ parts

    fn s_head(&mut self, x: f32, y: &mut f32, w: f32, s: &str) { self.g.text(s, r(x, *y, w, 28.), t(16., W::Black, HI)); *y += 34.; }
    fn s_pick<V: PartialEq + Clone + 'static>(&mut self, x: f32, y: &mut f32, w: f32, label: &str, cur: V, opts: Vec<(&str, V)>, set: fn(&mut App, V)) {
        self.g.text(label, r(x, *y, w, 24.), t(14., W::Bold, C(0xd0d0d6, 1.)));
        *y += 28.;
        // The choices share one bar; the chosen one lies on it.
        let bar = r(x, *y, w, 38.);
        self.g.fill(bar, 13., C(0xffffff, 0.08));
        let cw = (w - 6.) / opts.len() as f32;
        // The colour runs from one to the other instead of jumping.
        if let Some(i) = opts.iter().position(|o| o.1 == cur) {
            let d = self.drop_at(label, bar.right() - 3. - (i as f32 + 0.5) * cw);
            let (dw, dh) = (cw * (1. + d.1 * 0.7), 32. / (1. + d.1 * 0.4));
            let q = r((d.0 - dw / 2.).max(bar.x + 2.), bar.y + 19. - dh / 2., dw, dh);
            self.g.fill(r(q.x, q.y, q.w.min(bar.right() - 2. - q.x), q.h), 11., ACC);
        }
        for (i, (l, v)) in opts.into_iter().enumerate() {
            let a = r(bar.right() - 3. - (i + 1) as f32 * cw, bar.y + 3., cw, 32.);
            let on = v == cur;
            if on {} else if self.hov(a) { self.g.fill(a, 11., C(0xffffff, 0.1)); }
            self.g.text(l, a, t(13., W::Bold, if on { ONA } else { HI }).center().mid());
            self.hit(a, move |a| { a.mark(); set(a, v.clone()); a.save_cfg(); });
        }
        *y += 50.;
    }
    fn s_slide(&mut self, x: f32, y: &mut f32, w: f32, label: &str, val: String, f: f32, hues: bool, set: fn(&mut App, f32)) {
        self.g.text(label, r(x + 60., *y, w - 60., 24.), t(14., W::Bold, C(0xd0d0d6, 1.)));
        self.g.text(&val, r(x, *y, 80., 24.), t(13., W::Bold, HI).left().verbatim());
        let b = self.g.place(r(x + 8., *y + 36., w - 16., 6.));
        let m = self.g.mirror(None);
        if hues { for i in 0..24 { self.g.fill(r(b.x + b.w * i as f32 / 24., b.y, b.w / 24. + 0.5, 6.), 0., raw(hsv((i as f32 + 0.5) / 24., 0.7, 0.95))); } }
        else { self.g.fill(b, 3., C(0xffffff, 0.16)); self.g.fill(r(b.x, b.y, b.w * f, 6.), 3., ACC); }
        let k = self.grip(label, r(b.x, b.y - 12., b.w, 30.));
        self.knob(b.x + b.w * f, b.y + 3., 44., 29., k);
        self.g.mirror(m);
        self.slider(self.g.place(r(b.x, *y + 24., b.w, 30.)), move |a, f, done| { if !a.dragging() { a.mark(); } set(a, f); a.dirty = true; if done { a.save_cfg(); } });
        *y += 62.;
    }
    fn s_flag(&mut self, x: f32, y: &mut f32, w: f32, label: &str, on: bool, set: fn(&mut App, bool)) {
        let a = r(x, *y, w, 42.);
        if self.hov(a) { self.g.fill(a.grow(4.), 12., C(0xffffff, 0.05)); }
        self.g.text(label, r(x + 72., a.y, w - 72., a.h), t(14.5, W::Bold, HI).mid());
        self.switch(&format!("flag{label}"), r(x + 2., a.y + 9., 54., 24.), on, a);
        self.hit(a, move |a| { a.mark(); set(a, !on); a.save_cfg(); });
        *y += 48.;
    }
    /// Entries to be dragged into order and shown or hidden; `alt` is the other shape of a row.
    fn s_list(&mut self, x: f32, y: &mut f32, w: f32, nav: bool, items: Vec<(String, String, Option<bool>, Option<bool>)>) {
        const RH: f32 = 48.;
        let (top, n) = (*y, items.len() as f32);
        self.sub_top = top;
        let held = self.sub_drag.clone();
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|i| held.as_ref().is_some_and(|h| h.0 == items[*i].0));
        let ids: Rc<Vec<String>> = Rc::new(items.iter().map(|i| i.0.clone()).collect());
        let view = r(0., 90., self.g.w, self.g.h);
        for i in order {
            let (id, name, on, alt) = items[i].clone();
            let place = self.anim(key(&format!("list{nav}{id}"), 0), i as f32);
            let mine = held.as_ref().filter(|h| h.0 == id);
            let ry = match mine { Some(h) => (self.mouse.1 - h.1).clamp(top - 6., top + (n - 1.) * RH + 6.), None => top + place * RH };
            let b = r(x, ry, w, RH - 6.);
            if b.bottom() < view.y || b.y > view.bottom() { continue }
            let hv = self.hov(b);
            self.g.fill(b, 12., if mine.is_some() { C(0x2c2c31, 1.) } else { C(0xffffff, if hv { 0.13 } else { 0.06 }) });
            if mine.is_some() { self.g.stroke(b, 12., ACC, 1.5); }
            let on = on.unwrap_or(true);
            self.g.icon(icons::GRIP, b.right() - 20., b.y + b.h / 2., 18., C(0xffffff, if hv { 0.9 } else { 0.35 }), false);
            let tools = if alt.is_some() { 84. } else { 46. };
            self.g.text(&name, r(b.x + tools, b.y, b.w - tools - 38., b.h), t(14.5, W::Bold, if on { HI } else { DIM }).mid());
            let ids = ids.clone();
            let id2 = id.clone();
            self.slider(r(b.x + tools, b.y, b.w - tools, b.h), move |a, _, done| {
                let grab = match &a.sub_drag { Some(h) => h.1, None => { a.mark(); let g = a.mouse.1 - ry; a.sub_drag = Some((id2.clone(), g)); g } };
                let mut v = (*ids).clone();
                // The order may have moved on since this was drawn.
                let now = if nav { &a.cfg.nav } else { &a.cfg.rows };
                if now.len() == v.len() { v = now.clone(); }
                let to = ((a.mouse.1 - grab - a.sub_top) / RH).round().clamp(0., v.len() as f32 - 1.) as usize;
                if let Some(from) = v.iter().position(|x| *x == id2) && from != to { let x = v.remove(from); v.insert(to, x); if nav { a.cfg.nav = v; } else { a.cfg.rows = v; } }
                if done { a.sub_drag = None; a.save_cfg(); }
            });
            if items[i].2.is_some() {
                let e = r(b.x + 6., b.y + 3., 36., 36.);
                self.g.circle(e.x + 18., e.y + 18., 12., if on { ACC } else { C(0xffffff, 0.12) });
                if on { self.g.icon(icons::CHECK, e.x + 18., e.y + 18., 14., ONA, false); }
                let id = id.clone();
                self.hit(e, move |a| {
                    a.mark();
                    match (nav, &*id) { (true, i) => flip(&mut a.cfg.nav_off, i), (_, "services") => a.cfg.services = !a.cfg.services, (_, "sets") => a.cfg.sets = !a.cfg.sets,
                        // Both are off by the one switch in the settings: only the touched one comes back.
                        (_, i @ ("anime" | "animef")) if !a.cfg.anime => { a.cfg.anime = true; a.cfg.rows_off.retain(|x| x != i); let o = if i == "anime" { "animef" } else { "anime" }; if !a.cfg.rows_off.iter().any(|x| x == o) { a.cfg.rows_off.push(o.into()); } } (_, i) => flip(&mut a.cfg.rows_off, i) }
                    a.save_cfg();
                });
            }
            if let Some(alt) = alt {
                let e = r(b.x + 44., b.y + 3., 36., 36.);
                self.g.icon(icons::FIT, e.x + 18., e.y + 18., 18., if alt { HI } else { C(0xffffff, if self.hov(e) { 0.7 } else { 0.3 }) }, false);
                self.hit(e, move |a| { a.mark(); flip(&mut a.cfg.rows_alt, &id); a.save_cfg(); });
            }
        }
        *y += n * RH + 10.;
    }

    // ------------------------------------------------------------ the panel

    pub fn studio_rect(&self) -> R { r(16., 76., 372., self.g.h - 92.) }
    pub fn studio_ui(&mut self) {
        let k = self.anim(key("studio", 0), 1.);
        let full = self.studio_rect();
        let b = r(full.x - 24. * (1. - k), full.y, full.w, full.h);
        self.sheet(b, 26., C(0x0d0d0f, 0.96));
        // The settings must be readable over any picture.
        self.g.fill(b, 26., C(0x0d0d0f, 0.6));
        self.hit(b, |_| {});
        let (x, w) = (b.x + 18., b.w - 36.);
        self.g.text("محرر الواجهة", r(x + 96., b.y + 14., w - 96., 38.), t(22., W::Black, HI).mid());
        self.button(r(x, b.y + 14., 38., 38.), icons::CLOSE, "", false, |a| a.studio = false);
        let can = !self.undo.is_empty();
        self.g.fill(r(x + 46., b.y + 14., 38., 38.), 19., C(0xffffff, if can { 0.12 } else { 0.04 }));
        self.g.icon(icons::REFRESH, x + 65., b.y + 33., 17., C(0xffffff, if can { 1. } else { 0.25 }), false);
        if can { self.hit(r(x + 46., b.y + 14., 38., 38.), |a| if let Some(s) = a.undo.pop() { a.wear(s); a.say("رجعنا خطوة"); }); }
        let tabs = [(icons::DROP, "الثيمات"), (icons::FILM, "التصميم"), (icons::FIT, "الشكل"), (icons::LIST, "الصفوف"), (icons::GRIP, "القائمة")];
        let cw = w / tabs.len() as f32;
        for (i, (ic, l)) in tabs.into_iter().enumerate() {
            let a = r(x + w - (i + 1) as f32 * cw + 2., b.y + 62., cw - 4., 54.);
            let on = self.studio_tab == i as u8;
            let k = self.anim(key("studiotab", i), on as u8 as f32);
            self.g.fill(a, 14., C(0xffffff, if self.hov(a) { 0.08 } else { 0. }));
            self.g.fill(a, 14., ACC.a(k));
            let c = if on { ONA } else { MUTED };
            self.g.icon(ic, a.x + a.w / 2., a.y + 19., 18., c, false);
            self.g.text(l, r(a.x - 6., a.y + 31., a.w + 12., 18.), t(11.5, W::Bold, c).center());
            self.hit(a, move |a| { a.studio_tab = i as u8; a.scrolls.remove("Studio"); });
        }
        let area = r(b.x + 4., b.y + 126., b.w - 8., b.h - 138.);
        let off = self.scroll("Studio", area, self.studio_len, false);
        self.clip(area);
        let y0 = area.y + 6. - off;
        let mut y = y0;
        let c = self.cfg.clone();
        let l = c.look;
        match self.studio_tab {
            1 => {
                let tw = (w - 12.) / 2.;
                let th = tw * 0.56;
                self.s_head(x, &mut y, w, "تصاميم جاهزة");
                let grid = |a: &mut App, n: usize, y: f32| { let _ = &a; r(x + w - (n % 2 + 1) as f32 * tw - (n % 2) as f32 * 12., y + (n / 2) as f32 * (th + 38.), tw, th) };
                for (i, (name, d)) in DESIGNS.into_iter().enumerate() {
                    let a = grid(self, i, y);
                    let d = d.with(&l);
                    self.s_tile(a, name, d, l == d, true);
                    self.hit(r(a.x, a.y, a.w, a.h + 30.), move |a| { a.mark(); a.cfg.look = d; a.save_cfg(); });
                }
                y += DESIGNS.len().div_ceil(2) as f32 * (th + 38.) + 6.;
                self.s_head(x, &mut y, w, "تصاميمك");
                let now = self.style();
                for (i, s) in c.mine.iter().enumerate() {
                    let a = grid(self, i, y);
                    let on = *s == now;
                    self.s_tile(a, &format!("{} {}", lang::pick("تصميمي", "My design"), i + 1), s.look, on, false);
                    let s = s.clone();
                    self.hit(r(a.x, a.y, a.w, a.h + 30.), move |a| { a.mark(); a.wear(s.clone()); });
                    let q = r(a.x + 6., a.y + 6., 30., 30.);
                    self.g.circle(q.x + 15., q.y + 15., 13., C(0, 0.6));
                    self.g.icon(icons::TRASH, q.x + 15., q.y + 15., 14., raw(0xffffff), false);
                    self.hit(q, move |a| { if i < a.cfg.mine.len() { a.cfg.mine.remove(i); a.save_cfg(); } });
                }
                y += c.mine.len().div_ceil(2) as f32 * (th + 38.);
                self.button(r(x, y, w, 44.), icons::PLUS, "احفظ التصميم الحالي", true, |a| {
                    let s = a.style();
                    if a.cfg.mine.contains(&s) { return a.say("هذا التصميم محفوظ من قبل") }
                    if a.cfg.mine.len() >= 20 { a.cfg.mine.remove(0); }
                    a.cfg.mine.push(s);
                    a.save_cfg();
                    a.say("انحفظ في تصاميمك");
                });
                y += 52.;
                let half = (w - 8.) / 2.;
                self.button(r(x + half + 8., y, half, 40.), "", "انسخ كود التصميم", false, |a| { let s = pack(&a.style()); let ok = crate::copy_text(&s); a.say(if ok { "انتسخ الكود، أرسله لخويك" } else { "ما قدرنا ننسخ" }); });
                self.button(r(x, y, half, 40.), "", "الصق كود", false, |a| match unpack(&crate::clipboard()) { Some(s) => { a.mark(); a.wear(s); a.say("تم تركيب التصميم"); } None => a.say("ما فيه كود تصميم منسوخ") });
                y += 48.;
                self.button(r(x, y, w, 40.), "", "رجّع التصميم الأصلي", false, |a| { a.mark(); let d = Cfg::default(); let own = Style { look: d.look, theme: d.theme, poster: d.poster, glass: d.glass, titles: d.titles, ..Default::default() }; a.cfg.services = true; a.cfg.sets = true; a.wear(own); });
                y += 50.;
            }
            0 => {
                let light = c.theme == "light";
                let half = (w - 8.) / 2.;
                self.button(r(x + half + 8., y, half, 42.), icons::FILM, "من الصورة", l.ambient == 2, |a| { a.mark(); a.cfg.look.ambient = if a.cfg.look.ambient == 2 { 1 } else { 2 }; a.save_cfg(); });
                self.button(r(x, y, half, 42.), icons::DICE, "فاجئني", false, |a| {
                    a.mark();
                    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() / 100);
                    let (p, acc, back) = chance(n);
                    dark(a);
                    (a.cfg.paint, a.cfg.accent, a.cfg.look.back, a.cfg.look.glow) = (p, acc, back, false);
                    a.save_cfg();
                });
                y += 54.;
                // One slide colours everything: the background and what goes with it.
                let p = c.paint;
                self.s_slide(x, &mut y, w, "لون التطبيق", String::new(), if p[2] > 0. { p[0] } else { hue(theme(&c.theme).acc) }, true, |a, f| {
                    dark(a);
                    let v = if a.cfg.paint[2] > 0. { a.cfg.paint[2] } else { 0.1 };
                    a.cfg.paint = [f.min(0.995), if a.cfg.paint[1] > 0.2 { a.cfg.paint[1] } else { 0.55 }, v];
                    a.cfg.accent = hsv(f.min(0.995), 0.5, 1.);
                });
                let dark = if p[2] > 0. { p[2] } else { bright(theme(&c.theme).bg) };
                if !light { self.s_slide(x, &mut y, w, "غامق أو فاتح", format!("{:.0}%", dark * 500.), (dark / 0.2).min(1.), false, |a, f| { own(a); a.cfg.paint[2] = (f * 0.2).max(0.008); }); }
                self.s_head(x, &mut y, w, "ثيمات جاهزة");
                let cw = (w - 2. * 10.) / 3.;
                for (i, (name, id, p, acc)) in READY.into_iter().enumerate() {
                    let a = r(x + w - (i % 3 + 1) as f32 * cw - (i % 3) as f32 * 10., y + (i / 3) as f32 * 98., cw, 66.);
                    let on = c.theme == id && c.paint == p && c.accent == acc;
                    let q = themed(id, acc);
                    let (bg, up) = if p[2] > 0. { (hsv(p[0], p[1], p[2]), hsv(p[0], p[1], p[2] + 0.13)) } else { (q.bg, if id == "light" { 0xcfcfd6 } else { hsv(hue(q.raise), sat(q.raise), 0.24) }) };
                    // A small home page in its colours.
                    self.g.fill(a, 12., raw(bg));
                    self.g.fill(r(a.x + 7., a.y + 7., cw - 14., 27.), 6., raw(up));
                    self.g.fill(r(a.right() - 37., a.y + 21., 24., 8.), 4., raw(q.acc));
                    for j in 0..4 { let u = (cw - 14. - 15.) / 4.; self.g.fill(r(a.x + 7. + j as f32 * (u + 5.), a.y + 40., u, 19.), 4., raw(up)); }
                    self.g.stroke(a, 12., C(0xffffff, if on { 1. } else if self.hov(a) { 0.5 } else { 0.14 }), if on { 2.5 } else { 1. });
                    self.g.text(name, r(a.x, a.bottom() + 3., cw, 22.), t(12.5, W::Bold, if on { HI } else { MUTED }).center());
                    self.hit(r(a.x, a.y, cw, 92.), move |a| a.turn_page(move |a| { a.mark(); a.cfg.theme = id.into(); (a.cfg.paint, a.cfg.accent) = (p, acc); a.save_cfg(); crate::apply_theme(a); }));
                }
                y += READY.len().div_ceil(3) as f32 * 98. + 6.;
                let back = if l.glow { 3 } else { l.back };
                self.s_pick(x, &mut y, w, "خلفية الصفحات", back, vec![("سادة", 0), ("ضوء", 3), ("تدرج", 1), ("ضوئين", 2)], |a, v| (a.cfg.look.glow, a.cfg.look.back) = (v == 3, if v == 3 { 0 } else { v }));
                self.s_pick(x, &mut y, w, "الزجاج السائل", c.glass, vec![("شفاف", 1), ("ضبابي", 2), ("إيقاف", 0)], |a, v| a.cfg.glass = v);
                self.s_flag(x, &mut y, w, "إطار حول الزجاج", l.rim, |a, v| a.cfg.look.rim = v);
                let more = self.studio_more;
                self.button(r(x, y, w, 40.), if more { icons::CLOSE } else { icons::PLUS }, if more { "إخفاء التفاصيل" } else { "تحكم أدق بالألوان" }, false, |a| a.studio_more = !a.studio_more);
                y += 52.;
                if more {
                    self.s_pick(x, &mut y, w, "الألوان تتبع الصورة", l.ambient, vec![("قوي", 2), ("خفيف", 1), ("إيقاف", 0)], |a, v| a.cfg.look.ambient = v);
                    let acc = self.pal().acc;
                    self.s_slide(x, &mut y, w, "لون التمييز", String::new(), hue(acc), true, |a, f| { let s = sat(a.pal().acc); a.cfg.accent = hsv(f.min(0.995), if s > 0.1 { s } else { 0.62 }, 1.); });
                    self.s_slide(x, &mut y, w, "قوة لون التمييز", format!("{:.0}%", sat(acc) * 100.), sat(acc), false, |a, f| { let h = hue(a.pal().acc); a.cfg.accent = hsv(h, f.max(0.02), 1.); });
                    if !light {
                        self.s_slide(x, &mut y, w, "لون الخلفية", String::new(), p[0], true, |a, f| { own(a); a.cfg.paint[0] = f.min(0.995); if a.cfg.paint[1] < 0.2 { a.cfg.paint[1] = 0.45; } });
                        self.s_slide(x, &mut y, w, "قوة لون الخلفية", format!("{:.0}%", p[1] * 125.), p[1] / 0.8, false, |a, f| { own(a); a.cfg.paint[1] = f * 0.8; });
                    }
                }
            }
            2 => {
                self.s_slide(x, &mut y, w, "حجم البوسترات", format!("{}%", c.poster), (c.poster as f32 - 60.) / 110., false, |a, f| a.cfg.poster = (60. + f * 110.).round() as u32);
                let round = if l.round > 0. { l.round } else { [0.28, 0.62, 1., 1.6][l.corners.min(3) as usize] };
                self.s_slide(x, &mut y, w, "استدارة الحواف", format!("{:.0}%", round / 2.2 * 100.), round / 2.2, false, |a, f| a.cfg.look.round = (f * 2.2).max(0.02));
                let gap = self.gap();
                self.s_slide(x, &mut y, w, "المسافة بين البطاقات", format!("{gap:.0}"), (gap - 2.) / 42., false, |a, f| a.cfg.look.space = 2. + f * 42.);
                self.s_pick(x, &mut y, w, "حجم الواجهة", c.scale, vec![("90%", 90), ("100%", 100), ("115%", 115), ("130%", 130)], |a, v| { a.cfg.scale = v; crate::rescale(a); });
                self.s_pick(x, &mut y, w, "نوع الخط", l.plain, vec![("ممطط", false), ("عادي", true)], |a, v| a.cfg.look.plain = v);
                self.s_pick(x, &mut y, w, "عناوين الصفوف", l.head, vec![("صغير", 1), ("وسط", 0), ("كبير", 2)], |a, v| a.cfg.look.head = v);
                self.s_pick(x, &mut y, w, "العرض الكبير في الرئيسية", l.hero, vec![("عادي", 0), ("كامل", 1), ("إطار", 2), ("بدون", 3)], |a, v| a.cfg.look.hero = v);
                if l.hero < 3 { self.s_slide(x, &mut y, w, "ارتفاع العرض الكبير", format!("{:.0}%", l.tall * 100.), (l.tall - 0.7) / 0.7, false, |a, f| a.cfg.look.tall = 0.7 + f * 0.7); }
                if l.hero < 3 { self.s_pick(x, &mut y, w, "تبديل العرض الكبير", l.turn, vec![("5 ث", 5), ("9 ث", 9), ("20 ث", 20), ("ثابت", 0)], |a, v| { a.cfg.look.turn = v; a.hero_at = std::time::Instant::now(); }); }
                self.s_pick(x, &mut y, w, "شكل البطاقات", l.wide, vec![("بوستر طولي", false), ("صورة عريضة", true)], |a, v| a.cfg.look.wide = v);
                self.s_pick(x, &mut y, w, "البطاقة تحت المؤشر", l.hover, vec![("ترتفع وتلمع", 1), ("تكبر", 0), ("ثابتة", 2)], |a, v| a.cfg.look.hover = v);
                self.s_flag(x, &mut y, w, "أسماء تحت البطاقات", c.titles, |a, v| a.cfg.titles = v);
                self.s_flag(x, &mut y, w, "التقييم على البطاقة", l.stars, |a, v| a.cfg.look.stars = v);
                self.s_flag(x, &mut y, w, "خط خفيف حول البطاقات", l.edge, |a, v| a.cfg.look.edge = v);
                self.s_flag(x, &mut y, w, "صور مصغرة للعرض الكبير", l.thumbs, |a, v| a.cfg.look.thumbs = v);
                self.s_flag(x, &mut y, w, "العرض الكبير يدخل بحركة", l.settle, |a, v| { a.cfg.look.settle = v; a.hero_at = std::time::Instant::now(); });
                self.s_flag(x, &mut y, w, "كلام العرض الكبير في النص", l.mid, |a, v| a.cfg.look.mid = v);
                self.s_flag(x, &mut y, w, "أرقام العشرة الأوائل", l.rank, |a, v| a.cfg.look.rank = v);
            }
            3 => {
                self.g.text("اسحب الصف لمكانه. الدائرة تخفيه، والمستطيل يقلب شكل بطاقاته", r(x, y, w, 44.), t(13.5, W::Medium, MUTED).body().lines(2));
                y += 50.;
                let v = self.all_rows().into_iter().map(|q| { let i = row_id(&q); let on = self.row_on(&i); let alt = (i != "services").then(|| c.rows_alt.contains(&i)); (i, lang::tl(&q.title).to_string(), Some(on), alt) }).collect();
                self.s_list(x, &mut y, w, false, v);
            }
            _ => {
                self.s_pick(x, &mut y, w, "مكان القائمة", l.nav, vec![("جانبية", 0), ("نحيفة", 1), ("فوق", 2), ("عائمة", 3)], |a, v| a.cfg.look.nav = v);
                self.g.text("اسحب للترتيب، واضغط الدائرة للإخفاء", r(x, y, w, 24.), t(13.5, W::Medium, MUTED).body());
                y += 32.;
                let v = self.nav_items(true).into_iter().map(|(p, _, n)| { let i = format!("{p:?}"); let on = !c.nav_off.contains(&i); (i, lang::tl(n).to_string(), (!matches!(p, Page::Home | Page::Settings)).then_some(on), None) }).collect();
                self.s_list(x, &mut y, w, true, v);
                self.s_flag(x, &mut y, w, "زر المحرر في الرئيسية", c.pen, |a, v| a.cfg.pen = v);
            }
        }
        self.studio_len = y - y0 + 14.;
        self.unclip();
    }
    fn s_tile(&mut self, a: R, name: &str, l: Look, on: bool, own: bool) {
        let h = self.hov(r(a.x, a.y, a.w, a.h + 30.));
        set_corners(1.);
        self.sketch(a, l);
        self.g.stroke(a, 12., C(0xffffff, if on { 1. } else if h { 0.5 } else { 0.14 }), if on { 2.5 } else { 1. });
        self.apply_corners();
        let st = t(13.5, W::Bold, if on || h { HI } else { MUTED }).center();
        self.g.text(name, r(a.x, a.bottom() + 5., a.w, 24.), if own { st } else { st.verbatim() });
    }
}
fn dark(a: &mut App) { if a.cfg.theme == "light" { a.cfg.theme = "midnight".into(); crate::apply_theme(a); } }
/// A theme by chance whose highlight goes with its background: near it, a third of the circle away, or opposite.
fn chance(n: u32) -> ([f32; 3], u32, u8) {
    let part = |k: u32, m: u32| (n / k % m) as f32 / (m - 1).max(1) as f32;
    let h = part(1, 97);
    let away = [0., 0.08, 0.33, 0.5][(n / 97 % 4) as usize];
    ([h * 0.99, 0.3 + part(389, 13) * 0.4, 0.04 + part(5051, 11) * 0.09], hsv(h + away, 0.35 + part(1553, 7) * 0.3, 1.), (n / 701 % 3) as u8)
}
/// Starts a background of the user's own from the theme's.
fn own(a: &mut App) {
    dark(a);
    if a.cfg.paint[2] == 0. { let b = theme(&a.cfg.theme).bg; a.cfg.paint = [hue(b), sat(b).min(0.8), bright(b)]; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_designs() {
        let s = Style { look: DESIGNS[2].1, theme: "navy".into(), accent: 0x38bdf8, paint: [0.5, 0.4, 0.1], poster: 120, glass: 2, titles: true, rows: vec!["cont".into(), "movie/top@v3-cinemeta.strem.io".into()], ..Default::default() };
        let code = pack(&s);
        assert_eq!(unpack(&format!("  {code}\n")), Some(s.clone()));
        assert_eq!(unpack("hello"), None);
        assert_eq!(unpack(&code[..code.len() - 9]), None);
        let wild = unpack(&pack(&Style { poster: 90000, look: Look { tall: 1e9, nav: 77, ..s.look }, ..s })).unwrap();
        assert_eq!((wild.poster, wild.look.tall, wild.look.nav), (170, 1.4, 3));
    }
    #[test]
    fn colours() {
        assert_eq!((hsv(0., 1., 1.), hsv(1. / 3., 1., 1.), hsv(2. / 3., 1., 1.), hsv(0.2, 0., 1.)), (0xff0000, 0x00ff00, 0x0000ff, 0xffffff));
        for h in [0.05, 0.3, 0.55, 0.9] { assert!((hue(hsv(h, 0.6, 1.)) - h).abs() < 0.01); }
    }
    #[test]
    fn themes_read_well() {
        let light = |c: u32| 0.3 * (c >> 16 & 255) as f32 + 0.59 * (c >> 8 & 255) as f32 + 0.11 * (c & 255) as f32;
        for n in (0..10_000_000).step_by(9973) {
            let (p, acc, back) = chance(n);
            assert!(light(hsv(p[0], p[1], p[2])) < 45. && light(acc) > 90. && back < 3, "{n}: {p:?} {acc:06x}");
        }
        for (i, a) in READY.iter().enumerate() { assert_eq!(theme(a.1).id, a.1); assert!(READY[..i].iter().all(|b| b.0 != a.0 && (b.1, b.2, b.3) != (a.1, a.2, a.3))); }
    }
    #[test]
    fn order_of_rows() {
        let f = |o: &[&str]| arrange(vec!["a", "b", "c", "new"], |x| x.to_string(), &o.iter().map(|s| s.to_string()).collect::<Vec<_>>()).join("");
        assert_eq!((f(&[]), f(&["c", "gone", "a", "b"])), ("abcnew".into(), "cabnew".into()));
    }
}
