//! Cast, film series, similar titles and services: the rows that show them and the page each one opens.
use crate::{app::*, env::RT, extra::{self, Found, Offer, Person, SERVICES}, gfx::*, icons, lang};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Service(usize), Person, Set }
/// A page with a heading and a grid; index 0 films, 1 series.
pub struct Listing { pub kind: Kind, pub title: String, pub pic: String, pub bg: String, pub years: String, pub tab: usize, pub cards: [Rc<Vec<Rc<Card>>>; 2], pub loading: [bool; 2], pub next: [Option<String>; 2] }
#[derive(Default)]
pub struct Extra { pub id: String, pub cast: Rc<Vec<Person>>, pub set: Option<(String, Rc<Vec<Rc<Card>>>)>, pub similar: Rc<Vec<Rc<Card>>>, pub offers: Rc<Vec<Offer>>, pub warmed_people: std::collections::HashSet<String> }
/// The source a title was last watched from.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
#[serde(default)]
pub struct Last { pub video: String, pub hash: Option<String>, pub group: Option<String>, pub addon: String, pub title: String, pub desc: String }

impl App {
    fn cards_of(&self, v: Vec<Found>) -> Rc<Vec<Rc<Card>>> {
        let c = self.core.read();
        let some = |s: String| Some(s).filter(|s| !s.is_empty());
        Rc::new(v.into_iter().map(|f| {
            let l = c.ctx.library.items.get(&f.id);
            Rc::new(Card {
                watched: l.is_some_and(|l| l.watched()), progress: l.filter(|l| l.state.time_offset > 0).map_or(0., |l| l.progress() as f32 / 100.),
                id: f.id, ty: f.ty, name: f.name, poster: some(f.poster), bg: some(f.bg), desc: f.desc, info: f.year, rating: f.rating, aspect: 0.675, ..Default::default()
            })
        }).collect())
    }

    // ------------------------------------------------------------ loading

    /// Everything about the open title that the add-ons do not know.
    fn load_extra(&mut self) {
        let c = self.cfg.clone();
        if !self.det.ready || self.extra.id == self.det.id || !matches!(self.det.ty.as_str(), "movie" | "series") { return }
        self.extra = Extra { id: self.det.id.clone(), ..Default::default() };
        let (ty, id, name, country) = (self.det.ty.clone(), self.det.id.clone(), self.det.name.clone(), c.country.clone());
        if c.cast || c.set_row {
            let (ty, id) = (ty.clone(), id.clone());
            self.spawn(async move {
                let (cast, set) = extra::about(&ty, &id).await;
                Box::new(move |a: &mut App| if a.extra.id == id {
                    a.extra.cast = Rc::new(cast);
                    a.extra.set = set.map(|(n, v)| (n, a.cards_of(v)));
                }) as Job
            });
        }
        if (c.similar || c.offers) && id.starts_with("tt") {
            self.spawn(async move {
                let (similar, offers) = extra::market(&ty, &id, &name, &country).await;
                Box::new(move |a: &mut App| if a.extra.id == id { a.extra.similar = a.cards_of(similar); a.extra.offers = Rc::new(offers); }) as Job
            });
        }
    }
    /// Film series for the home page, once the page itself is up.
    pub fn load_sets(&mut self) {
        if !self.cfg.sets || self.sets_asked || self.page != Page::Home || self.pl.is_some() || self.t0.elapsed().as_millis() < 2500 { return }
        self.sets_asked = true;
        let tx = self.tx.clone();
        RT.spawn(async move {
            use futures::{StreamExt, stream};
            let mut got = stream::iter(extra::SETS).map(extra::set_card).buffered(5).filter_map(std::future::ready).chunks(8);
            while let Some(part) = got.next().await {
                let _ = tx.send(Box::new(move |a: &mut App| { let mut v = a.sets.to_vec(); v.extend(a.cards_of(part).iter().cloned()); a.sets = Rc::new(v); }));
                crate::env::wake();
            }
        });
    }
    pub fn load_anime(&mut self) {
        if !self.cfg.anime || self.page != Page::Home || self.pl.is_some() || self.t0.elapsed().as_millis() < 1200 { return }
        // Once more after a while, should the net have been away; and some hours later, for what is new.
        if self.anime_at.is_some_and(|t| t.elapsed().as_secs() < if self.anime.iter().all(|v| !v.is_empty()) { 6 * 3600 } else { 60 }) { return }
        self.anime_at = Some(std::time::Instant::now());
        self.spawn(async move {
            let [a, b] = extra::anime().await;
            Box::new(move |x: &mut App| if !a.is_empty() || x.anime[0].is_empty() { x.anime = [x.cards_of(a), x.cards_of(b)] }) as Job
        });
    }
    /// After a change of language or country.
    pub fn forget_extra(&mut self) {
        self.extra = Extra::default();
        self.lists.clear();
        self.sets = Default::default();
        (self.anime, self.anime_at) = Default::default();
        self.sets_asked = false;
    }

    // ------------------------------------------------------------ opening

    fn show_list(&mut self, key: String, l: Listing) {
        if self.page != Page::List || self.list != key { let h = self.here(); self.stack.push(h); }
        self.page = Page::List;
        self.focus = None;
        self.list = key.clone();
        if self.lists.len() > 40 { self.lists.clear(); }
        self.lists.entry(key).or_insert(l);
    }
    fn blank(kind: Kind, title: String, pic: String) -> Listing { Listing { kind, title, pic, bg: String::new(), years: String::new(), tab: 0, cards: Default::default(), loading: [true; 2], next: [None, None] } }
    pub fn open_service(&mut self, i: usize) {
        let key = format!("svc{i}");
        let new = !self.lists.contains_key(&key);
        self.show_list(key.clone(), Self::blank(Kind::Service(i), SERVICES[i].0.into(), String::new()));
        if new { for tab in 0..2 { self.more_of(&key, i, tab, String::new()); } }
    }
    fn more_of(&mut self, key: &str, i: usize, tab: usize, after: String) {
        let key = key.to_string();
        if let Some(l) = self.lists.get_mut(&key) { l.loading[tab] = true; l.next[tab] = None; }
        self.spawn(async move {
            let got = extra::service(i, tab == 1, after).await;
            Box::new(move |a: &mut App| {
                let (new, next) = got.map(|(v, n)| (a.cards_of(v), n)).unwrap_or_default();
                let Some(l) = a.lists.get_mut(&key) else { return };
                let mut v = l.cards[tab].to_vec();
                v.extend(new.iter().filter(|c| l.cards[tab].iter().all(|x| x.id != c.id)).cloned());
                (l.cards[tab], l.next[tab], l.loading[tab]) = (Rc::new(v), next, false);
            }) as Job
        });
    }
    pub fn open_person(&mut self, name: String, photo: String) {
        let key = format!("who{name}");
        let new = !self.lists.contains_key(&key);
        self.show_list(key.clone(), Self::blank(Kind::Person, name.clone(), photo));
        if !new { return }
        // Fast pass (~500 ms) via JustWatch so cards appear almost immediately.
        let (n_fast, k_fast) = (name.clone(), key.clone());
        self.spawn(async move {
            let [m, s] = extra::works_fast_jw(&n_fast).await;
            Box::new(move |a: &mut App| {
                let (cm, cs) = (a.cards_of(m), a.cards_of(s));
                let Some(l) = a.lists.get_mut(&k_fast) else { return };
                if l.cards[0].is_empty() && !cm.is_empty() { l.cards[0] = cm; l.loading[0] = false; }
                if l.cards[1].is_empty() && !cs.is_empty() { l.cards[1] = cs; l.loading[1] = false; }
                if l.tab == 0 && l.cards[0].is_empty() && !l.cards[1].is_empty() { l.tab = 1; }
            }) as Job
        });
        // Full TMDB pass in parallel (takes the place of the quick results).
        for (tab, ty) in [(0usize, "movie"), (1usize, "series")] {
            let (name, key) = (name.clone(), key.clone());
            self.spawn(async move {
                let got = extra::works_kind(&name, ty).await;
                Box::new(move |a: &mut App| {
                    let cards = a.cards_of(got);
                    let Some(l) = a.lists.get_mut(&key) else { return };
                    // In place of the quick ones, which also hold titles that only sound like the name.
                    if !cards.is_empty() { l.cards[tab] = cards; }
                    l.loading[tab] = false;
                    if l.tab == 0 && !l.loading[0] && l.cards[0].is_empty() && !l.cards[1].is_empty() { l.tab = 1; }
                }) as Job
            });
        }
    }
    /// The series that film `seed` belongs to.
    pub fn open_set(&mut self, seed: String) {
        let key = format!("set{seed}");
        let new = !self.lists.contains_key(&key);
        let known = self.sets.iter().find(|c| c.id == seed).cloned();
        let mut l = Self::blank(Kind::Set, known.as_ref().map(|c| c.name.clone()).unwrap_or_default(), known.as_ref().and_then(|c| c.poster.clone()).unwrap_or_default());
        l.bg = known.and_then(|c| c.bg.clone()).unwrap_or_default();
        self.show_list(key.clone(), l);
        if !new { return }
        self.spawn(async move {
            let set = extra::about("movie", &seed).await.1;
            Box::new(move |a: &mut App| {
                let got = set.map(|(n, v)| {
                    let y: Vec<String> = v.iter().map(|f| f.year.clone()).filter(|y| !y.is_empty()).collect();
                    let years = match (y.first(), y.last()) { (Some(a), Some(b)) if a != b => format!("{a} - {b}"), (Some(a), _) => a.clone(), _ => String::new() };
                    (n, years, v.first().map(|f| (f.poster.clone(), f.bg.clone())).unwrap_or_default(), a.cards_of(v))
                });
                let Some(l) = a.lists.get_mut(&key) else { return };
                l.loading = [false; 2];
                if let Some((n, years, (pic, bg), cards)) = got { l.title = n; l.years = years; l.cards[0] = cards; if l.pic.is_empty() { l.pic = pic; } if l.bg.is_empty() { l.bg = bg; } }
            }) as Job
        });
    }

    // ------------------------------------------------------------ drawing

    pub fn list_page(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let key = self.list.clone();
        let Some(l) = self.lists.get(&key) else { return };
        let (kind, title, pic, bg, years, tab, cards, loading, next) = (l.kind, l.title.clone(), l.pic.clone(), l.bg.clone(), l.years.clone(), l.tab, l.cards.clone(), l.loading, l.next.clone());
        let n = cards[tab].len();
        let count = |n: usize| lang::pick(format!("{n} {}", if (3..=10).contains(&n) { "أفلام" } else { "فيلم" }), format!("{n} {}", if n == 1 { "film" } else { "films" }));
        let top;
        match kind {
            Kind::Service(i) => {
                let (name, _, _, logo) = SERVICES[i];
                if logo.is_empty() { self.g.text(name, r(w - 460., 78., 420., 60.), t(38., W::Black, HI).mid()); }
                else { self.g.icon(logo, w - 40. - 80., 108., 160., HI, true); }
                top = 150.;
            }
            Kind::Person => {
                let p = r(w - 40. - 112., 82., 112., 150.);
                self.portrait(&pic, p, 16.);
                self.g.text(&title, r(200., 104., p.x - 220., 56.), t(36., W::Black, HI));
                self.g.text("أعماله ومسيرته", r(200., 162., p.x - 220., 26.), t(15., W::Bold, DIM));
                top = 256.;
            }
            Kind::Set => {
                let a = r(0., 0., self.g.w, 340.);
                if !bg.is_empty() && let Some((b, f)) = self.img.get(&bg, 1280) { self.g.image(&b, a, 0., f * 0.75, true); if f < 1. { self.animating = true; } }
                self.g.grad(a, C(BG.0, 0.25), BG, false);
                let p = r(w - 40. - 130., 92., 130., 192.);
                self.portrait(&pic, p, 14.);
                self.g.text("سلسلة أفلام", r(60., 130., p.x - 84., 24.), t(14., W::Bold, MUTED));
                self.g.text(&title, r(60., 154., p.x - 84., 66.), t(44., W::Black, HI));
                if n > 0 { self.g.text(&[count(n), years].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  "), r(60., 226., p.x - 84., 26.), t(16., W::Bold, MUTED)); }
                top = 306.;
            }
        }
        if kind != Kind::Set {
            let mut x = if matches!(kind, Kind::Person) { w - 40. - 112. - 20. } else { w - 240. };
            let y = if matches!(kind, Kind::Person) { 194. } else { 90. };
            for (i, name) in ["أفلام", "مسلسلات"].into_iter().enumerate() {
                let key = key.clone();
                x = self.pill(x, y, name, i == tab, move |a| { if let Some(l) = a.lists.get_mut(&key) { l.tab = i; } a.scrolls.remove(&format!("List{key}")); });
            }
        }
        if n == 0 {
            if loading[tab] { self.g.spinner(w / 2., (h + top) / 2., 22., self.t0.elapsed().as_secs_f32()); self.animating = true; }
            else { self.g.text("ما فيه نتائج", r(40., (h + top) / 2. - 20., w - 80., 44.), t(24., W::Black, MUTED).center()); }
            return;
        }
        if self.grid(&format!("List{key}"), &cards[tab], r(0., top, w, h - top)) && !loading[tab] && let (Kind::Service(i), Some(after)) = (kind, next[tab].clone()) { self.more_of(&key, i, tab, after); }
    }
    /// A picture in a frame, with a figure while there is none.
    fn portrait(&mut self, url: &str, a: R, rad: f32) {
        self.g.fill(a, rad, C(0x1c1c20, 1.));
        match (!url.is_empty()).then(|| self.img.get(url, (a.w * self.g.scale).ceil() as u32)).flatten() {
            Some((b, f)) => { self.g.image(&b, a, rad, f, true); if f < 1. { self.animating = true; } }
            None => self.g.icon(icons::USER, a.x + a.w / 2., a.y + a.h / 2., a.w * 0.36, C(0xffffff, 0.2), false),
        }
    }
    /// Heading and services on the home page; `y` is its top.
    pub fn services(&mut self, y: f32, w: f32) {
        self.g.text("المنصات", r(40., y, w - 80., 36.), t(23., W::Black, HI));
        let (tw, th) = (158., 78.);
        let len = SERVICES.len() as f32 * (tw + 14.) + 66.;
        let area = r(0., y + 44., w, th + 8.);
        let off = self.scroll("svcrow", area, len, true);
        self.clip(area);
        for (i, (name, _, _, logo)) in SERVICES.into_iter().enumerate() {
            let a = r(w - 40. - tw - i as f32 * (tw + 14.) + off, y + 48., tw, th);
            if a.right() < 0. || a.x > w { continue }
            let k = self.anim(key("svc", i), self.hov(a) as u8 as f32);
            self.g.fill(a, 14., C(0xffffff, 0.06 + 0.09 * k));
            if k > 0.01 { self.g.stroke(a, 14., C(0xffffff, 0.5 * k), 1.5); }
            if logo.is_empty() { self.g.text(name, a, t(21., W::Black, HI).center().mid()); } else { self.g.icon(logo, a.x + tw / 2., a.y + th / 2., 104., HI, true); }
            self.hit(a, move |a| a.open_service(i));
        }
        self.unclip();
        if self.hov(area) && len > w { self.arrows("svcrow", off, len, 0., w, y + 48. + th / 2.); }
    }
    /// "Watch on" streaming services row; returns the height used.
    pub fn offers_row(&mut self, y0: f32, l: f32, w: f32) -> f32 {
        self.load_extra();
        if self.extra.id != self.det.id || !self.cfg.offers { return 0. }
        let offers = self.extra.offers.clone();
        if offers.is_empty() { return 0. }
        let mut y = y0;
        self.g.text("المشاهدة على", r(l + 40., y, w - l - 80., 24.), t(15., W::Bold, DIM));
        y += 32.;
        let mut x = w - 44.;
        for o in offers.iter() {
            let tw = self.g.measure(&o.name, 300., t(15., W::Bold, HI).verbatim()).0;
            if x - tw - 62. < l + 30. { x = w - 44.; y += 52.; }
            let a = r(x - tw - 62., y, tw + 62., 44.);
            self.g.fill(a, 14., C(0xffffff, if self.hov(a) { 0.17 } else { 0.08 }));
            let ic = r(a.right() - 38., a.y + 7., 30., 30.);
            if let Some((b, f)) = self.img.get(&o.icon, 100) { self.g.image(&b, ic, 7., f, false); if f < 1. { self.animating = true; } }
            self.g.text(&o.name, r(a.x + 10., a.y, tw + 4., a.h), t(15., W::Bold, HI).mid().verbatim());
            let url = o.url.clone();
            self.hit(a, move |_| crate::open_url(&url));
            x = a.x - 10.;
        }
        y + 62. - y0
    }
    /// Rows under a title's buttons/episodes, between `l` and `w`; returns the height used.
    pub fn title_rows(&mut self, y0: f32, l: f32, w: f32, with_offers: bool) -> f32 {
        self.load_extra();
        let mut y = y0;
        let c = self.cfg.clone();
        let (cast, set, similar) = (self.extra.cast.clone(), self.extra.set.clone(), self.extra.similar.clone());
        if self.extra.id != self.det.id { return 0. }
        if with_offers { y += self.offers_row(y, l, w); }
        if c.cast && !cast.is_empty() { y += self.cast_row(&cast, y, l, w); }
        if c.set_row && let Some((name, cards)) = set && cards.len() > 1 {
            // The whole series on a page of its own.
            let a = r(l + 30., y, 110., 34.);
            self.g.text("عرض الكل", r(a.x + 26., a.y, 84., a.h), t(14., W::Bold, if self.hov(a) { HI } else { DIM }).left().mid());
            self.g.icon(icons::FORWARD, a.x + 12., a.y + 17., 15., DIM, false);
            let seed = self.det.id.clone();
            self.hit(a, move |a| a.open_set(seed.clone()));
            self.row_in(&Row { key: "xset".into(), title: name, cards, ..Default::default() }, y, l, w);
            y += self.row_h();
        }
        if c.similar && !similar.is_empty() {
            self.row_in(&Row { key: "xsim".into(), title: "أعمال مشابهة".into(), cards: similar, ..Default::default() }, y, l, w);
            y += self.row_h();
        }
        y - y0
    }
    fn cast_row(&mut self, cast: &[Person], y: f32, l: f32, w: f32) -> f32 {
        self.g.text("طاقم العمل", r(l + 40., y, w - l - 80., 36.), t(23., W::Black, HI));
        let (pw, ph) = (112., 158.);
        let len = cast.len() as f32 * (pw + 16.) + 64.;
        let area = r(l, y + 40., w - l, ph + 66.);
        let off = self.scroll("cast", area, len, true);
        self.clip(area);
        for (i, p) in cast.iter().enumerate() {
            let a = r(w - 44. - pw - i as f32 * (pw + 16.) + off, y + 46., pw, ph);
            if a.right() < l || a.x > w { continue }
            let whole = r(a.x, a.y, a.w, a.h + 54.);
            let hv = self.hov(whole);
            self.portrait(&p.photo, a, 14.);
            if hv { self.g.stroke(a, 14., HI, 2.); }
            self.g.text(&p.name, r(a.x, a.bottom() + 6., pw, 24.), t(14., W::Bold, HI));
            // Roles are in Latin letters; they line up with the name above.
            self.g.text(&p.role, r(a.x, a.bottom() + 30., pw, 20.), t(12., W::Medium, DIM).body());
            let (n, u) = (p.name.clone(), p.photo.clone());
            if hv && self.extra.warmed_people.insert(n.clone()) {
                let wname = n.clone();
                RT.spawn(async move { let _ = extra::works(&wname).await; });
            }
            self.hit(whole, move |a| a.open_person(n.clone(), u.clone()));
        }
        self.unclip();
        if self.hov(area) && len > w - l { self.arrows("cast", off, len, l, w, y + 46. + ph / 2.); }
        ph + 128.
    }
    /// Round buttons at both ends of a sideways list.
    pub fn arrows(&mut self, k: &str, off: f32, len: f32, l: f32, w: f32, cy: f32) {
        for (left, bx) in [(true, l + 14.), (false, w - 58.)] {
            if (left && off >= len - (w - l) - 1.) || (!left && off <= 1.) { continue }
            let b = r(bx, cy - 22., 44., 44.);
            self.g.circle(b.x + 22., b.y + 22., 24., C(0x050506, 0.9));
            let (k, d) = (k.to_string(), (w - l) * 0.8 * if left { 1. } else { -1. });
            self.button(b, if left { icons::FORWARD } else { icons::BACK }, "", false, move |a| a.scroll_by(&k, d));
        }
    }

    // ------------------------------------------------------------ the source of last time

    /// Written down once the picture is there.
    pub fn remember(&mut self, video: &str, s: &Src) {
        if self.played.len() > 600 { self.played.clear(); }
        self.played.insert(self.det.id.clone(), Last { video: video.into(), hash: crate::race::hash_of(&s.stream), group: s.stream.behavior_hints.binge_group.clone(), addon: s.addon.clone(), title: s.title.clone(), desc: s.desc.clone() });
        crate::env::store("sources", serde_json::to_vec(&self.played).ok());
    }
    /// The user picks sources by hand, but this title goes on from the one it had.
    pub fn keeps(&self) -> bool { self.cfg.ask_src && self.cfg.same_src && self.played.contains_key(&self.det.id) }
    /// Last time's source among those of `video`, and how sure the match is (3 the same file or torrent, 2 the same release, 1 the same kind).
    pub fn same_source(&self, video: &str) -> Option<(u8, Src)> {
        let l = self.played.get(&self.det.id)?;
        let sure = |s: &Src| {
            let hash = crate::race::hash_of(&s.stream);
            if hash.is_some() && hash == l.hash || hash.is_none() && l.hash.is_none() && l.video == video && s.addon == l.addon && s.title == l.title && s.desc == l.desc { 3 }
            else if l.video != video && l.group.is_some() && s.stream.behavior_hints.binge_group == l.group { 2 }
            else if l.video != video && s.addon == l.addon && s.title == l.title { 1 } else { 0 }
        };
        let mut best: Option<(u8, Src)> = None;
        for s in self.det.srcs.iter().filter(|s| s.playable) { let k = sure(s); if k > best.as_ref().map_or(0, |b| b.0) { best = Some((k, s.clone())); } }
        best
    }
}
