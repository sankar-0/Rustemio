//! Layouts: where navigation sits, how the home page opens, card shape, corners, and the episode list.
use crate::{app::*, ar, gfx::*, icons, views::soon_at};
use std::rc::Rc;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Look {
    /// 0 labelled rail, 1 slim rail, 2 bar on top, 3 floating dock.
    pub nav: u8,
    /// 0 full width, 1 nearly full screen, 2 framed card, 3 none.
    pub hero: u8,
    pub wide: bool,
    /// 0 sharp, 1 soft, 2 round, 3 rounder.
    pub corners: u8,
    /// Episodes in a strip along the bottom instead of a side list.
    pub strip: bool,
    /// Words of the big picture in the middle instead of the side.
    pub mid: bool,
    /// The first row counts down with large numbers.
    pub rank: bool,
    /// Room around cards: 0 normal, 1 close together, 2 airy.
    pub air: u8,
    /// A soft light in the accent colour from the top of the page.
    pub glow: bool,
    /// Player controls in a floating panel.
    pub float: bool,
    /// The app takes on the colour of the picture: 0 no, 1 softly, 2 strongly.
    pub ambient: u8,
    /// Card under the pointer: 0 grows, 1 rises with a shine, 2 stays.
    pub hover: u8,
    /// The big picture shows what comes next as small pictures, and moves in when it changes.
    pub thumbs: bool, pub settle: bool,
    /// Set by hand: corners, space between cards (0 leaves both to the choices above) and height of the big picture.
    pub round: f32, pub space: f32, pub tall: f32,
    /// Behind the pages: 0 plain, 1 a rising gradient, 2 two lights.
    pub back: u8,
    /// Labels in ordinary letterforms instead of elongated ones.
    pub plain: bool,
    /// Size of row titles: 0 normal, 1 small, 2 large.
    pub head: u8,
    /// A thin line around cards, and the rating on them.
    pub edge: bool, pub stars: bool,
    /// Seconds until the big picture changes; 0 leaves it.
    pub turn: u8,
    /// The light line around panels of glass.
    pub rim: bool,
}
impl Look {
    /// This layout with the finer choices of `o`, which have nothing to do with where things sit.
    pub fn with(self, o: &Look) -> Look { Look { back: o.back, plain: o.plain, head: o.head, edge: o.edge, stars: o.stars, turn: o.turn, rim: o.rim, ..self } }
}
impl Default for Look { fn default() -> Self { DESIGNS[0].1 } }
const fn look(nav: u8, hero: u8, wide: bool, corners: u8, strip: bool) -> Look { Look { nav, hero, wide, corners, strip, mid: false, rank: false, air: 0, glow: false, float: false, ambient: 1, hover: 1, thumbs: true, settle: true, round: 0., space: 0., tall: 1., back: 0, plain: false, head: 0, edge: false, stars: false, turn: 9, rim: true } }
pub const DESIGNS: [(&str, Look); 12] = [
    ("كلاسيكي", look(0, 0, false, 2, false)),
    ("سينما", look(2, 1, true, 1, true)),
    ("عائم", look(3, 2, false, 3, false)),
    ("بسيط", look(1, 3, false, 0, false)),
    ("مجلة", look(2, 2, false, 0, true)),
    ("لوحة", look(1, 0, true, 1, false)),
    ("مسرح", Look { mid: true, glow: true, float: true, ..look(2, 1, false, 2, true) }),
    ("العشرة الأوائل", Look { rank: true, air: 1, ..look(1, 0, false, 1, false) }),
    ("معرض", Look { mid: true, air: 2, glow: true, float: true, ..look(3, 2, false, 3, true) }),
    ("غامر", Look { ambient: 2, float: true, tall: 1.15, ..look(3, 1, true, 3, true) }),
    ("هادي", Look { ambient: 0, hover: 0, thumbs: false, settle: false, air: 2, ..look(1, 2, false, 1, false) }),
    ("مضغوط", Look { ambient: 1, tall: 0.7, space: 8., ..look(1, 0, false, 1, false) }),
];

impl App {
    /// Width taken by navigation on the right.
    pub fn nav(&self) -> f32 { match self.cfg.look.nav { 0 => 88., 1 => 64., _ => 0. } }
    /// Room kept free at the bottom of scrolling pages, for the dock.
    pub fn pad(&self) -> f32 { if self.cfg.look.nav == 3 { 92. } else { 0. } }
    pub fn poster_h(&self) -> f32 { (if self.cfg.look.wide { 158. } else { 222. }) * self.cfg.poster as f32 / 100. }
    /// Shape of a card in rows and grids.
    pub fn shape(&self, aspect: f32) -> f32 { if self.cfg.look.wide && aspect < 1. { 16. / 9. } else { aspect } }
    /// Space between two cards.
    pub fn gap(&self) -> f32 { if self.cfg.look.space > 0. { self.cfg.look.space } else { [18., 9., 30.][self.cfg.look.air.min(2) as usize] } }
    /// Light from the top, under everything else on the page.
    pub fn glow(&self) {
        let (w, h) = (self.g.w, self.g.h);
        if self.cfg.look.ambient > 0 && self.mood_now() > 0. && self.mood_k > 0.01 && self.cfg.theme != "light" && self.page != Page::Details {
            let k = self.mood_k * if self.cfg.look.ambient == 2 { 0.3 } else { 0.16 };
            let c = raw(self.mood_hex(230.));
            // The home page has its big picture at the top.
            if self.page != Page::Home { self.g.light(r(0., 0., w, h), 0., (w * 0.8, -h * 0.1), h * 0.95, c.a(k), false); }
            self.g.light(r(0., 0., w, h), 0., (w * 0.12, h * 1.12), h * 0.5, c.a(k), false);
        }
        match self.cfg.look.back {
            1 => self.g.grad(r(0., h * 0.62, w, h * 0.38 + 1.), ACC.a(0.), ACC.a(0.16), false),
            2 => {
                // The home page has its big picture at the top.
                if self.page != Page::Home { self.g.light(r(0., 0., w, h), 0., (w * 0.1, 0.), h * 0.7, ACC.a(0.17), false); }
                self.g.light(r(0., 0., w, h), 0., (w * 0.85, h * 1.08), h * 0.46, ACC.a(0.2), false);
            }
            _ => {}
        }
        if self.cfg.look.glow { self.g.grad(r(0., 0., self.g.w, self.g.h * 0.7), ACC.a(0.13), ACC.a(0.), false); }
    }
    pub fn apply_corners(&self) { set_corners(if self.cfg.look.round > 0. { self.cfg.look.round } else { [0.28, 0.62, 1., 1.6][self.cfg.look.corners.min(3) as usize] }) }

    /// How far the picture colours the app. Softly, it leaves a colour the user chose alone.
    pub fn mood_now(&self) -> f32 {
        let c = &self.cfg;
        let bg = if c.paint[2] > 0. && c.theme != "light" { crate::studio::hsv(c.paint[0], c.paint[1], c.paint[2]) } else { theme(&c.theme).bg };
        if c.look.ambient == 2 { 0.5 } else if crate::studio::sat(bg) > 0.2 { 0. } else { 0.26 }
    }
    /// The picture's colour at a given brightness.
    pub fn mood_hex(&self, top: f32) -> u32 {
        let m = self.mood.iter().fold(1f32, |a, b| a.max(*b));
        self.mood.iter().fold(0, |a, c| a << 8 | (c / m * top).clamp(0., 255.) as u32)
    }
    /// Lets the app's colours drift towards those of the picture on the page.
    pub fn follow_mood(&mut self) {
        let on = self.cfg.look.ambient > 0 && self.pl.is_none();
        let want = self.mood_want.take().filter(|_| on);
        let step = if self.cfg.motion { 1. - (-self.dt * 6.).exp() } else { 1. };
        let to = want.is_some() as u8 as f32;
        if let Some(c) = want {
            let c = [16, 8, 0].map(|s| (c >> s & 255) as f32);
            if self.mood_k < 0.02 { self.mood = c; }
            for i in 0..3 { let d = c[i] - self.mood[i]; if d.abs() > 1.5 { self.mood[i] += d * step; self.animating = true; } else { self.mood[i] = c[i]; } }
        }
        let d = to - self.mood_k;
        if d.abs() > 0.01 { self.mood_k += d * step; self.animating = true; } else { self.mood_k = to; }
    }
    pub fn nav_bar(&mut self) {
        let (w, h) = (self.g.w, self.g.h);
        let items = self.nav_items(false);
        let n6 = items.len() as f32;
        let party = self.cfg.party;
        let pen = self.page == Page::Home && self.cfg.pen && (self.cfg.look.nav != 2 || self.stack.is_empty());
        let over = matches!(self.page, Page::Home | Page::Details);
        let mut search = r((w - self.nav() - 460.) / 2., 18., 460., 44.);
        match self.cfg.look.nav {
            2 => {
                if over { self.g.grad(r(0., 0., w, 110.), C(0x050506, 0.9), C(0x050506, 0.), false); }
                self.g.icon(icons::MARK, w - 42., 40., 32., HI, true);
                let mut x = w - 78.;
                for (p, _, label) in items {
                    let on = self.page == p;
                    let tw = self.g.measure(label, 200., t(16., W::Bold, HI)).0;
                    let a = r(x - tw - 22., 18., tw + 22., 44.);
                    let k = self.anim(key("nav", p as usize), (on || self.hov(a)) as u8 as f32);
                    self.g.text(label, a, t(16., W::Bold, if k > 0.5 { HI } else { C(0x9a9aa2, 1.) }).center().mid());
                    let lw = (tw * 0.6) * if on { 1. } else { 0. };
                    if on { self.g.fill(r(a.x + (a.w - lw) / 2., a.bottom() - 5., lw, 3.), 1.5, ACC); }
                    self.hit(a, move |a| a.go(p));
                    x -= tw + 24.;
                }
                let left = (if self.stack.is_empty() && !pen { 130. } else { 184. }) + if party { 52. } else { 0. };
                search = r(left, 18., (x - left - 14.).clamp(120., 380.), 44.);
                if !self.stack.is_empty() { self.button(r(if party { 178. } else { 126. }, 18., 44., 44.), icons::BACK, "", false, |a| a.back()); }
            }
            3 => {
                let step = 78.;
                let b = r((w - n6 * step - 20.) / 2., h - 82., n6 * step + 20., 66.);
                if self.cfg.glass == 0 { self.g.fill(b.grow(1.), 33., C(0x050506, 0.6)); }
                self.sheet(b, 32., C(0x101012, 0.94));
                self.hit(b, |_| {});
                let spot = |i: usize| b.right() - 10. - (i as f32 + 0.5) * step;
                let place = items.iter().position(|x| x.0 == self.page);
                let bead = place.map(|i| self.drop_at("navbar", spot(i)));
                let pill = |x: f32| r(x - step / 2. + 2., b.y + 6., step - 4., 54.);
                // At rest it lies under the signs, on the move it runs over them.
                if let Some(d) = bead.filter(|d| d.2 < 0.05) { self.drop(pill(d.0), false, d); }
                for (i, (p, ic, label)) in items.into_iter().enumerate() {
                    let a = r(b.right() - 10. - (i + 1) as f32 * step, b.y + 5., step, 56.);
                    let on = self.page == p;
                    let k = self.anim(key("nav", i), (on || self.hov(a)) as u8 as f32);
                    let c = if on { ACC } else if k > 0.5 { HI } else { C(0xb4b4bc, 1.) };
                    self.g.icon(ic, a.x + a.w / 2., a.y + 20. - 3. * k * !on as u8 as f32, 21., c, false);
                    self.g.text(label, r(a.x - 4., a.y + 33., a.w + 8., 20.), t(11.5, W::Bold, c).center());
                    self.hit(a, move |a| a.go(p));
                }
                if let Some(d) = bead.filter(|d| d.2 >= 0.05) { self.drop(pill(d.0), false, d); }
            }
            n => {
                let nav = self.nav();
                if self.cfg.glass > 0 { self.sheet(r(w - nav + 2., 8., nav - 6., h - 16.), 24., C(0x050506, 0.72)); } else { self.g.fill(r(w - nav, 0., nav, h), 0., C(0x050506, if over { 0.72 } else { 1. })); }
                self.g.icon(icons::MARK, w - nav / 2., 40., if n == 0 { 38. } else { 30. }, HI, true);
                let step = ((h - 170.) / n6).min(if n == 0 { 82. } else { 60. });
                let top = if n == 0 { 90. } else { (h - n6 * step) / 2. };
                let place = items.iter().position(|x| x.0 == self.page);
                let bead = place.map(|i| self.drop_at("navside", top + (i as f32 + 0.5) * step - 4.));
                let pill = |y: f32| r(w - nav + 8., y - (step - 8.) / 2., nav - 16., step - 8.);
                if let Some(d) = bead.filter(|d| d.2 < 0.05) { self.drop(pill(d.0), true, d); }
                for (i, (p, ic, label)) in items.into_iter().enumerate() {
                    let a = r(w - nav + 8., top + i as f32 * step, nav - 16., step - 8.);
                    let on = self.page == p;
                    let h = self.hov(a);
                    let k = self.anim(key("nav", i), (on || h) as u8 as f32);
                    let c = if on { ACC } else if k > 0.5 { HI } else { C(0x9a9aa2, 1.) };
                    self.g.icon(ic, a.x + a.w / 2., a.y + a.h * if n == 0 { 0.36 } else { 0.5 }, 23., c, false);
                    if p == Page::Settings && self.has_update() { self.g.circle(a.x + a.w / 2. - 13., a.y + 12., 4.5, ACC); }
                    if n == 0 { self.g.text(label, r(a.x - 6., a.y + a.h * 0.58, a.w + 12., 22.), t(12.5, W::Bold, c).center()); }
                    else if h {
                        let tw = self.g.measure(label, 200., t(15., W::Bold, HI)).0 + 28.;
                        let q = r(a.x - tw - 10., a.y + a.h / 2. - 18., tw, 36.);
                        self.g.fill(q, 12., ACC);
                        self.g.text(label, q, t(15., W::Bold, ONA).center().mid());
                    }
                    self.hit(a, move |a| a.go(p));
                }
                if let Some(d) = bead.filter(|d| d.2 >= 0.05) { self.drop(pill(d.0), true, d); }
            }
        }
        if self.page != Page::Details { self.field(Field::Search, search, "ابحث بالاسم أو بوصف القصة، أو الصق رابطًا", icons::SEARCH); }
        self.button(r(20., 18., 44., 44.), icons::FULL, "", false, crate::toggle_fullscreen);
        let av_btn = r(72., 18., 44., 44.);
        let av_hov = self.hov(av_btn);
        let my_name = self.profile_name();
        let my_av = self.cfg.avatar;
        let my_av_url = self.cfg.avatar_url.clone();
        if av_hov { self.g.circle(av_btn.x + 22., av_btn.y + 22., 24., ACC); }
        crate::friends::draw_avatar(&self.g, &mut self.img, av_btn.grow(-2.), my_av, &my_av_url, &my_name, Some(!self.cfg.appear_offline), true);
        if av_hov {
            self.g.circle(av_btn.x + 22., av_btn.y + 22., 20., C(0, 0.62));
            self.g.icon(icons::PEN, av_btn.x + 22., av_btn.y + 22., 20., HI, false);
        }
        // Where it really is: for English the page is mirrored, but no longer when the click comes.
        let from = self.g.place(av_btn);
        self.hit(av_btn, move |a| {
            a.modal = Modal::Account;
            a.focus = None;
            a.popup.start(from);
        });
        if pen { self.button(r(124., 18., 44., 44.), icons::PEN, "", self.studio, |a| if a.studio { a.studio = false } else { a.open_studio() }); }
        if party {
            let a = r(if pen { 176. } else { 124. }, 18., 44., 44.);
            self.button(a, icons::PARTY, "", self.party.is_some(), |a| a.party_open_ui());
            if let Some(n) = self.party.as_ref().map(|p| p.count()).filter(|n| *n > 1) { let q = r(a.right() - 14., a.y - 4., 20., 20.); self.g.fill(q, 10., HI); self.g.text(&n.to_string(), q, t(12., W::Black, BG).center().mid()); }
        }
        if self.cfg.look.nav != 2 && !self.stack.is_empty() { self.button(r(w - self.nav() - 62., 18., 44., 44.), icons::BACK, "", false, |a| a.back()); }
    }

    /// Small drawing of a layout.
    pub fn sketch(&self, a: R, l: Look) {
        let (g, d, m) = (&self.g, C(0xffffff, 0.22), C(0xffffff, 0.42));
        g.fill(a, 12., C(0x050506, 1.));
        if l.glow { g.grad(r(a.x + 4., a.y + 2., a.w - 8., a.h * 0.7), ACC.a(0.2), ACC.a(0.), false); }
        let (mut right, mut y) = (a.right() - 8., a.y + 8.);
        match l.nav {
            0 | 1 => { let nw = if l.nav == 0 { 16. } else { 9. }; g.fill(r(right - nw, a.y + 8., nw, a.h - 16.), 3., d); right -= nw + 6.; }
            2 => { for i in 0..4 { g.fill(r(right - 18. - i as f32 * 23., y, 18., 5.), 2., if i == 0 { ACC } else { d }); } y += 12.; }
            _ => {}
        }
        let left = a.x + 8.;
        let w = right - left;
        let hh = a.h * [0.42, 0.55, 0.4, 0.][l.hero.min(3) as usize];
        let rad = [0., 2., 4., 7.][l.corners.min(3) as usize];
        if hh > 0. {
            let q = if l.hero == 2 { r(left + 5., y + 2., w - 10., hh - 4.) } else { r(left, y, w, hh) };
            g.fill(q, rad, d);
            let c = q.x + q.w / 2.;
            g.fill(r(if l.mid { c - 20. } else { q.right() - 46. }, q.bottom() - 18., 40., 5.), 2., m);
            g.fill(r(if l.mid { c - 10. } else { q.right() - 26. }, q.bottom() - 10., 20., 6.), rad.min(3.), ACC);
            y += hh + 6.;
        }
        let cw = if l.wide { 34. } else { 17. };
        let ch = if l.wide { 20. } else { 26. };
        let gap = [5., 2.5, 9.][l.air.min(2) as usize];
        let mut first = l.rank;
        while y + ch * 0.6 < a.bottom() - 6. {
            let mut x = right - cw;
            let mut n = 1;
            while x >= left {
                if first {
                    x -= 9.;
                    if x < left || n > 9 { break }
                    g.text(&n.to_string(), r(x + cw - 3., y + 2., 14., ch), t(17., W::Black, HI).center().verbatim());
                    n += 1;
                }
                g.fill(r(x, y, cw, ch.min(a.bottom() - 6. - y)), rad, m);
                x -= cw + gap;
            }
            first = false;
            y += ch + gap + 1.;
        }
        if l.nav == 3 { g.fill(r(a.x + a.w / 2. - 36., a.bottom() - 17., 72., 11.), 5.5, C(0x17171a, 1.)); for i in 0..5 { g.circle(a.x + a.w / 2. - 24. + i as f32 * 12., a.bottom() - 11.5, 2.5, if i == 4 { ACC } else { HI }); } }
    }
    pub fn designs(&mut self, y: &mut f32) {
        let w = self.g.w - self.nav();
        self.g.text("تصاميم جاهزة", r(30., *y, w - 260., 28.), t(17., W::Bold, HI));
        let tw = (w - 260. - 2. * 14.) / 3.;
        let th = tw * 0.52;
        for (i, (name, l)) in DESIGNS.into_iter().enumerate() {
            let a = r(w - 230. - (i % 3 + 1) as f32 * tw - (i % 3) as f32 * 14., *y + 36. + (i / 3) as f32 * (th + 46.), tw, th);
            let l = l.with(&self.cfg.look);
            let (on, h) = (self.cfg.look == l, self.hov(r(a.x, a.y, a.w, a.h + 34.)));
            set_corners(1.);
            self.sketch(a, l);
            self.g.stroke(a, 12., C(0xffffff, if on { 1. } else if h { 0.5 } else { 0.14 }), if on { 2.5 } else { 1. });
            self.apply_corners();
            self.g.text(name, r(a.x, a.bottom() + 6., a.w, 26.), t(15., W::Bold, if on || h { HI } else { MUTED }).center());
            self.hit(r(a.x, a.y, a.w, a.h + 34.), move |a| { a.cfg.look = l; a.save_cfg(); a.scrolls.retain(|k, _| k == "Settings"); });
        }
        *y += 36. + DESIGNS.len().div_ceil(3) as f32 * (th + 46.) + 4.;
    }

    /// Episodes as large cards along the bottom of the details page.
    pub fn episode_strip(&mut self, top: f32, w: f32) {
        let mut x = w - 40.;
        let label = |s: u32| crate::lang::season(s);
        for s in self.det.seasons.clone() { if x < 140. { break } x = self.pill(x, top, &label(s), s == self.season, move |a| { a.season = s; a.scrolls.remove("strip"); }); }
        let eps: Vec<Rc<Ep>> = self.det.eps.iter().filter(|e| e.season == self.season).cloned().collect();
        let names = if self.cfg.arabic { ar::episodes(&self.det.id) } else { Default::default() };
        let spoil = self.core.read().ctx.profile.settings.hide_spoilers;
        let (cw, ch) = (232., 130.);
        let area = r(0., top + 44., w, ch + 62.);
        let len = eps.len() as f32 * (cw + 16.) + 64.;
        // Opens on the episode that comes next.
        if !eps.is_empty() && !self.scrolls.contains_key("strip") {
            let i = self.next_ep().and_then(|n| eps.iter().position(|e| e.id == n)).unwrap_or(0) as f32;
            let o = (i * (cw + 16.)).min((len - w).max(0.));
            self.scrolls.insert("strip".into(), (o, o));
        }
        if self.hov(area) && self.wheel != 0. && !self.shift { let d = -self.wheel * 260.; self.wheel = 0.; self.scroll_by("strip", d); }
        let off = self.scroll("strip", area, len, true);
        self.clip(area);
        for (i, e) in eps.iter().enumerate() {
            let a = r(w - 40. - cw - i as f32 * (cw + 16.) + off, area.y + 6., cw, ch);
            if a.right() < 0. || a.x > w { continue }
            let hv = self.hov(r(a.x, a.y, a.w, a.h + 50.));
            if !soon_at(e.date) { self.ep_seen(&e.id); }
            if hv && !soon_at(e.date) { self.intend(&e.id); }
            let n = names.get(&e.id);
            let name = n.map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or(e.name.clone());
            self.g.fill(a, 12., C(0x1c1c20, 1.));
            if !(spoil && !e.watched) { self.thumb(n.map(|n| n.thumb.clone()), e.thumb.clone(), a, 12., 460); }
            if hv { self.g.fill(a, 12., C(0, 0.42)); self.g.stroke(a, 12., HI, 2.); self.g.circle(a.x + cw / 2., a.y + ch / 2., 24., ACC); self.g.icon(icons::PLAY, a.x + cw / 2. + 1., a.y + ch / 2., 22., ONA, true); }
            if e.progress > 0. { let bw = (cw - 20.) * e.progress; self.g.fill(r(a.x + 10., a.bottom() - 11., cw - 20., 4.), 2., C(0, 0.6)); self.g.fill(r(a.right() - 10. - bw, a.bottom() - 11., bw, 4.), 2., ACC); }
            self.g.text(&format!("{}. {name}", e.ep), r(a.x, a.bottom() + 7., cw, 24.), t(15., W::Bold, if e.watched { MUTED } else { HI }));
            self.g.text(&e.date.map(|d| if soon_at(Some(d)) { crate::lang::airs(date_ar(d)) } else { date_ar(d) }).unwrap_or_default(), r(a.x, a.bottom() + 30., cw, 20.), t(12.5, W::Medium, DIM).body());
            let id = e.id.clone();
            self.hit(r(a.x, a.y, a.w, a.h + 50.), move |a| a.play(Some(id.clone())));
            let (c1, c2) = (r(a.x + 8., a.y + 8., 30., 30.), r(a.x + 42., a.y + 8., 30., 30.));
            if hv || e.watched {
                self.g.circle(c1.x + 15., c1.y + 15., 13., if e.watched { ACC } else { C(0, 0.6) });
                self.g.icon(icons::CHECK, c1.x + 15., c1.y + 15., 15., if e.watched { ONA } else { raw(0xffffff) }, false);
                let (id, w8) = (e.id.clone(), e.watched);
                self.hit(c1, move |a| a.mark_watched(&id, !w8));
            }
            if hv {
                self.g.circle(c2.x + 15., c2.y + 15., 13., C(0, 0.6));
                self.g.icon(icons::LIST, c2.x + 15., c2.y + 15., 15., raw(0xffffff), false);
                let id = e.id.clone();
                self.hit(c2, move |a| a.pick_source(&id));
            }
        }
        self.unclip();
        if !self.det.ready { self.g.spinner(w / 2., area.y + area.h / 2., 20., self.t0.elapsed().as_secs_f32()); self.animating = true; }
    }
}
