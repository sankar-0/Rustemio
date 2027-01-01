//! Pages. Everything is laid out right to left, with the navigation rail on the right.
use crate::{app::*, ar, gfx::*, icons, lang, model::*};
use std::rc::Rc;
use stremio_core::{
    models::{common::Loadable, calendar, catalog_with_filters::Selected as CatSel, library_with_filters::Sort},
    runtime::msg::{Action, ActionCatalogWithFilters, ActionCtx, ActionLibraryWithFilters, ActionLoad, ActionMetaDetails},
    types::{addon::Descriptor, profile::Settings, resource::MetaItemPreview},
};

impl App {
    pub fn chrome(&mut self) { self.nav_bar() }
    pub fn account(&mut self) {
        if self.core.read().ctx.profile.auth.is_some() { self.set_tab = 6; self.go(Page::Settings); return }
        self.login = Login::default();
        self.modal = Modal::Login;
        self.focus = Some(Field::Email);
    }
    /// For accounts made with Google, Apple or Facebook, and for whoever would rather not type a password here.
    pub fn account_web(&mut self) {
        self.login.web = true;
        self.focus = None;
        self.core.send_to(CoreField::AuthLink, Action::Load(ActionLoad::Link));
        self.link_poll = Some(std::time::Instant::now());
    }

    // ------------------------------------------------------------ home

    pub fn home(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let style = self.cfg.look.hero;
        let hero_h = match style { 0 => (h * 0.6).clamp(380., 640.), 1 => (h * 0.84).clamp(420., 1100.), 2 => (h * 0.56).clamp(350., 600.) + 104., _ => 130. };
        let hero_h = if style < 3 { (hero_h * self.cfg.look.tall).min(h * 1.1) } else { hero_h };
        // Only what is switched on and has something to show; with its place in the page.
        let first = hero_h - if style == 2 { 0. } else { 40. };
        let mut at = first;
        let wide = self.cfg.look.wide;
        let mut rows: Vec<(Row, f32, f32, bool)> = vec![];
        for q in self.all_rows() {
            let id = crate::studio::row_id(&q);
            if !self.row_on(&id) || (id != "services" && q.cards.is_empty() && !q.loading) { continue }
            let alt = self.cfg.rows_alt.contains(&id);
            self.cfg.look.wide = wide != alt;
            let rh = if id == "services" { 156. } else { self.row_h() };
            self.cfg.look.wide = wide;
            rows.push((q, at, rh, alt));
            at += rh;
        }
        let off = self.scroll("Home", r(0., 0., w, h), at + 30. + self.pad(), false);
        match style { 0 | 1 => self.hero_view(r(0., -off * 0.6, self.g.w, hero_h), off), 2 => self.hero_view(r(30., 82. - off, w - 60., hero_h - 104.), off), _ => {} }
        for (q, top, rh, alt) in &rows {
            let y = top - off;
            if y > h || y + rh < 0. { continue }
            if q.key == "services" { self.services(y, w); continue }
            self.cfg.look.wide = wide != *alt;
            self.row(q, y, w);
            self.cfg.look.wide = wide;
        }
        if rows.iter().all(|q| q.0.cards.is_empty()) { self.g.spinner(w / 2., h * 0.8, 20., self.t0.elapsed().as_secs_f32()); self.animating = true; }
        // Later rows are requested only when scrolled near.
        // The add-ons are asked in their own order, so a row moved to the top brings those before it along.
        let near = rows.iter().filter(|q| q.1 < off + h * 2.2 && q.0.more.is_some()).map(|q| q.0.index + 1).max().unwrap_or(4);
        let (have, all) = { let c = self.core.read(); (c.board.catalogs.iter().take_while(|p| p.first().is_some_and(|p| p.content.is_some())).count(), c.board.catalogs.len()) };
        if have < all && near > have {
            use stremio_core::runtime::msg::ActionCatalogsWithExtra::LoadRange;
            self.core.send_to(CoreField::Board, Action::CatalogsWithExtra(LoadRange(have..near.min(all).max(have + 1))));
        }
    }
    pub fn row_h(&self) -> f32 { self.poster_h() + if self.cfg.look.air == 2 { 132. } else { 104. } }
    /// Titles that take turns at the top of the home page.
    pub fn hero_pick(&self) -> Vec<Rc<Card>> {
        let all: Vec<Rc<Card>> = (0..8).flat_map(|i| self.rows.iter().take(2).filter_map(move |r| r.cards.get(i).cloned())).filter(|c| c.bg.is_some()).collect();
        let good: Vec<Rc<Card>> = all.iter().filter(|c| {
            let d = c.desc.trim();
            !d.is_empty() && !d.eq_ignore_ascii_case("plot unknown.") && !c.rating.is_empty()
        }).take(8).cloned().collect();
        if good.len() >= 2 { good } else { all.into_iter().take(8).collect() }
    }
    fn hero_view(&mut self, a: R, off: f32) {
        if a.bottom() < 0. { return }
        let pick = self.hero_pick();
        if pick.is_empty() { return }
        let n = self.hero % pick.len();
        let c = pick[n].clone();
        let info = self.cfg.arabic.then(|| ar::get(&c.ty, &c.id)).flatten().flatten();
        let px = (a.w * self.g.scale).min(1280.) as u32;
        if n + 1 < pick.len() && let Some(u) = &pick[n + 1].bg { let _ = self.img.get(u, px); }
        let framed = a.x > 0.;
        let k = self.anim(key("hero", self.hero), 1.);
        let hero_bg = info.as_ref().map(|i| &i.bg).filter(|b| !b.is_empty()).or(c.bg.as_ref());
        // Across the window the picture goes out of focus towards the bottom and then into the page itself: no edge anywhere.
        let end = a.bottom();
        if !framed { self.g.melt(a, a.y + a.h * 0.6, end); }
        if let Some((b, f)) = hero_bg.and_then(|u| self.img.get(u, px)) {
            if !framed {
                if let Some((s, fs)) = hero_bg.and_then(|u| self.img.soon(u, crate::img::SOFT)) { self.g.image(&s, a, 0., fs.min(f).min(k), true); if fs < 1. { self.animating = true; } }
                self.g.melt(a, a.y + a.h * 0.42, a.y + a.h * 0.78);
            }
            self.mood_want = Some(b.tint);
            // The picture comes to rest from a little closer.
            let e = (self.hero_at.elapsed().as_secs_f32() / 1.5).min(1.);
            let z = if self.cfg.look.settle && self.cfg.motion && !framed { 0.035 * (1. - e).powi(3) } else { 0. };
            if z > 0.0006 { self.clip(a); self.g.image(&b, r(a.x - a.w * z, a.y - a.h * z, a.w * (1. + 2. * z), a.h * (1. + 2. * z)), 0., f.min(k), true); self.unclip(); self.animating = true; }
            else { self.g.image(&b, a, if framed { 26. } else { 0. }, f.min(k), true); }
            if !framed { self.g.unfade(); }
            if f < 1. { self.animating = true; }
        }
        self.g.grad(a, C(BG.0, 0.25), C(BG.0, 0.), false);
        self.g.grad(r(a.x, a.y + a.h * 0.35, a.w, a.h * 0.65 + 1.), C(BG.0, 0.), if framed { BG } else { C(BG.0, 0.7) }, false);
        let mid = self.cfg.look.mid;
        // Words in the middle sit on the busiest part of the picture.
        if mid { self.g.grad(r(a.x, a.y + a.h * 0.1, a.w, a.h * 0.55), C(BG.0, 0.), C(BG.0, 0.45), false); self.g.fill(r(a.x, a.y + a.h * 0.65, a.w, a.h * 0.35 + 1.), 0., C(BG.0, 0.45)); }
        if !mid { self.g.grad(r(a.x + a.w * 0.4, a.y, a.w * 0.6 + 1., a.h), C(BG.0, 0.), C(BG.0, 0.85), true); }
        if !framed { self.g.unfade(); }
        // The words move with the rows, not with the slower picture, and fade on the way: the two never meet.
        let seen = (1. - off / 300.).clamp(0., 1.);
        if seen < 0.02 { return }
        self.g.fade(seen);
        let mut right = a.right().min(self.g.w - self.nav()) - 44.;
        let tw = if mid { 640f32 } else { 520. }.min(right - 40.);
        let cx = (a.x + right + 44.) / 2.;
        if mid { right = cx + tw / 2.; }
        let x = right - tw;
        let al = |s: T| if mid { s.center() } else { s };
        let mut y = a.bottom() - if framed { 280. } else { 330. + off * 0.4 };
        let name = info.as_ref().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or(c.name.clone());
        let desc = info.as_ref().map(|i| i.desc.clone()).filter(|n| !n.is_empty()).unwrap_or(c.desc.clone());
        let logo = self.logo_of(&c.ty, &c.id, None);
        if self.title_art_at(&c.id, logo, r(if mid { cx - 210. } else { right - 420. }, y - 74., 420., 146.), k, false, mid).is_some() { y += 84.; }
        else { y += self.g.text(&name, if mid { r(x, y, tw, 80.) } else { r(x - 200., y, tw + 200., 80.) }, al(t(52., W::Black, HI.a(k)))) + 4.; }
        let mut meta = vec![ty_ar(&c.ty).to_string()];
        if !c.info.is_empty() { meta.push(c.info.clone()); }
        if !c.rating.is_empty() { meta.push(format!("★ {}", c.rating)); }
        if let Some(i) = &info { meta.extend(i.genres.iter().take(2).cloned()); }
        self.g.text(&meta.join("  ·  "), r(x, y, tw, 26.), al(t(15., W::Bold, MUTED.a(k))));
        y += 32.;
        self.g.text(&desc, r(x, y, tw, 90.), al(t(16., W::Medium, C(0xd0d0d6, k)).body().lines(3)));
        y += 92.;
        let (c1, c2) = (c.clone(), c.clone());
        if mid { right = cx + 155.; }
        self.button(r(right - 150., y, 150., 50.), icons::PLAY, "شاهد", true, move |a| { let c = c1.clone(); a.turn_page(move |a| a.open(&c.ty, &c.id, None, true)) });
        self.button(r(right - 310., y, 150., 50.), "", "التفاصيل", false, move |a| a.open(&c2.ty, &c2.id, None, false));
        let small = self.cfg.look.thumbs && !mid && right - 330. - a.x > 520. && !self.studio;
        if small {
            // Four at a time without ever stranding a single orphan thumbnail on the last page.
            let count = pick.len().min(4);
            let from = if pick.len() <= 4 { 0 } else { (n / 4 * 4).min(pick.len() - 4) };
            let (tw, th) = (108., 61.);
            for (j, i) in (from..from + count).enumerate() {
                let q = r(a.x + 30. + (count - 1 - j) as f32 * (tw + 10.), y - 11., tw, th);
                let e = self.anim(key("herothumb", i), (i == n || self.hov(q)) as u8 as f32);
                let q = r(q.x, q.y - 4. * e, tw, th);
                self.g.fill(q, 10., C(0x17171a, 1.));
                if let Some((b, f)) = pick[i].bg.as_ref().and_then(|u| self.img.get(u, 240)) { self.g.image(&b, q, 10., f * (0.5 + 0.5 * e), false); if f < 1. { self.animating = true; } }
                if i == n { self.g.stroke(q, 10., ACC, 2.); } else { self.g.rim(q, 10., 0.4 + 0.6 * e); }
                self.hit(q, move |a| { a.hero = i; a.hero_at = std::time::Instant::now(); });
            }
        }
        for i in 0..if small { 0 } else { pick.len() } {
            let j = (pick.len() - 1 - i) as f32 * 30.;
            let d = if mid { r(cx - pick.len() as f32 * 15. + 3. + j, y + 60., 24., 5.) } else { r(a.x + 30. + j, y + 22., 24., 5.) };
            self.g.fill(d, 2.5, C(0xffffff, if i == n { 1. } else { 0.25 }));
            self.hit(d.grow(8.), move |a| { a.hero = i; a.hero_at = std::time::Instant::now(); });
        }
        self.g.unfade();
    }
    fn row(&mut self, row: &Row, y: f32, w: f32) { self.row_in(row, y, 0., w) }
    /// A titled row of posters between `l` and `w`.
    pub fn row_in(&mut self, row: &Row, y: f32, l: f32, w: f32) {
        self.g.text(&row.title, r(l + 40., y, w - l - 80., 36.), t([23., 18., 27.][self.cfg.look.head.min(2) as usize], W::Black, HI));
        if let Some(req) = row.more.clone() && !row.key.starts_with('s') {
            let a = r(30., y, 110., 34.);
            self.g.text("عرض الكل", r(a.x + 26., a.y, 84., a.h), t(14., W::Bold, if self.hov(a) { HI } else { DIM }).left().mid());
            self.g.icon(icons::FORWARD, a.x + 12., a.y + 17., 15., DIM, false);
            self.hit(a, move |a| {
                a.core.send_to(CoreField::Discover, Action::Load(ActionLoad::CatalogWithFilters(Some(CatSel { request: req.clone() }))));
                a.go(Page::Discover);
            });
        }
        let ph = self.poster_h();
        let area = r(l, y + 32., w - l, ph + 72.);
        let widths: Vec<f32> = row.cards.iter().map(|c| ph * self.shape(c.aspect)).collect();
        let gap = self.gap();
        // The first ten of the first row carry their place in large numbers.
        let ranked = self.cfg.look.rank && self.page == Page::Home && self.rows.first().is_some_and(|f| f.key == row.key);
        let num = |i: usize| if ranked && i < 10 { ph * if i == 9 { 0.62 } else { 0.36 } } else { 0. };
        let len: f32 = widths.iter().enumerate().map(|(i, x)| x + gap + num(i)).sum::<f32>() + 80. - gap;
        let k = format!("row{}", row.key);
        let off = self.scroll(&k, area, len, true);
        self.clip(area);
        let mut x = w - 40. + off;
        for (i, (c, cw)) in row.cards.iter().zip(&widths).enumerate() {
            let n = num(i);
            x -= cw + n;
            if x < w && x + cw + n > l {
                if n > 0. { self.g.text(&(i + 1).to_string(), r(x + cw - ph * 0.06, y + 48. + ph * 0.2, n + ph * 0.1, ph * 1.2), t(ph * 0.72, W::Black, C(0xffffff, 0.3)).center().verbatim()); }
                let a = r(x, y + 48., *cw, ph);
                self.card(c, a);
                // Continue watching resumes right away.
                if row.key == "cont" && self.cfg.card_play {
                    if self.hov(a) && let Some(v) = c.video.clone().or_else(|| (c.ty == "movie").then(|| c.id.clone())) { self.rest_on(&c.ty, &c.id, &v); }
                    if self.hov(a) && self.cfg.torrents { let _ = self.server.ensure(self.cfg.torrent); }
                    let c = c.clone(); self.hit(a, move |a| a.open(&c.ty, &c.id, c.video.clone(), true));
                }
            }
            x -= gap;
        }
        if row.cards.is_empty() && row.loading { for i in 0..12 { self.g.fill({ let cw = ph * self.shape(0.675); r(w - 40. - cw - i as f32 * (cw + 18.), y + 48., cw, ph) }, 10., C(0x131315, 1.)); } }
        self.unclip();
        if self.hov(area) && len > w - l { self.arrows(&k, off, len, l, w, y + 48. + ph / 2.); }
    }
    /// Poster grid; returns true when the end is close.
    pub fn grid(&mut self, name: &str, cards: &[Rc<Card>], area: R) -> bool {
        let aspect = self.shape(cards.first().map(|c| c.aspect).unwrap_or(0.675));
        let min = if aspect > 1. { 240. } else { 156. } * self.cfg.poster as f32 / 100.;
        let gap = self.gap() + 2.;
        let cols = ((area.w - 80. + gap) / (min + gap)).floor().max(1.);
        let cw = (area.w - 80. - gap * (cols - 1.)) / cols;
        let ch = cw / aspect;
        let rows = (cards.len() as f32 / cols).ceil();
        let len = rows * (ch + 58.) + 40. + self.pad();
        let off = self.scroll(name, area, len, false);
        self.clip(area);
        for (i, c) in cards.iter().enumerate() {
            let (col, row) = (i as f32 % cols, (i as f32 / cols).floor());
            let a = r(area.right() - 40. - cw - col * (cw + gap), area.y + 14. + row * (ch + 58.) - off, cw, ch);
            if a.bottom() + 50. > area.y && a.y < area.bottom() { self.card(c, a); }
        }
        self.unclip();
        off + area.h > len - 700.
    }
    fn empty(&mut self, icon: &'static str, title: &str, sub: &str) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        self.g.icon(icon, w / 2., h * 0.4, 58., C(0xffffff, 0.35), false);
        self.g.text(title, r(40., h * 0.4 + 48., w - 80., 44.), t(27., W::Black, HI).center());
        self.g.text(sub, r(w / 2. - 260., h * 0.4 + 94., 520., 60.), t(16., W::Medium, MUTED).body().center().lines(2));
    }

    // ------------------------------------------------------------ discover / library / search

    pub fn discover(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let sel = self.core.read().discover.selectable.clone();
        let load = |req| move |a: &mut App| { a.scroll_by("Discover", -1e9); a.core.send_to(CoreField::Discover, Action::Load(ActionLoad::CatalogWithFilters(Some(CatSel { request: Clone::clone(&req) })))); };
        let mut x = w - 40.;
        for ty in &sel.types { x = self.pill(x, 82., ty_ar(&ty.r#type), ty.selected, load(ty.request.clone())); }
        x -= 20.;
        if self.cfg.lucky { self.button(r(30., 80., 120., 38.), icons::DICE, "فاجئني", false, |a| a.surprise()); }
        for c in &sel.catalogs { if x > if self.cfg.lucky { 300. } else { 160. } { x = self.pill(x, 82., &tr(&c.catalog), c.selected, load(c.request.clone())); } }
        let mut top = 130.;
        if let Some(e) = sel.extra.first().filter(|e| !e.options.is_empty()) {
            let area = r(0., 124., w, 48.);
            let len: f32 = e.options.iter().map(|o| self.g.measure(&tr(o.value.as_deref().unwrap_or("None")), 400., t(15., W::Bold, HI)).0 + 40.).sum::<f32>() + 80.;
            let off = self.scroll("genres", area, len, self.shift);
            self.clip(area);
            let mut x = w - 40. + off;
            for o in &e.options { x = self.pill(x, 128., &tr(o.value.as_deref().unwrap_or("None")), o.selected, load(o.request.clone())); }
            self.unclip();
            top = 176.;
        }
        let cards = self.disc.clone();
        let loading = self.core.read().discover.catalog.iter().any(|p| matches!(p.content, None | Some(Loadable::Loading)));
        if cards.is_empty() {
            if loading { self.g.spinner(w / 2., h / 2., 22., self.t0.elapsed().as_secs_f32()); self.animating = true; } else { self.empty(icons::COMPASS, "ما فيه نتائج", "جرّب تصنيفًا آخر"); }
            return;
        }
        if self.grid("Discover", &cards, r(0., top, w, h - top)) && !loading && sel.next_page.is_some() {
            self.core.send_to(CoreField::Discover, Action::CatalogWithFilters(ActionCatalogWithFilters::LoadNextPage));
        }
    }
    pub fn library(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        use stremio_core::models::library_with_filters::Selected;
        let sel = self.core.read().library.selectable.clone();
        let load = |req| move |a: &mut App| {
            a.lib_favs = false;
            a.core.send_to(CoreField::Library, Action::Load(ActionLoad::LibraryWithFilters(Selected { request: Clone::clone(&req) })));
        };
        let cards = self.lib.clone();
        if cards.is_empty() && sel.types.len() <= 1 && self.favs.is_empty() && !self.lib_favs {
            self.empty(icons::LIBRARY, "مكتبتك فاضية", "أضف أفلامك ومسلسلاتك من زر الإضافة في صفحة العمل، وتلقاها هنا");
            return;
        }
        let mut x = w - 40.;
        for ty in &sel.types {
            x = self.pill(x, 82., ty.r#type.as_deref().map(ty_ar).unwrap_or("الكل"), !self.lib_favs && ty.selected, load(ty.request.clone()));
        }
        x -= 20.;
        for s in &sel.sorts {
            let l = match s.sort { Sort::LastWatched => "آخر مشاهدة", Sort::Name => "أ - ي", Sort::NameReverse => "ي - أ", Sort::TimesWatched => "الأكثر مشاهدة", Sort::Watched => "شاهدته", Sort::NotWatched => "ما شاهدته" };
            x = self.pill(x, 82., l, !self.lib_favs && s.selected, load(s.request.clone()));
            if matches!(s.sort, Sort::LastWatched) {
                x = self.pill(x, 82., "المفضلة", self.lib_favs, |a| { a.lib_favs = true; a.scroll_by("Library", -1e9); });
            }
        }
        if !self.lib_favs {
            if self.grid("Library", &cards, r(0., 130., w, h - 130.)) && sel.next_page.is_some() {
                self.core.send_to(CoreField::Library, Action::LibraryWithFilters(ActionLibraryWithFilters::LoadNextPage));
            }
        } else {
            if self.favs.is_empty() {
                self.empty(icons::HEART, "المفضلة فاضية", "اضغط على القلب داخل أي فيلم أو مسلسل لإضافته هنا");
                return;
            }
            let fav_cards: Rc<Vec<Rc<Card>>> = {
                let c = self.core.read();
                Rc::new(self.favs.iter().map(|f| {
                    let l = c.ctx.library.items.get(&f.id);
                    Rc::new(Card {
                        id: f.id.clone(), ty: f.ty.clone(), name: f.name.clone(),
                        poster: f.poster.clone().or_else(|| f.id.starts_with("tt").then(|| format!("https://images.metahub.space/poster/medium/{}/img", f.id))),
                        bg: f.bg.clone(), info: f.year.clone(), rating: f.rating.clone(), aspect: 0.675,
                        watched: l.is_some_and(|l| l.watched()),
                        progress: l.filter(|l| l.state.time_offset > 0).map_or(0., |l| l.progress() as f32 / 100.),
                        ..Default::default()
                    })
                }).collect())
            };
            self.grid("Library", &fav_cards, r(0., 130., w, h - 130.));
        }
    }
    pub fn search_page(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        if self.query.is_empty() {
            let mut hist: Vec<(String, _)> = self.core.read().ctx.search_history.items.iter().map(|(k, v)| (k.clone(), *v)).collect();
            if hist.is_empty() { self.empty(icons::SEARCH, "وش ودك تشاهد؟", "اكتب الاسم بأي لغة حتى لو فيه غلط، أو اوصف القصة"); return }
            hist.sort_by_key(|h| std::cmp::Reverse(h.1));
            self.g.text("عمليات البحث الأخيرة", r(40., 96., w - 80., 36.), t(23., W::Black, HI));
            let (mut x, mut y) = (w - 40., 144.);
            for (q, _) in hist.into_iter().take(24) {
                if x < 240. { x = w - 40.; y += 46.; }
                let q2 = q.clone();
                x = self.pill(x, y, &q, false, move |a| { a.texts.insert(Field::Search, q2.clone()); a.search_now(); });
            }
            self.button(r(30., 96., 120., 36.), "", "مسح السجل", false, |a| a.core.send(Action::Ctx(ActionCtx::ClearSearchHistory)));
            return;
        }
        let mut rows = vec![];
        if !self.found.is_empty() { rows.push(Row { key: "sfound".into(), title: "أفضل النتائج".into(), cards: Rc::new(self.found.clone()), ..Default::default() }); }
        if self.story_on == 1 || !self.story.is_empty() { rows.insert(if self.story_first { 0 } else { rows.len() }, Row { key: "sstory".into(), title: "حسب القصة".into(), cards: Rc::new(self.story.clone()), loading: self.story_on == 1, ..Default::default() }); }
        rows.extend(self.search_rows.iter().cloned());
        let area = r(0., 78., w, h - 78.);
        let off = self.scroll("Search", area, rows.len() as f32 * self.row_h() + 40. + self.pad(), false);
        self.clip(area);
        for (i, row) in rows.iter().enumerate() {
            let y = 90. + i as f32 * self.row_h() - off;
            if y < h && y > -self.row_h() { self.row(row, y, w); }
        }
        self.unclip();
        if rows.is_empty() {
            if self.looking { self.g.spinner(w / 2., h / 2., 22., self.t0.elapsed().as_secs_f32()); self.animating = true; }
            else if self.story_on == 3 { self.empty(icons::SEARCH, "البحث بالقصة مشغول الآن", "جرّب بعد دقيقة، أو ابحث بالاسم"); }
            else { self.empty(icons::SEARCH, "ما لقينا شي", "جرّب كتابة الاسم بشكل ثاني، أو اوصف القصة بكلمات أكثر"); }
        }
    }

    // ------------------------------------------------------------ calendar

    pub fn calendar(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let c = self.core.read().calendar.clone();
        let Some(sel) = &c.selected else { return };
        self.g.text(&format!("{} {}", crate::lang::tl(MONTHS[(sel.month as usize).saturating_sub(1).min(11)]), sel.year), r(40., 78., w - 80., 44.), t(29., W::Black, HI));
        for (i, (ic, d)) in [(icons::FORWARD, c.selectable.next.clone()), (icons::BACK, c.selectable.prev.clone())].into_iter().enumerate() {
            self.button(r(30. + i as f32 * 50., 80., 42., 42.), ic, "", false, move |a| a.core.send_to(CoreField::Calendar, Action::Load(ActionLoad::Calendar(Some(calendar::Selected { month: d.month, year: d.year })))));
        }
        let (gx, gy, cw) = (40., 166., (w - 80.) / 7.);
        for (i, d) in ["الإثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"].iter().enumerate() { self.g.text(d, r(gx + (6 - i) as f32 * cw, 134., cw, 26.), t(14., W::Bold, DIM).center()); }
        let first = c.month_info.first_weekday as usize;
        let rows = (first + c.month_info.days as usize).div_ceil(7).max(1);
        let ch = (h - gy - 24. - self.pad()) / rows as f32;
        let mut any = false;
        for d in 1..=c.month_info.days {
            let i = first + d as usize - 1;
            let a = r(gx + (6 - i % 7) as f32 * cw + 3., gy + (i / 7) as f32 * ch + 3., cw - 6., ch - 6.);
            let today = c.month_info.today == Some(d);
            self.g.fill(a, 12., C(0xffffff, if today { 0.14 } else { 0.045 }));
            self.g.text(&d.to_string(), r(a.x + 10., a.y + 6., a.w - 20., 22.), t(15., W::Black, if today { HI } else { MUTED }));
            let items = c.items.iter().find(|x| x.date.day == d).map(|x| x.items.clone()).unwrap_or_default();
            let ih = (a.h - 40.).max(20.);
            for (n, it) in items.iter().take(((a.w - 20.) / (ih * 0.675 + 6.)).max(1.) as usize).enumerate() {
                any = true;
                let p = r(a.right() - 10. - (n + 1) as f32 * (ih * 0.675 + 6.) + 6., a.y + 32., ih * 0.675, ih);
                self.g.fill(p, 6., C(0x1c1c20, 1.));
                let m = &it.meta_item.preview;
                let u = self.cfg.arabic.then(|| ar::get(&m.r#type, &m.id)).flatten().flatten().map(|a| a.poster.clone()).filter(|p| !p.is_empty()).or(m.poster.as_ref().map(|u| u.to_string()));
                if let Some((b, f)) = u.and_then(|u| self.img.get(&u, 160)) { self.g.image(&b, p, 6., f, false); }
                let (ty, id, v) = (m.r#type.clone(), m.id.clone(), it.video.id.clone());
                self.hit(p, move |a| a.open(&ty, &id, Some(v.clone()), false));
            }
        }
        if !any { self.g.text("تظهر هنا مواعيد حلقات المسلسلات اللي في مكتبتك", r(140., 86., w - 440., 30.), t(15., W::Bold, DIM).left()); }
    }

    // ------------------------------------------------------------ details

    pub fn details(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let d = std::mem::take(&mut self.det);
        let a = self.cfg.arabic.then(|| ar::get(&d.ty, &d.id)).flatten().flatten();
        let or = |x: Option<&String>, y: &str| x.filter(|s| !s.is_empty()).cloned().unwrap_or(y.to_string());
        let name = or(a.as_ref().map(|a| &a.name), &d.name);
        let bg = a.as_ref().map(|a| a.bg.clone()).filter(|b| !b.is_empty()).or_else(|| d.bg.clone());
        let full = r(0., 0., self.g.w, h);
        if let Some((b, f)) = bg.and_then(|u| self.img.get(&u, 1280)) { self.mood_want = Some(b.tint); self.g.image(&b, full, 0., f * 0.8, true); if f < 1. { self.animating = true; } }
        self.g.grad(full, C(BG.0, 0.2), C(BG.0, 0.93), false);
        self.g.grad(r(w * 0.3, 0., w * 0.7 + self.nav(), h), C(BG.0, 0.), C(BG.0, 0.8), true);
        // Episodes always render as a full-width grid below the hero; sources use the side panel.
        let grid_eps = !self.show_src && d.ty != "movie" && (!d.eps.is_empty() || (!d.ready && !d.failed));
        let aside = self.show_src || (d.eps.is_empty() && self.cfg.src_first) || d.failed;
        let panel = if !aside { 0. } else { (w * 0.38).clamp(340., 470.) };
        let right = w - 44.;
        let tw = (w - panel - 110.).min(680.);
        let x = right - tw;
        let area = r(if panel > 0. { panel + 40. } else { 0. }, 0., w - if panel > 0. { panel + 40. } else { 0. }, h);
        let off = self.scroll("det", area, self.det_len, false);
        // Rows further down need a calmer background.
        self.g.fill(full, 0., C(BG.0, 0.78 * (off / 360.).min(1.)));
        let mut y = (h * 0.18).max(90.) - off;
        self.clip(area);
        let logo = self.logo_of(&d.ty, &d.id, d.logo.as_ref());
        let ah = 146.;
        let art = self.title_art(&d.id, logo, r(right - 420f32.min(tw), y - 20., 420f32.min(tw), ah), 1.);
        if art { y += ah - 6.; } else { y += self.g.text(&name, r(x, y, tw, 160.), t(54., W::Black, HI).lines(2)) + 8.; }
        if a.is_some() && d.name != name && !d.name.is_empty() { self.g.text(&if art { format!("{name}  ·  {}", d.name) } else { d.name.clone() }, r(x, y, tw, 28.), t(17., W::Medium, DIM).body()); y += 30.; }
        let scores = if d.ready && self.mdblist.0 == d.id { self.mdblist.1.clone() } else { vec![] };
        let meta: Vec<String> = [d.year.clone(), d.runtime.clone(), if d.rating.is_empty() || scores.iter().any(|s| s.source == "imdb") { String::new() } else { format!("★ {}", d.rating) }].into_iter().filter(|s| !s.is_empty()).collect();
        self.g.text(&meta.join("  ·  "), r(x, y, tw, 28.), t(17., W::Bold, HI));
        y += 36.;
        if !scores.is_empty() {
            // The mark of each site and its number, without boxes around them.
            let mut mx = right;
            for sc in &scores {
                let size = if matches!(sc.source.as_str(), "imdb" | "mal") { 32. } else { 21. };
                let vw = self.g.measure(&sc.value, 90., t(16., W::Bold, HI).verbatim()).0 + 2.;
                if mx - size - 8. - vw < x { break; }
                self.g.icon(sc.mark(), mx - size / 2., y + 13., size, raw(0xffffff), true);
                self.g.text(&sc.value, r(mx - size - 8. - vw, y, vw, 26.), t(16., W::Bold, HI).mid().verbatim());
                mx -= size + 8. + vw + 22.;
            }
            y += 40.;
        }
        let genres = a.as_ref().map(|a| a.genres.clone()).filter(|g| !g.is_empty()).unwrap_or_else(|| d.genres.iter().map(|g| tr(g)).collect());
        let mut gx = right;
        for g in genres.iter().take(4) { gx = self.pill(gx, y, g, false, |_| {}); }
        if !genres.is_empty() { y += 50.; }
        let desc = or(a.as_ref().map(|a| &a.desc), &d.desc);
        y += self.g.text(&desc, r(x, y, tw, 190.), t(17., W::Medium, C(0xdcdce0, 1.)).body().lines(5)) + 20.;
        // Main actions
        let label = match (d.ty.as_str(), self.det_resume(&d)) {
            ("movie", _) if d.offset > 0 => "أكمل المشاهدة".to_string(),
            (_, Some((s, e))) => crate::lang::pick(format!("شاهد م{s} ح{e}"), format!("Watch S{s} E{e}")),
            _ => "شاهد الآن".into(),
        };
        let bw = self.g.measure(&label, 400., t(20., W::Black, HI)).0 + 90.;
        let play_hover = self.hov(r(right - bw, y, bw, 54.));
        if play_hover && let Some(v) = if d.eps.is_empty() { Some(d.id.clone()) } else { self.det_next(&d) } { self.intend(&v); }
        self.button(r(right - bw, y, bw, 54.), icons::PLAY, &label, true, |a| a.turn_page(|a| a.play(None)));
        let mut bx = right - bw - 64.;
        if let Some(tr) = d.trailer.clone() { self.button(r(bx, y, 54., 54.), icons::FILM, "", false, move |a| a.play_raw(tr.clone(), "الإعلان".into())); bx -= 64.; }
        self.button(r(bx, y, 54., 54.), if d.in_library { icons::CHECK } else { icons::PLUS }, "", d.in_library, |a| a.toggle_library());
        bx -= 64.;
        // Liquid-glass Heart button for Favorites (matches Film, Plus/Check, and Eye).
        let is_fav = self.is_fav(&d.id);
        self.button(r(bx, y, 54., 54.), icons::HEART, "", is_fav, |a| a.toggle_fav());
        bx -= 64.;
        let w8 = d.watched;
        self.button(r(bx, y, 54., 54.), icons::EYE, "", false, move |a| { a.core.send_to(CoreField::MetaDetails, Action::MetaDetails(ActionMetaDetails::MarkAsWatched(!w8))); a.say(if w8 { "أزلنا علامة المشاهدة" } else { "تم تعليمه كمشاهَد" }); });
        bx -= 64.;
        if d.eps.is_empty() && !self.cfg.src_first && !d.srcs.is_empty() {
            let on = self.show_src;
            self.button(r(bx, y, 54., 54.), icons::LIST, "", on, move |a| a.show_src = !on);
        }
        y += 78.;
        let cast = a.as_ref().map(|a| a.cast.clone()).filter(|c| !c.is_empty()).unwrap_or(d.cast.clone());
        if !cast.is_empty() && !grid_eps && (!self.cfg.cast || self.extra.id == d.id && self.extra.cast.is_empty()) {
            self.g.text("طاقم العمل", r(x, y, tw, 26.), t(15., W::Bold, DIM));
            self.g.text(&cast.iter().take(6).map(|n| format!("{n}\u{200f}")).collect::<Vec<_>>().join(crate::lang::comma()), r(x, y + 26., tw, 60.), t(16., W::Medium, MUTED).body().lines(2));
            y += 96.;
        }
        if d.srcs.first().is_some_and(|s| s.playable) { let s = d.srcs[0].clone(); self.warm_source(&s, play_hover && self.cfg.preload == 0); }
        self.det = d;
        self.load_mdblist();
        let row_l = if panel > 0. { panel } else { 0. };
        // "Watch on" offers sit above the Episodes section (like Image 5).
        y += self.offers_row(y, row_l, w);
        if grid_eps {
            y += self.episodes_grid(y, w, area);
        }
        y += self.title_rows(y, row_l, w, false);
        self.det_len = y + off - area.y + 40. + self.pad();
        self.unclip();
        if !aside { return }
        // Left panel (for Sources or failure state)
        let p = r(20., 84., panel, h - 104. - self.pad());
        self.sheet(p, 20., C(0x0b0b0d, 0.82));
        if self.det.failed { self.g.text("تعذّر تحميل البيانات", p, t(18., W::Bold, MUTED).center().mid()); }
        else { self.sources(p); }
    }
    fn det_next(&self, d: &Det) -> Option<String> { let (s, n) = self.det_resume(d)?; d.eps.iter().find(|e| e.season == s && e.ep == n).map(|e| e.id.clone()) }
    fn det_resume(&self, d: &Det) -> Option<(u32, u32)> {
        let e = d.eps.iter().find(|e| Some(&e.id) == d.resume.as_ref()).or_else(|| d.eps.iter().find(|e| !e.watched && e.season > 0))?;
        Some((e.season, e.ep))
    }
    pub fn toggle_library(&mut self) {
        let preview: Option<MetaItemPreview> = self.core.read().meta_details.meta_items.iter().find_map(|r| r.content.as_ref()?.ready().map(|m| m.preview.clone()));
        let act = if self.det.in_library { ActionCtx::RemoveFromLibrary(self.det.id.clone()) } else { let Some(p) = preview else { return }; ActionCtx::AddToLibrary(p) };
        self.say(if self.det.in_library { "حذفناه من مكتبتك" } else { "أضفناه لمكتبتك" });
        self.core.send(Action::Ctx(act));
    }
    pub fn sources(&mut self, p: R) {
        let playing = self.pl.is_some();
        let back = playing || !self.det.eps.is_empty() || !self.cfg.src_first;
        self.g.text("المصادر", r(p.x + 20., p.y + 14., p.w - 40. - if back { 44. } else { 0. }, 36.), t(23., W::Black, HI));
        if back { self.button(r(p.right() - 56., p.y + 14., 38., 38.), icons::BACK, "", false, |a| if a.pl.is_some() { a.close_menu() } else { a.show_src = false }); self.g.text("", p, t(1., W::Bold, HI)); }
        // Qualities on offer, best first, and the one the list is narrowed to.
        let mut qs: Vec<(u32, usize)> = vec![];
        for s in self.det.srcs.iter() { match qs.iter_mut().find(|q| q.0 == s.res) { Some(q) => q.1 += 1, None => qs.push((s.res, 1)) } }
        qs.sort_by(|a, b| b.0.cmp(&a.0));
        // 0 shows everything; sources that do not say are kept under 1.
        let id = |res: u32| res.max(1);
        let name = |q: u32| match q { 0 => crate::lang::tl("كل الجودات").to_string(), 1 => crate::lang::tl("جودة غير معروفة").to_string(), 2160 => "4K".into(), n => format!("{n}p") };
        let only = if qs.iter().any(|q| id(q.0) == self.src_q) { self.src_q } else { 0 };
        let sel = r(p.x + 14., p.y + 14., 176., 38.);
        if qs.len() > 1 {
            let on = self.src_menu;
            self.g.fill(sel, 12., C(0xffffff, if on || self.hov(sel) { 0.16 } else { 0.09 }));
            self.g.text(&name(only), r(sel.x + 36., sel.y, sel.w - 50., sel.h), t(15., W::Bold, HI).mid());
            self.g.icon(icons::DOWN, sel.x + 20., sel.y + 19., 16., MUTED, false);
            self.hit(sel, move |a| a.src_menu = !on);
        }
        let spin = if qs.len() > 1 { sel.right() + 22. } else { p.x + 34. };
        if self.det.pending > 0 { self.g.spinner(spin, p.y + 32., 10., self.t0.elapsed().as_secs_f32()); self.animating = true; }
        let srcs: Vec<Src> = self.det.srcs.iter().filter(|s| only == 0 || id(s.res) == only).cloned().collect();
        let srcs = if self.cfg.by_speed { self.by_speed(srcs, only) } else { srcs };
        self.src_over = None;
        if srcs.is_empty() {
            if self.det.pending == 0 && self.det.ready {
                self.g.text("ما فيه مصادر لهذا العنوان", r(p.x + 24., p.y + p.h * 0.35, p.w - 48., 36.), t(20., W::Black, HI).center());
                self.g.text("الروابط تجي من الإضافات. ثبّت إضافة مصادر من صفحة الإضافات.", r(p.x + 30., p.y + p.h * 0.35 + 40., p.w - 60., 80.), t(15., W::Medium, MUTED).body().center().lines(3));
                self.button(r(p.x + p.w / 2. - 80., p.y + p.h * 0.35 + 124., 160., 44.), "", "الإضافات", true, |a| a.go(Page::Addons));
            }
            return;
        }
        let area = r(p.x + 10., p.y + 60., p.w - 20., p.h - 70.);
        let st = t(13.5, W::Medium, MUTED).body().left().lines(4);
        let hs: Vec<f32> = srcs.iter().map(|s| if self.cfg.src_tidy { crate::about::ROW } else { 48. + self.g.measure(&s.desc, area.w - 76., st).1 }).collect();
        let off = self.scroll("src", area, hs.iter().map(|h| h + 8.).sum::<f32>(), false);
        self.clip(area);
        let mut y = area.y - off;
        if !playing {
            let mut top = y;
            let seen: Vec<Src> = srcs.iter().zip(&hs).filter(|x| { let at = top; top += x.1 + 8.; at + x.1 > area.y && at < area.bottom() }).map(|x| x.0.clone()).collect();
            self.race_seen(seen);
        }
        for (i, (s, sh)) in srcs.iter().zip(&hs).enumerate() {
            let a = r(area.x, y, area.w, *sh);
            y += sh + 8.;
            if a.bottom() < area.y || a.y > area.bottom() { continue }
            let now = self.pl.as_ref().is_some_and(|p| p.plays(s));
            let hv = self.hov(a) && area.has(self.mouse);
            if hv { self.src_over = Some((i, s.stream.source.clone())); }
            self.g.fill(a, 12., C(0xffffff, if hv || now { 0.13 } else { 0.05 }));
            let tidy = self.cfg.src_tidy;
            if tidy { self.about_row(s, a, hv); } else { self.g.text(&s.title, r(a.x + 16., a.y + 8., a.w - 150., 24.), t(15., W::Bold, HI).left().body()); }
            let ready = !now && !playing && self.race_ready(s);
            let busy = !now && !ready && !playing && self.race_busy(s);
            if busy {
                let b = r(if tidy { a.x + 12. } else { a.right() - 92. }, a.y + 10., 80., 24.);
                self.g.fill(b, 12., C(0xffffff, 0.12));
                self.g.text("يتجهز…", b, t(12.5, W::Bold, MUTED).center().mid());
            } else if now || ready || (i == 0 && s.playable && !playing && !self.cfg.by_speed) {
                let b = r(if tidy { a.x + 12. } else { a.right() - 92. }, a.y + 10., 80., 24.);
                self.g.fill(b, 12., ACC);
                self.g.text(if now { "يعمل الآن" } else if ready { "جاهز" } else if only == 0 && s.res == self.want_quality() { "الأنسب" } else { "الأسرع" }, b, t(12.5, W::Black, ONA).center().mid());
            } else if !tidy { self.g.text(&s.addon, r(a.right() - 142., a.y + 8., 128., 24.), t(12.5, W::Medium, DIM).body()); }
            if !tidy {
                self.g.text(&s.desc, r(a.x + 16., a.y + 34., a.w - 76., a.h - 40.), st);
                self.g.icon(icons::PLAY, a.right() - 30., a.bottom() - 24., 20., C(0xffffff, if hv { 1. } else { 0.4 }), true);
            }
            if hv && !playing { self.race_hover(s); }
            let s = s.clone();
            self.hit(a, move |a| if a.pl.is_some() { a.switch_src(s.clone()) } else { a.play_src(s.clone()) });
        }
        self.unclip();
        if self.src_menu && qs.len() > 1 {
            // A click anywhere else puts the menu away.
            self.hit(p, |a| a.src_menu = false);
            let total = self.det.srcs.len();
            let m = r(sel.x, sel.bottom() + 6., 210., (qs.len() + 1) as f32 * 42. + 12.);
            self.g.fill(m, 14., C(0x18181b, 1.));
            self.g.stroke(m, 14., C(0xffffff, 0.16), 1.);
            for (i, (q, n)) in std::iter::once((0, total)).chain(qs.iter().map(|q| (id(q.0), q.1))).enumerate() {
                let a = r(m.x + 6., m.y + 6. + i as f32 * 42., m.w - 12., 40.);
                if q == only || self.hov(a) { self.g.fill(a, 10., C(0xffffff, if q == only { 0.16 } else { 0.08 })); }
                self.g.text(&name(q), r(a.x + 50., a.y, a.w - 64., a.h), t(15., W::Bold, HI).mid());
                self.g.text(&n.to_string(), r(a.x + 14., a.y, 40., a.h), t(13., W::Medium, DIM).body().left().mid());
                self.hit(a, move |a| { a.src_q = q; a.src_menu = false; a.scrolls.remove("src"); a.race_look(); });
            }
        }
    }
    pub fn mark_watched(&mut self, id: &str, on: bool) {
        let v = self.core.read().meta_details.meta_items.iter().find_map(|r| r.content.as_ref()?.ready()?.videos.iter().find(|v| v.id == id).cloned());
        if let Some(v) = v { self.core.send_to(CoreField::MetaDetails, Action::MetaDetails(ActionMetaDetails::MarkVideoAsWatched(v, on))); }
    }
    pub fn pick_source(&mut self, id: &str) {
        let (ty, m) = (self.det.ty.clone(), self.det.id.clone());
        self.intent = Some((id.into(), std::time::Instant::now()));
        self.src_menu = false;
        self.scrolls.remove("src");
        self.load_details(&ty, &m, Some(id.into()));
        self.show_src = true;
    }
    /// Full-width Episodes section (4-5 column grid or list, matching modern streaming layout).
    fn episodes_grid(&mut self, y0: f32, w: f32, clip: R) -> f32 {
        let mut y = y0 + 12.;
        if !self.det.ready {
            self.g.spinner(w / 2., y + 60., 20., self.t0.elapsed().as_secs_f32());
            self.animating = true;
            return 140.;
        }
        let seasons = self.det.seasons.clone();
        let eps: Vec<Rc<Ep>> = self.det.eps.iter().filter(|e| e.season == self.season).cloned().collect();
        let yr = eps.first().and_then(|e| e.date).map(|d| d.format("%Y").to_string()).unwrap_or_default();
        let count = lang::pick(format!("{} حلقة", eps.len()), format!("{} {}", eps.len(), if eps.len() == 1 { "episode" } else { "episodes" }));
        let ep_count = if yr.is_empty() { count } else { format!("{count} · {yr}") };

        // Header: "الحلقات" on the right, Grid/List toggle + Season pills on the left/below.
        self.g.text("الحلقات", r(44., y, w - 88., 34.), t(25., W::Black, HI));
        self.g.text(&ep_count, r(44., y + 34., w - 88., 22.), t(13.5, W::Bold, DIM).verbatim());

        // Grid / List toggle pills on the left of the header.
        let mut tx = 44.;
        let g_on = self.ep_grid;
        let gl = r(tx, y + 6., 74., 34.);
        let gh = self.hov(gl) as u8 as f32;
        self.g.fill(gl, 17., if g_on { ACC } else { C(0xffffff, 0.08 + 0.08 * gh) });
        self.g.text("شبكة", gl, t(13.5, W::Bold, if g_on { ONA } else { HI }).center().mid());
        self.hit(gl, |a| a.ep_grid = true);
        tx = gl.right() + 8.;
        let ll = r(tx, y + 6., 74., 34.);
        let lh = self.hov(ll) as u8 as f32;
        self.g.fill(ll, 17., if !g_on { ACC } else { C(0xffffff, 0.08 + 0.08 * lh) });
        self.g.text("قائمة", ll, t(13.5, W::Bold, if !g_on { ONA } else { HI }).center().mid());
        self.hit(ll, |a| a.ep_grid = false);
        y += 66.;

        // Wrapped season selector pills.
        if seasons.len() > 1 {
            let mut sx = w - 44.;
            for s in seasons {
                let lbl = crate::lang::season(s);
                let pw = self.g.measure(&lbl, 220., t(14., W::Bold, HI).verbatim()).0 + 30.;
                if sx - pw < 44. { sx = w - 44.; y += 42.; }
                let b = r(sx - pw, y, pw, 34.);
                let on = s == self.season;
                let hv = self.hov(b) as u8 as f32;
                self.g.fill(b, 17., if on { ACC } else { C(0xffffff, 0.08 + 0.08 * hv) });
                self.g.text(&lbl, b, t(14., W::Bold, if on { ONA } else { HI }).center().mid().verbatim());
                self.hit(b, move |a| { a.season = s; });
                sx = b.x - 8.;
            }
            y += 48.;
        }

        let names = if self.cfg.arabic { ar::episodes(&self.det.id) } else { Default::default() };
        let spoil = self.core.read().ctx.profile.settings.hide_spoilers;
        let now = chrono::Utc::now();

        if self.ep_grid {
            let gap = 16.;
            let cols = ((w - 88. + gap) / (235. + gap)).floor().clamp(2., 5.) as usize;
            let cw = (w - 88. - gap * (cols - 1) as f32) / cols as f32;
            let th = (cw * 0.56).round();
            let ch = th + 106.;
            let rows = eps.len().div_ceil(cols);
            for (i, e) in eps.iter().enumerate() {
                let (col, row) = (i % cols, i / cols);
                let cx = w - 44. - cw - col as f32 * (cw + gap);
                let cy = y + row as f32 * (ch + 16.);
                let card = r(cx, cy, cw, ch);
                if card.bottom() < clip.y || card.y > clip.bottom() { continue; }
                let hv = self.hov(card);
                if !soon_at(e.date) { self.ep_seen(&e.id); }
                if hv && !soon_at(e.date) { self.intend(&e.id); }
                let n = names.get(&e.id);
                let title = n.map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| e.name.clone());
                let desc = n.map(|n| n.desc.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| e.desc.clone());
                let hide = spoil && !e.watched;

                // 16:9 Thumbnail
                let thumb = r(cx, cy, cw, th);
                self.g.fill(thumb, 12., C(0x18181d, 1.));
                if !hide { self.thumb(n.map(|n| n.thumb.clone()), e.thumb.clone(), thumb, 12., (cw * self.g.scale).ceil() as u32); }
                self.g.grad(r(thumb.x, thumb.y + thumb.h * 0.45, thumb.w, thumb.h * 0.55), C(0, 0.), C(0, 0.72), false);
                if hv {
                    self.g.fill(thumb, 12., C(0, 0.35));
                    self.g.stroke(thumb, 12., C(0xffffff, 0.45), 1.5);
                    self.g.circle(thumb.x + thumb.w / 2., thumb.y + thumb.h / 2., 22., ACC);
                    self.g.icon(icons::PLAY, thumb.x + thumb.w / 2. + 1., thumb.y + thumb.h / 2., 20., ONA, true);
                }

                // Episode number badge (top-right of thumb)
                let num = e.ep.to_string();
                let nw = self.g.measure(&num, 60., t(12., W::Black, HI).verbatim()).0 + 14.;
                let nb = r(thumb.right() - nw - 8., thumb.y + 8., nw, 22.);
                self.g.fill(nb, 8., raw(0).a(0.72));
                self.g.text(&num, nb, t(12., W::Black, raw(0xffffff)).center().mid().verbatim());

                // Watched badge or progress bar (bottom-left of thumb)
                if e.watched {
                    let wb = r(thumb.x + 8., thumb.bottom() - 28., 96., 22.);
                    self.g.fill(wb, 8., raw(0x064e3b).a(0.85));
                    self.g.text("تمت المشاهدة", wb, t(11., W::Bold, raw(0x6ee7b7)).center().mid());
                } else if e.progress > 0. {
                    let pb = r(thumb.x + 10., thumb.bottom() - 10., thumb.w - 20., 4.);
                    self.g.fill(pb, 2., raw(0).a(0.6));
                    let bw = (pb.w * e.progress).clamp(6., pb.w);
                    self.g.fill(r(pb.right() - bw, pb.y, bw, 4.), 2., ACC);
                }

                // Text below thumbnail: Title, E{ep} · date, 2-line synopsis.
                let ty_y = thumb.bottom() + 8.;
                self.g.text(&title, r(cx, ty_y, cw, 24.), t(15., W::Black, if e.watched { MUTED } else { HI }).verbatim());
                let soon = e.date.is_some_and(|d| d > now);
                let dt = e.date.map(|d| if soon { crate::lang::airs(date_ar(d)) } else { date_ar(d) }).unwrap_or_default();
                // Beginning with a word of the language, so that number and date keep their places.
                let sub = crate::lang::pick(format!("الحلقة {}", e.ep), format!("Episode {}", e.ep));
                let sub = if dt.is_empty() { sub } else { format!("{sub}  ·  {dt}") };
                self.g.text(&sub, r(cx, ty_y + 24., cw, 20.), t(12., W::Bold, DIM).body().verbatim());
                if !hide {
                    self.g.text(&desc, r(cx, ty_y + 46., cw, 44.), t(12.5, W::Medium, MUTED).body().lines(2).verbatim());
                }

                let id = e.id.clone();
                self.hit(card, move |a| a.play(Some(id.clone())));

                // Hover quick actions on top-left of thumbnail: Watched toggle & Sources picker.
                if hv {
                    let c1 = r(thumb.x + 8., thumb.y + 8., 28., 28.);
                    self.g.fill(c1, 8., if e.watched { ACC } else { raw(0).a(0.7) });
                    self.g.icon(icons::CHECK, c1.x + 14., c1.y + 14., 15., if e.watched { ONA } else { raw(0xffffff) }, false);
                    let (id1, w8) = (e.id.clone(), e.watched);
                    self.hit(c1, move |a| a.mark_watched(&id1, !w8));

                    let c2 = r(c1.right() + 6., thumb.y + 8., 28., 28.);
                    self.g.fill(c2, 8., raw(0).a(0.7));
                    self.g.icon(icons::LIST, c2.x + 14., c2.y + 14., 15., raw(0xffffff), false);
                    let id2 = e.id.clone();
                    self.hit(c2, move |a| a.pick_source(&id2));
                }
            }
            y += rows as f32 * (ch + 16.) + 18.;
        } else {
            let rh = 104.;
            for e in &eps {
                let a = r(44., y, w - 88., rh - 10.);
                y += rh;
                if a.bottom() < clip.y || a.y > clip.bottom() { continue; }
                let hv = self.hov(a);
                if !soon_at(e.date) { self.ep_seen(&e.id); }
                if hv && !soon_at(e.date) { self.intend(&e.id); }
                let n = names.get(&e.id);
                let title = n.map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| e.name.clone());
                let desc = n.map(|n| n.desc.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| e.desc.clone());
                let hide = spoil && !e.watched;
                self.g.fill(a, 14., C(0xffffff, if hv { 0.1 } else { 0.045 }));
                let th = r(a.right() - 156., a.y + 8., 146., 78.);
                self.g.fill(th, 10., C(0x18181d, 1.));
                if !hide { self.thumb(n.map(|n| n.thumb.clone()), e.thumb.clone(), th, 10., 300); }
                if hv { self.g.fill(th, 10., C(0, 0.45)); self.g.icon(icons::PLAY, th.x + 73., th.y + 39., 26., WHITE, true); }
                if e.progress > 0. { let bw = (th.w - 12.) * e.progress; self.g.fill(r(th.right() - 6. - bw, th.bottom() - 8., bw, 3.), 1.5, ACC); }
                let soon = e.date.is_some_and(|d| d > now);
                let tx = r(a.x + 100., a.y + 10., a.w - 270., 26.);
                self.g.text(&format!("{}. {title}", e.ep), tx, t(16., W::Black, if e.watched { MUTED } else { HI }).verbatim());
                self.g.text(&e.date.map(|d| if soon { crate::lang::airs(date_ar(d)) } else { date_ar(d) }).unwrap_or_default(), r(tx.x, tx.y + 26., tx.w, 20.), t(12.5, W::Medium, DIM).body().verbatim());
                if !hide { self.g.text(&desc, r(tx.x, tx.y + 46., tx.w, 34.), t(13., W::Medium, MUTED).body().lines(2).verbatim()); }
                let id = e.id.clone();
                self.hit(a, move |a| a.play(Some(id.clone())));
                let c1 = r(a.x + 14., a.y + 28., 36., 36.);
                if e.watched { self.g.circle(c1.x + 18., c1.y + 18., 12., ACC); }
                self.g.icon(icons::CHECK, c1.x + 18., c1.y + 18., 16., if e.watched { ONA } else { C(0xffffff, if self.hov(c1) { 1. } else { 0.35 }) }, false);
                let (id1, w8) = (e.id.clone(), e.watched);
                self.hit(c1, move |a| a.mark_watched(&id1, !w8));
                let c2 = r(a.x + 56., a.y + 28., 36., 36.);
                self.g.icon(icons::LIST, c2.x + 18., c2.y + 18., 17., C(0xffffff, if self.hov(c2) { 1. } else { 0.45 }), false);
                let id2 = e.id.clone();
                self.hit(c2, move |a| a.pick_source(&id2));
            }
            y += 16.;
        }
        y - y0
    }
    #[allow(dead_code)]
    fn episodes(&mut self, p: R) {
        let seasons = self.det.seasons.clone();
        let sa = r(p.x + 10., p.y + 12., p.w - 20., 42.);
        let label = |s: u32| crate::lang::season(s);
        let len: f32 = seasons.iter().map(|s| self.g.measure(&label(*s), 400., t(15., W::Bold, HI)).0 + 40.).sum::<f32>() + 10.;
        let off = self.scroll("seasons", sa, len, self.shift);
        self.clip(sa);
        let mut x = sa.right() - 4. + off;
        for s in seasons { x = self.pill(x, sa.y + 3., &label(s), s == self.season, move |a| { a.season = s; a.scroll_by("eps", -1e9); }); }
        self.unclip();
        let eps: Vec<Rc<Ep>> = self.det.eps.iter().filter(|e| e.season == self.season).cloned().collect();
        let names = if self.cfg.arabic { ar::episodes(&self.det.id) } else { Default::default() };
        let spoil = self.core.read().ctx.profile.settings.hide_spoilers;
        let area = r(p.x + 10., p.y + 62., p.w - 20., p.h - 72.);
        let rh = 92.;
        let off = self.scroll("eps", area, eps.len() as f32 * rh, false);
        self.clip(area);
        let now = chrono::Utc::now();
        for (i, e) in eps.iter().enumerate() {
            let a = r(area.x, area.y + i as f32 * rh - off, area.w, rh - 8.);
            if a.bottom() < area.y || a.y > area.bottom() { continue }
            let hv = self.hov(a);
            if !soon_at(e.date) { self.ep_seen(&e.id); }
            if hv && !soon_at(e.date) { self.intend(&e.id); }
            let n = names.get(&e.id);
            let name = n.map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or(e.name.clone());
            let desc = n.map(|n| n.desc.clone()).filter(|n| !n.is_empty()).unwrap_or(e.desc.clone());
            self.g.fill(a, 12., C(0xffffff, if hv { 0.12 } else { 0.04 }));
            let th = r(a.right() - 132., a.y + 7., 124., 70.);
            self.g.fill(th, 8., C(0x1c1c20, 1.));
            let hide = spoil && !e.watched;
            if !hide { self.thumb(n.map(|n| n.thumb.clone()), e.thumb.clone(), th, 8., 260); }
            if hv { self.g.fill(th, 8., C(0, 0.45)); self.g.icon(icons::PLAY, th.x + 62., th.y + 35., 28., WHITE, true); }
            if e.progress > 0. { let bw = (th.w - 12.) * e.progress; self.g.fill(r(th.right() - 6. - bw, th.bottom() - 8., bw, 3.), 1.5, ACC); }
            let soon = e.date.is_some_and(|d| d > now);
            let tx = r(a.x + 52., a.y + 6., a.w - 194., 26.);
            self.g.text(&format!("{}. {name}", e.ep), tx, t(16., W::Bold, if e.watched { MUTED } else { HI }));
            self.g.text(&e.date.map(|d| if soon { crate::lang::airs(date_ar(d)) } else { date_ar(d) }).unwrap_or_default(), r(tx.x, tx.y + 25., tx.w, 20.), t(12.5, W::Medium, DIM).body());
            if !hide { self.g.text(&desc, r(tx.x, tx.y + 45., tx.w, 24.), t(13., W::Medium, MUTED).body()); }
            let id = e.id.clone();
            self.hit(a, move |a| a.play(Some(id.clone())));
            // Watched toggle, and the manual source list.
            let c1 = r(a.x + 8., a.y + 6., 36., 34.);
            if e.watched { self.g.circle(c1.x + 18., c1.y + 17., 11., ACC); }
            self.g.icon(icons::CHECK, c1.x + 18., c1.y + 17., 15., if e.watched { ONA } else { C(0xffffff, if self.hov(c1) { 1. } else { 0.3 }) }, false);
            let (id, w8) = (e.id.clone(), e.watched);
            self.hit(c1, move |a| a.mark_watched(&id, !w8));
            let c2 = r(a.x + 8., a.y + 44., 36., 34.);
            self.g.icon(icons::LIST, c2.x + 18., c2.y + 17., 17., C(0xffffff, if self.hov(c2) { 1. } else { 0.45 }), false);
            let id = e.id.clone();
            self.hit(c2, move |a| a.pick_source(&id));
        }
        self.unclip();
        if !self.det.ready { self.g.spinner(p.x + p.w / 2., p.y + p.h / 2., 20., self.t0.elapsed().as_secs_f32()); self.animating = true; }
    }

    // ------------------------------------------------------------ addons

    pub fn addons(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        let (installed_list, installed_urls, installed_ids): (Vec<Descriptor>, std::collections::HashSet<String>, std::collections::HashSet<String>) = {
            let c = self.core.read();
            let urls = c.ctx.profile.addons.iter().map(|a| a.transport_url.to_string()).collect();
            let ids = c.ctx.profile.addons.iter().map(|a| a.manifest.id.clone()).collect();
            (c.installed_addons.catalog.clone(), urls, ids)
        };
        let inst_count = installed_list.len();

        // Top bar: Browse & Installed(N) tabs, Search field, Paste manifest URL, and Adult filter.
        let mut x = w - 36.;
        x = self.pill(x, 78., "تصفح", self.addons_tab == 1, |a| {
            a.addons_tab = 1;
            a.scroll_by("Addons", -1e9);
            if !a.addons.loaded && !a.addons.loading { a.addons_refresh(); }
        });
        let inst_label = format!("{}  {inst_count}", crate::lang::tl("مثبتة"));
        let (iw, _) = self.g.measure(&inst_label, 220., t(15., W::Bold, HI).verbatim());
        let ib = r(x - iw - 32., 78., iw + 32., 36.);
        let ih = self.hov(ib) as u8 as f32;
        self.g.fill(ib, 18., if self.addons_tab == 0 { ACC } else { C(0xffffff, 0.08 + 0.08 * ih) });
        self.g.text(&inst_label, ib, t(15., W::Bold, if self.addons_tab == 0 { ONA } else { HI }).center().mid().verbatim());
        self.hit(ib, |a| { a.addons_tab = 0; a.scroll_by("Addons", -1e9); });
        x = ib.x - 12.;

        let left_x = 36.;

        // Search field + Paste manifest URL field between left_x and x.
        let gap = (x - left_x).max(0.);
        let sw = (gap * 0.38).clamp(160., 260.);
        let search_r = r(x - sw, 76., sw, 40.);
        self.field(Field::AddonSearch, search_r, "ابحث عن الإضافات", icons::SEARCH);
        let url_avail = search_r.x - 10. - left_x - 76.;
        if url_avail > 100. {
            self.field(Field::AddonUrl, r(left_x + 76., 76., url_avail, 40.), "الصق رابط manifest أو stremio://", icons::LINK);
            self.button(r(left_x, 76., 68., 40.), "", "أضف", true, |a| {
                let u = a.texts.remove(&Field::AddonUrl).unwrap_or_default();
                a.ask_addon(&u);
            });
        }

        let mut top_y = 128.;
        if self.addons_tab == 1 {
            // Wrapped category pills.
            let mut cx = w - 36.;
            let mut cy = top_y;
            let cats = self.addons.cats.clone();
            let cur_cat = self.addons.cat.clone();
            let mut cat_pill = |a: &mut App, label: &str, slug: String, on: bool, verbatim: bool| {
                let st = if verbatim { t(14., W::Bold, HI).verbatim() } else { t(14., W::Bold, HI) };
                let (pw, _) = a.g.measure(label, 220., st);
                let bw = pw + 26.;
                if cx - bw < 36. { cx = w - 36.; cy += 38.; }
                let b = r(cx - bw, cy, bw, 32.);
                let hv = a.hov(b) as u8 as f32;
                a.g.fill(b, 16., if on { ACC } else { C(0xffffff, 0.07 + 0.08 * hv) });
                let mut ts = t(14., W::Bold, if on { ONA } else { MUTED }).center().mid();
                if verbatim { ts = ts.verbatim(); }
                a.g.text(label, b, ts);
                a.hit(b, move |a| { a.addons.cat = slug.clone(); a.addons_refresh(); });
                cx = b.x - 8.;
            };
            cat_pill(self, "الكل", String::new(), cur_cat.is_empty(), false);
            for c in cats {
                let on = cur_cat == c.slug;
                cat_pill(self, &c.name, c.slug, on, true);
            }

            // Sort pills row.
            let mut sx = cx - 8.;
            let mut sy = cy;
            let sort_items: [(u8, &'static str, &'static str); 3] = [
                (0, icons::STAR, "الأعلى تقييماً"),
                (1, icons::TREND, "الأكثر صعوداً"),
                (2, icons::SPARK, "أضيف حديثاً"),
            ];
            let need_w: f32 = sort_items.iter().map(|(_, _, l)| self.g.measure(l, 200., t(14., W::Bold, HI)).0 + 52.).sum::<f32>() + 16.;
            if sx - need_w < 36. { sx = w - 36.; sy += 40.; }
            for (idx, ic, label) in sort_items {
                let on = self.addons.sort == idx;
                let (lw, _) = self.g.measure(label, 200., t(14., W::Bold, HI));
                let bw = lw + 48.;
                let b = r(sx - bw, sy, bw, 32.);
                let hv = self.hov(b) as u8 as f32;
                self.g.fill(b, 16., if on { ACC } else { C(0xffffff, 0.08 + 0.08 * hv) });
                let fg = if on { ONA } else { HI };
                self.g.icon(ic, b.right() - 18., b.y + b.h / 2., 15., fg, on);
                self.g.text(label, r(b.x + 12., b.y, b.w - 38., b.h), t(14., W::Bold, fg).mid());
                self.hit(b, move |a| { if a.addons.sort != idx { a.addons.sort = idx; a.addons_refresh(); } });
                sx = b.x - 8.;
            }
            top_y = sy + 44.;
        }

        let area = r(0., top_y, w, h - top_y);
        if self.addons_tab == 1 {
            let items = self.addons.items.clone();
            let loading = self.addons.loading;
            let error = self.addons.error;
            let has_more = self.addons.has_more;
            if items.is_empty() {
                if loading {
                    self.g.spinner(w / 2., area.y + area.h / 2., 22., self.t0.elapsed().as_secs_f32());
                    self.animating = true;
                } else if error {
                    self.g.text("تعذّر تحميل دليل الإضافات", r(40., area.y + area.h / 2. - 46., w - 80., 34.), t(19., W::Bold, MUTED).center());
                    self.button(r(w / 2. - 90., area.y + area.h / 2., 180., 44.), icons::REFRESH, "حاول مرة ثانية", true, |a| a.addons_refresh());
                } else {
                    self.g.text("ما فيه نتائج", r(40., area.y + area.h / 2. - 18., w - 80., 34.), t(19., W::Bold, MUTED).center());
                }
                return;
            }
            let expanded_id = self.addons.expanded.clone();
            let total_h: f32 = items.iter().map(|e| if expanded_id.as_deref() == Some(e.uuid.as_str()) { 166. } else { 108. } + 10.).sum::<f32>() + if loading { 60. } else { 20. } + self.pad();
            let off = self.scroll("Addons", area, total_h, false);
            if has_more && !loading && off + area.h >= total_h - 320. { self.addons_more(); }
            self.clip(area);
            let mut y = area.y + 4. - off;
            for e in items {
                let exp = expanded_id.as_deref() == Some(e.uuid.as_str());
                let ch = if exp { 166. } else { 108. };
                let a = r(36., y, w - 72., ch);
                y += ch + 10.;
                if a.bottom() < area.y || a.y > area.bottom() { continue; }
                let hv = self.hov(a);
                self.g.fill(a, 16., C(0xffffff, if hv { 0.075 } else { 0.048 }));
                self.g.stroke(a, 16., C(0xffffff, if hv { 0.16 } else { 0.08 }), 1.);

                // Right-side icon tile.
                let ic = r(a.right() - 74., a.y + 24., 56., 56.);
                self.g.fill(ic, 14., C(0xffffff, 0.06));
                match e.logo.as_deref().and_then(|u| self.img.get(u, 112)) {
                    Some((b, f)) => self.g.contain(&b, ic.grow(-4.), f, true),
                    None => self.g.icon(icons::PUZZLE, ic.x + 28., ic.y + 28., 30., MUTED, false),
                }

                // Left-side action button + chevron.
                let have = installed_ids.contains(&e.id) || installed_urls.contains(&e.manifest_url);
                let busy = self.addons.installing.contains(&e.manifest_url);
                let chev = r(a.x + 12., a.y + 34., 30., 36.);
                let chv = self.hov(chev);
                self.g.icon(if exp { icons::DOWN } else { icons::FORWARD }, chev.x + 15., chev.y + 18., 16., if chv { HI } else { DIM }, false);
                let uuid_t = e.uuid.clone();
                self.hit(chev, move |a| {
                    if a.addons.expanded.as_deref() == Some(uuid_t.as_str()) { a.addons.expanded = None; }
                    else { a.addons.expanded = Some(uuid_t.clone()); }
                });
                let btn = r(chev.right() + 6., a.y + 33., 112., 38.);
                if have {
                    self.g.fill(btn, 19., ACC.a(0.18));
                    self.g.stroke(btn, 19., ACC.a(0.35), 1.);
                    self.g.text("مثبتة", btn, t(14., W::Bold, HI).center().mid());
                    let cu = e.configure_url.clone();
                    self.hit(btn, move |a| {
                        if let Some(u) = &cu { crate::open_url(u); } else { a.addons_tab = 0; }
                    });
                } else if busy {
                    self.g.fill(btn, 19., C(0xffffff, 0.1));
                    self.g.spinner(btn.x + btn.w / 2., btn.y + btn.h / 2., 10., self.t0.elapsed().as_secs_f32());
                    self.animating = true;
                } else if e.config_req {
                    let (mu, cu) = (e.manifest_url.clone(), e.configure_url.clone());
                    self.button(btn, icons::GEAR, "إعداد", false, move |a| a.install_addon_direct(mu.clone(), cu.clone(), true));
                } else {
                    let (mu, cu) = (e.manifest_url.clone(), e.configure_url.clone());
                    self.button(btn, icons::PLUS, "تثبيت", true, move |a| a.install_addon_direct(mu.clone(), cu.clone(), false));
                }

                // Title + star badge + 24h rising badge + NSFW badge.
                let text_left = btn.right() + 18.;
                let text_right = ic.x - 16.;
                let tw = (text_right - text_left).max(80.);
                let (nw, _) = self.g.measure(&e.name, tw.min(420.), t(18., W::Black, HI).verbatim());
                let name_w = nw.min(tw);
                self.g.text(&e.name, r(text_right - name_w, a.y + 14., name_w, 28.), t(18., W::Black, HI).verbatim());
                let mut bx = text_right - name_w - 10.;
                if e.stars > 0 && bx - 74. > text_left {
                    let s_txt = format!("★ {}", crate::addons::format_stars(e.stars));
                    let (sw, _) = self.g.measure(&s_txt, 110., t(12.5, W::Bold, raw(0xfbbf24)).verbatim());
                    let sb = r(bx - sw - 18., a.y + 16., sw + 18., 24.);
                    self.g.fill(sb, 12., raw(0x312e81).a(0.45));
                    self.g.stroke(sb, 12., raw(0x818cf8).a(0.35), 1.);
                    self.g.text(&s_txt, sb, t(12.5, W::Bold, raw(0xfbbf24)).center().mid().verbatim());
                    bx = sb.x - 8.;
                }
                if e.rising > 0 && bx - 84. > text_left {
                    let r_txt = format!("+{} / 24h", e.rising);
                    let (rw, _) = self.g.measure(&r_txt, 110., t(12., W::Bold, raw(0xfda4af)).verbatim());
                    let rb = r(bx - rw - 18., a.y + 16., rw + 18., 24.);
                    self.g.fill(rb, 12., raw(0xf43f5e).a(0.18));
                    self.g.stroke(rb, 12., raw(0xfb7185).a(0.42), 1.);
                    self.g.text(&r_txt, rb, t(12., W::Bold, raw(0xfda4af)).center().mid().verbatim());
                }

                // Description (2 lines).
                let desc = e.desc.replace('\n', " ");
                self.g.text(&desc, r(text_left, a.y + 46., tw, 48.), t(13.5, W::Medium, MUTED).body().lines(2).verbatim());

                // Expanded details bar.
                if exp {
                    self.g.fill(r(a.x + 18., a.y + 106., a.w - 36., 1.), 0., LINE);
                    let mut ex = a.right() - 20.;
                    let ey = a.y + 118.;
                    if !e.version.is_empty() {
                        let vt = format!("v{}", e.version);
                        let (vw, _) = self.g.measure(&vt, 100., t(13., W::Bold, DIM).verbatim());
                        self.g.text(&vt, r(ex - vw, ey, vw, 32.), t(13., W::Bold, DIM).mid().verbatim());
                        ex -= vw + 14.;
                    }
                    let tags = if !e.categories.is_empty() { e.categories.join(" · ") } else { e.types.iter().map(|t| ty_ar(t)).collect::<Vec<_>>().join(crate::lang::comma()) };
                    if !tags.is_empty() {
                        let tag_w = (ex - a.x - 320.).max(60.);
                        self.g.text(&tags, r(ex - tag_w, ey, tag_w, 32.), t(13., W::Medium, DIM).mid().verbatim());
                    }
                    let mut lx = a.x + 18.;
                    if e.configurable && let Some(cu) = e.configure_url.clone() {
                        self.button(r(lx, ey, 96., 34.), icons::GEAR, "إعداد", false, move |_| crate::open_url(&cu));
                        lx += 104.;
                    }
                    if !e.url.is_empty() {
                        let pu = e.url.clone();
                        self.button(r(lx, ey, 118., 34.), icons::LINK, "صفحة الإضافة", false, move |_| crate::open_url(&pu));
                        lx += 126.;
                    }
                    for inst in e.instances.iter().take(2) {
                        if lx + 110. > ex - 60. { break; }
                        let mu = inst.manifest_url.clone();
                        let cu = inst.configure_url.clone();
                        let lbl = inst.name.clone();
                        let (iw, _) = self.g.measure(&lbl, 130., t(13., W::Bold, HI).verbatim());
                        let bw = (iw + 26.).min(140.);
                        let ib = r(lx, ey + 1., bw, 32.);
                        let ih = self.hov(ib) as u8 as f32;
                        self.g.fill(ib, 16., C(0xffffff, 0.08 + 0.08 * ih));
                        self.g.text(&lbl, ib, t(13., W::Bold, HI).center().mid().verbatim());
                        self.hit(ib, move |a| a.install_addon_direct(mu.clone(), cu.clone(), false));
                        lx += bw + 8.;
                    }
                }
            }
            if loading {
                self.g.spinner(w / 2., y + 22., 16., self.t0.elapsed().as_secs_f32());
                self.animating = true;
            }
            self.unclip();
        } else {
            // Installed tab (filtered by AddonSearch if non-empty).
            let q = self.texts.get(&Field::AddonSearch).map(|s| s.trim().to_lowercase()).unwrap_or_default();
            let list: Vec<Descriptor> = if q.is_empty() {
                installed_list
            } else {
                installed_list.into_iter().filter(|d| {
                    d.manifest.name.to_lowercase().contains(&q)
                        || d.manifest.id.to_lowercase().contains(&q)
                        || d.manifest.description.as_deref().unwrap_or("").to_lowercase().contains(&q)
                }).collect()
            };
            if list.is_empty() {
                self.g.text("ما فيه نتائج", r(40., area.y + area.h / 2. - 18., w - 80., 34.), t(19., W::Bold, MUTED).center());
                return;
            }
            let off = self.scroll("Addons", area, list.len() as f32 * 106. + 20. + self.pad(), false);
            self.clip(area);
            for (i, d) in list.into_iter().enumerate() {
                let a = r(36., area.y + 4. + i as f32 * 106. - off, w - 72., 96.);
                if a.bottom() < area.y || a.y > area.bottom() { continue; }
                let hv = self.hov(a);
                self.g.fill(a, 16., C(0xffffff, if hv { 0.075 } else { 0.048 }));
                self.g.stroke(a, 16., C(0xffffff, if hv { 0.16 } else { 0.08 }), 1.);
                let ic = r(a.right() - 74., a.y + 20., 56., 56.);
                self.g.fill(ic, 14., C(0xffffff, 0.06));
                match d.manifest.logo.as_ref().and_then(|u| self.img.get(u.as_str(), 112)) {
                    Some((b, f)) => self.g.contain(&b, ic.grow(-4.), f, true),
                    None => self.g.icon(icons::PUZZLE, ic.x + 28., ic.y + 28., 30., MUTED, false),
                }
                let tw = a.w - 280.;
                self.g.text(&d.manifest.name, r(a.right() - 92. - tw, a.y + 12., tw, 28.), t(18., W::Black, HI).verbatim());
                self.g.text(&d.manifest.types.iter().map(|t| ty_ar(t)).collect::<Vec<_>>().join(crate::lang::comma()), r(a.right() - 92. - tw, a.y + 40., tw, 20.), t(13., W::Bold, DIM));
                self.g.text(d.manifest.description.as_deref().unwrap_or("").split('\n').next().unwrap_or(""), r(a.right() - 92. - tw, a.y + 62., tw, 24.), t(13.5, W::Medium, MUTED).body().verbatim());
                let b = r(a.x + 18., a.y + 28., 116., 40.);
                if d.manifest.behavior_hints.configurable {
                    let u = d.transport_url.as_str().replace("manifest.json", "configure");
                    self.button(r(a.x + 142., a.y + 28., 40., 40.), icons::GEAR, "", false, move |_| crate::open_url(&u));
                }
                if d.flags.protected {
                    self.g.text("أساسية", b, t(14., W::Bold, DIM).center().mid());
                } else {
                    let d = Rc::new(d);
                    self.button(b, "", "حذف", false, move |a| a.modal = Modal::Ask(crate::lang::pick(format!("تحذف إضافة {}؟", d.manifest.name), format!("Remove {}?", d.manifest.name)), d.clone()));
                }
            }
            self.unclip();
        }
    }

    // ------------------------------------------------------------ settings

    fn opt<V: PartialEq + Clone + 'static>(&mut self, y: &mut f32, label: &str, hint: &str, cur: V, opts: Vec<(&str, V)>, set: fn(&mut App, V)) {
        let w = self.g.w - self.nav();
        let a = r(30., *y, w - 260., 64.);
        self.g.fill(a, 14., C(0xffffff, 0.045));
        let mut x = a.x + 14.;
        // Options hug the left edge; first option is the rightmost one.
        let mut row = vec![];
        for (l, v) in opts.into_iter().rev() {
            let ow = self.g.measure(l, 300., t(15., W::Bold, HI)).0 + 32.;
            row.push((r(x, a.y + 14., ow, 36.), l, v));
            x += ow + 6.;
        }
        for (b, ..) in &row { let k = self.hov(*b) as u8 as f32; self.g.fill(*b, 18., C(0xffffff, 0.08 + 0.08 * k)); }
        // The choice runs from one to the other.
        if let Some(b) = row.iter().find(|o| o.2 == cur).map(|o| o.0) { let q = self.glide(label, (a.x, a.y), b); self.g.fill(q, 18., ACC); }
        for (b, l, v) in row {
            self.g.text(l, b, t(15., W::Bold, if v == cur { ONA } else { HI }).center().mid());
            self.hit(b, move |a| set(a, v.clone()));
        }
        let tw = a.right() - x - 26.;
        self.g.text(label, r(x + 8., a.y + if hint.is_empty() { 18. } else { 6. }, tw, 28.), t(17., W::Bold, HI));
        self.g.text(hint, r(x + 8., a.y + 34., tw, 22.), t(13., W::Medium, DIM).body());
        *y += 72.;
    }
    /// Places subtitles come from, one under the other; a row is dragged to where it belongs.
    fn sub_places_list(&mut self, y: &mut f32) {
        const RH: f32 = 54.;
        let items = self.sub_places();
        let n = items.len() as f32;
        let a = r(30., *y, self.g.w - self.nav() - 260., 78. + n * RH);
        self.g.fill(a, 14., C(0xffffff, 0.045));
        self.g.text("ترتيب مصادر الترجمة", r(a.x + 18., a.y + 6., a.w - 36., 28.), t(17., W::Bold, HI));
        self.g.text("اسحب اللي تفضله فوق. إذا ما عنده ترجمة بلغتك ننتقل للي تحته", r(a.x + 18., a.y + 34., a.w - 36., 22.), t(13., W::Medium, DIM).body());
        let top = a.y + 68.;
        self.sub_top = top;
        let held = self.sub_drag.clone();
        // The one in hand is drawn last, over the others.
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|i| held.as_ref().is_some_and(|h| h.0 == items[*i].0));
        for i in order {
            let (id, name) = items[i].clone();
            let place = self.anim(key(&format!("subplace{id}"), 0), i as f32);
            let mine = held.as_ref().filter(|h| h.0 == id);
            let ry = match mine { Some(h) => (self.mouse.1 - h.1).clamp(top - 6., top + (n - 1.) * RH + 6.), None => top + place * RH };
            let b = r(a.x + 12., ry, a.w - 24., RH - 6.);
            let hv = self.hov(b);
            self.g.fill(b, 12., if mine.is_some() { C(0x2c2c31, 1.) } else { C(0xffffff, if hv { 0.13 } else { 0.07 }) });
            if mine.is_some() { self.g.stroke(b, 12., ACC, 1.5); }
            let c = (b.right() - 28., b.y + b.h / 2.);
            self.g.circle(c.0, c.1, 14., if i == 0 { ACC } else { C(0xffffff, 0.12) });
            self.g.text(&(i + 1).to_string(), r(c.0 - 14., c.1 - 14., 28., 28.), t(14., W::Black, if i == 0 { ONA } else { HI }).center().mid());
            self.g.text(&name, r(b.x + 60., b.y, b.w - 114., b.h), t(16., W::Bold, HI).mid());
            self.g.icon(icons::GRIP, b.x + 30., c.1, 22., C(0xffffff, if hv || mine.is_some() { 0.9 } else { 0.35 }), false);
            self.slider(b, move |a, _, done| {
                let grab = match &a.sub_drag { Some(h) => h.1, None => { let g = a.mouse.1 - ry; a.sub_drag = Some((id.clone(), g)); g } };
                let mut ids: Vec<String> = a.sub_places().into_iter().map(|p| p.0).collect();
                let to = ((a.mouse.1 - grab - a.sub_top) / RH).round().clamp(0., ids.len() as f32 - 1.) as usize;
                if let Some(from) = ids.iter().position(|x| *x == id) && from != to { let x = ids.remove(from); ids.insert(to, x); a.cfg.sub_order = ids; }
                if done { a.sub_drag = None; a.save_cfg(); }
            });
        }
        *y += a.h + 8.;
    }
    pub fn on_off(&mut self, y: &mut f32, label: &str, hint: &str, cur: bool, set: fn(&mut App, bool)) {
        let a = r(30., *y, self.g.w - self.nav() - 260., 64.);
        self.g.fill(a, 14., C(0xffffff, 0.045));
        let b = r(a.x + 20., a.y + 18., 64., 28.);
        self.switch(label, b, cur, a);
        self.g.text(label, r(b.right() + 20., a.y + if hint.is_empty() { 18. } else { 6. }, a.right() - b.right() - 38., 28.), t(17., W::Bold, HI));
        self.g.text(hint, r(b.right() + 20., a.y + 34., a.right() - b.right() - 38., 22.), t(13., W::Medium, DIM).body());
        self.hit(a, move |a| set(a, !cur));
        *y += 72.;
    }
    fn themes(&mut self, y: &mut f32) {
        let w = self.g.w - self.nav();
        self.g.text("الثيم", r(30., *y, w - 260., 28.), t(17., W::Bold, HI));
        let tw = (w - 260. - 3. * 12.) / 4.;
        for (i, p) in THEMES.iter().enumerate() {
            let a = r(w - 230. - (i % 4 + 1) as f32 * tw - (i % 4) as f32 * 12., *y + 36. + (i / 4) as f32 * 84., tw, 74.);
            let on = self.cfg.theme == p.id && self.cfg.paint[2] == 0.;
            // Swatches show their own colours, whatever theme is active.
            let raw = |g: &Gfx, a: R, rad: f32, c: u32| { set_pal(*p); g.fill(a, rad, C(c, 1.)); };
            raw(&self.g, a, 14., 0x050506);
            raw(&self.g, r(a.x + 12., a.y + 12., a.w - 24., 24.), 7., 0x17171a);
            raw(&self.g, r(a.right() - 52., a.y + 18., 32., 12.), 6., 0xfffffe);
            raw(&self.g, r(a.x + 20., a.y + 20., 40., 8.), 4., 0x74747d);
            self.g.text(p.name, r(a.x + 12., a.y + 42., a.w - 24., 26.), t(15., W::Bold, HI));
            set_pal(self.pal());
            let h = self.hov(a);
            self.g.stroke(a, 14., C(0xffffff, if on { 1. } else if h { 0.5 } else { 0.14 }), if on { 2.5 } else { 1. });
            self.hit(a, move |a| a.turn_page(move |a| { a.cfg.theme = p.id.into(); a.cfg.paint = [0.; 3]; a.save_cfg(); crate::apply_theme(a); }));
        }
        *y += 36. + 2. * 84. + 8.;
    }
    /// A row with one button.
    fn action(&mut self, y: &mut f32, label: &str, hint: &str, icon: &'static str, button: &str, f: fn(&mut App)) {
        let b = r(30., *y, self.g.w - self.nav() - 260., 64.);
        self.g.fill(b, 14., C(0xffffff, 0.045));
        self.g.text(label, r(b.x + 200., b.y + 6., b.w - 218., 28.), t(17., W::Bold, HI));
        self.g.text(hint, r(b.x + 200., b.y + 34., b.w - 218., 22.), t(13., W::Medium, DIM).body());
        self.button(r(b.x + 14., b.y + 11., 150., 42.), icon, button, false, f);
        *y += 72.;
    }
    fn accents(&mut self, y: &mut f32) {
        let b = r(30., *y, self.g.w - self.nav() - 260., 64.);
        self.g.fill(b, 14., C(0xffffff, 0.045));
        self.g.text("لون التمييز", r(b.x + 380., b.y + 6., b.w - 398., 28.), t(17., W::Bold, HI));
        self.g.text("للأزرار وشريط التقدم. الأول لون الثيم نفسه", r(b.x + 380., b.y + 34., b.w - 398., 22.), t(13., W::Medium, DIM).body());
        const LIST: [u32; 9] = [0, 0xff7a1a, 0xe50914, 0xffc83d, 0x22c55e, 0x2dd4bf, 0x3b82f6, 0xa855f7, 0xec4899];
        let own = theme(&self.cfg.theme).acc;
        for (i, c) in LIST.into_iter().enumerate() {
            let q = r(b.x + 20. + (LIST.len() - 1 - i) as f32 * 39., b.y + 18., 28., 28.);
            let on = self.cfg.accent == c;
            self.g.circle(q.x + 14., q.y + 14., 14., raw(if c == 0 { own } else { c }));
            if on || self.hov(q) { self.g.stroke(q.grow(4.), 20., C(0xffffff, if on { 1. } else { 0.4 }), 2.); }
            self.hit(q.grow(5.), move |a| { a.cfg.accent = c; a.save_cfg(); });
        }
        *y += 72.;
    }
    fn keys(&mut self, y: &mut f32, title: &str, rows: &[(&str, &str)]) {
        let w = self.g.w - self.nav() - 260.;
        self.g.text(title, r(30., *y, w, 32.), t(20., W::Black, HI));
        *y += 40.;
        for (k, what) in rows {
            let a = r(30., *y, w, 44.);
            self.g.fill(a, 12., C(0xffffff, 0.045));
            self.g.text(what, r(a.x + 190., a.y, w - 208., a.h), t(16., W::Bold, HI).mid());
            let q = r(a.x + 8., a.y + 7., 150., 30.);
            self.g.fill(q, 9., C(0xffffff, 0.1));
            self.g.text(k, q, t(14., W::Bold, HI).center().mid());
            *y += 50.;
        }
        *y += 14.;
    }
    /// Every option back to its first value; language, key, library and addons stay.
    fn reset(&mut self) {
        self.sure = false;
        self.cfg = Cfg { lang: self.cfg.lang.clone(), arabic: self.cfg.arabic, tmdb_key: self.cfg.tmdb_key.clone(), ai_key: self.cfg.ai_key.clone(), torrents: self.cfg.torrents, sub_font: self.cfg.sub_font.clone(), mine: self.cfg.mine.clone(), ..Default::default() };
        self.server.cache_gb = self.cfg.cache_gb;
        self.server.stop();
        self.settings(|s| *s = Settings { streaming_server_url: s.streaming_server_url.clone(), interface_language: s.interface_language.clone(), ..first_settings() });
        self.mpv = None;
        self.save_cfg();
        crate::on_top(self);
        crate::apply_theme(self);
        crate::rescale(self);
        self.say("رجعت الإعدادات مثل أول");
    }
    fn count_cache(&mut self) {
        self.cache_mb = None;
        self.spawn(async move { let n = tokio::task::spawn_blocking(crate::env::cache_size).await.unwrap_or(0); Box::new(move |a: &mut App| a.cache_mb = Some(n >> 20)) as Job });
    }
    fn clear_cache(&mut self) {
        self.server.stop();
        self.cache_mb = None;
        self.spawn(async move { let _ = tokio::task::spawn_blocking(crate::env::clear_cache).await; Box::new(move |a: &mut App| { a.count_cache(); a.say("تم مسح الملفات المؤقتة"); }) as Job });
    }
    pub fn settings_page(&mut self) {
        let (w, h) = (self.g.w - self.nav(), self.g.h);
        for (n, (i, l)) in [(7, "عام"), (10, "التحديثات"), (9, "المميزات"), (0, "التشغيل"), (1, "الترجمة"), (2, "الصوت"), (3, "التصميم"), (4, "الواجهة"), (5, "التخزين"), (6, "الحساب"), (8, "الاختصارات")].into_iter().enumerate() {
            let step = ((h - 100. - self.pad()) / 11.).min(52.);
            let a = r(w - 210., 92. + n as f32 * step, 176., step - 6.);
            let on = self.set_tab == i as u8;
            if on { let q = self.glide("settabs", (0., 0.), a); self.g.fill(q, 14., C(0xffffff, 0.14)); } else if self.hov(a) { self.g.fill(a, 14., C(0xffffff, 0.06)); }
            self.g.text(l, r(a.x + 14., a.y, a.w - 28., a.h), t(17., W::Black, if on { HI } else { MUTED }).mid());
            self.hit(a, move |a| { a.set_tab = i as u8; a.sure = false; a.scroll_by("Settings", -1e9); if i == 5 { a.count_cache(); } });
        }
        let s: Settings = self.core.read().ctx.profile.settings.clone();
        let area = r(0., 80., w - 216., h - 80.);
        let off = self.scroll("Settings", area, self.set_len, false);
        self.clip(area);
        let mut y = 92. - off;
        let c = self.cfg.clone();
        match self.set_tab {
            0 => {
                self.opt(&mut y, "قبل بداية الحلقة", "أنا أختار: توقف الحلقة على أول لقطة وتطلع لك الترجمات، وما تبدأ لين تضغط ابدأ", c.ask_sub, vec![("تبدأ على طول", false), ("أنا أختار الترجمة", true)], |a, v| { a.cfg.ask_sub = v; a.save_cfg(); });
                self.opt(&mut y, "مصدر التشغيل", "أنا أختار: الضغط على الحلقة يفتح قائمة المصادر بدل ما يشغّل الأسرع", c.ask_src, vec![("الأسرع تلقائيًا", false), ("أنا أختار المصدر", true)], |a, v| { a.cfg.ask_src = v; a.save_cfg(); });
                self.on_off(&mut y, "الرجوع لنفس المصدر", "إذا شاهدت العمل من قبل، يكمل من نفس المصدر بدون ما يسألك", c.same_src, |a, v| { a.cfg.same_src = v; a.save_cfg(); });
                self.opt(&mut y, "متى تطلع مصادر الفيلم", "", c.src_first, vec![("بعد زر شاهد", false), ("مع فتح الصفحة", true)], |a, v| { a.cfg.src_first = v; a.save_cfg(); });
                self.opt(&mut y, "تجهيز الحلقة مسبقًا", "تنفتح في الخلفية قبل ما تضغط، فتبدأ فورًا. يستهلك بيانات أكثر", c.preload, vec![("مع فتح الصفحة", 2), ("مع المرور عليها", 1), ("إيقاف", 0)], |a, v| { a.cfg.preload = v; a.save_cfg(); });
                self.on_off(&mut y, "محرك التشغيل جاهز دائمًا", "يشتغل مع فتح التطبيق ويبدأ بأعمال «أكمل المشاهدة» قبل ما تضغط. يستهلك ذاكرة وبيانات أكثر", c.quick, |a, v| { a.cfg.quick = v; a.save_cfg(); });
                self.on_off(&mut y, "التعارف المسبق", "يتصل بمصادر البوسترات القريبة من الماوس قبل ما تضغط، وما ينزّل شي منها. دخول أسرع واتصالات أكثر", c.greet, |a, v| { a.cfg.greet = v; a.save_cfg(); });
                self.opt(&mut y, "اختيار المصدر", "الأسرع يبدأ بأول مصدر مناسب، والأفضل ينتظر باقي الإضافات", c.pick, vec![("الأسرع", 150), ("متوازن", 400), ("الأفضل", 2500)], |a, v| { a.cfg.pick = v; a.save_cfg(); });
                self.buffer_options(&mut y);
                let limits = vec![("HD · 720p", 720), ("Full HD · 1080p", 1080), ("4K · 2160p", 2160)];
                let by_type = || { let mut v = vec![("حسب الجودة المفضلة", 0)]; v.extend(limits.iter().copied()); v };
                self.opt(&mut y, "الجودة المفضلة", "زر شاهد يبدأ بهذي الجودة، وينزل لغيرها إذا ما توفرت أو ما اشتغلت", c.quality, limits.clone(), |a, v| { a.cfg.quality = v; a.save_cfg(); a.again_details(); });
                self.opt(&mut y, "جودة الأفلام", "", c.movie_quality, by_type(), |a, v| { a.cfg.movie_quality = v; a.save_cfg(); a.again_details(); });
                self.opt(&mut y, "جودة المسلسلات", "", c.series_quality, by_type(), |a, v| { a.cfg.series_quality = v; a.save_cfg(); a.again_details(); });
                self.opt(&mut y, "جودة الأنمي", "أعلى جودة للاختيار التلقائي للأنمي. تقدر تختار جودة أعلى يدويًا من المصادر", c.anime_quality, by_type(), |a, v| { a.cfg.anime_quality = v; a.save_cfg(); a.again_details(); });
                self.opt(&mut y, "سرعة التورنت", "الأعلى يفتح اتصالات أكثر", c.torrent, vec![("متوازن", 0), ("سريع", 1), ("الأسرع", 2)], |a, v| { a.cfg.torrent = v; a.save_cfg(); if a.pl.is_none() { a.server.stop(); } });
                self.on_off(&mut y, "الانتقال التلقائي", "يجرّب المصدر التالي إذا تعطل الأول", c.auto_fallback, |a, v| { a.cfg.auto_fallback = v; a.save_cfg(); });
                self.on_off(&mut y, "تجنّب الملفات المضغوطة زيادة", "بعضها مكتوب عليه 1080p وحجمه صغير، فتطلع فيه مربعات. نختار غيرها إذا توفر", c.no_thin, |a, v| { a.cfg.no_thin = v; a.save_cfg(); a.again_details(); });
                self.on_off(&mut y, "تنعيم تدرج الألوان", "يخفي الخطوط والمربعات الخفيفة في السماء والمشاهد الغامقة", c.smooth, |a, v| { a.cfg.smooth = v; a.save_cfg(); a.mpv = None; });
                self.on_off(&mut y, "تبديل المصدر البطيء", "إذا تأخر أو قطّع، ننتقل لأسرع منه بنفس الجودة ومن نفس اللحظة", c.swap, |a, v| { a.cfg.swap = v; a.save_cfg(); });
                self.on_off(&mut y, "الحلقة التالية تلقائيًا", "", s.binge_watching, |a, v| a.settings(|s| s.binge_watching = v));
                self.opt(&mut y, "تخطي المقدمة", "الأوقات من فصول الملف، ثم من موقعي IntroDB وTheIntroDB", c.skip, vec![("زر", 0), ("تلقائي", 1), ("إيقاف", 2)], |a, v| { a.cfg.skip = v; a.save_cfg(); });
                self.on_off(&mut y, "زر تقديم 85 ثانية", "يطلع أول الحلقة إذا ما عرفنا وقت المقدمة، ويختفي بعد ما تضغطه", c.jump, |a, v| { a.cfg.jump = v; a.save_cfg(); });
                self.opt(&mut y, "زر الحلقة التالية", "يطلع مع شارة النهاية، وإذا ما عرفنا وقتها يطلع قبل النهاية بـ", s.next_video_notification_duration, vec![("إيقاف", 0), ("15 ث", 15000), ("35 ث", 35000), ("60 ث", 60000)], |a, v| a.settings(|s| s.next_video_notification_duration = v));
                self.opt(&mut y, "السرعة الافتراضية", "", c.speed, vec![("1×", 1.), ("1.25×", 1.25), ("1.5×", 1.5), ("2×", 2.)], |a, v| { a.cfg.speed = v; a.save_cfg(); });
                self.opt(&mut y, "مقاس الصورة", "", c.fit, vec![("ملاءمة", 0), ("ملء الشاشة", 1), ("تمديد", 2)], |a, v| { a.cfg.fit = v; a.save_cfg(); });
                self.on_off(&mut y, "ملء الشاشة عند التشغيل", "", c.auto_full, |a, v| { a.cfg.auto_full = v; a.save_cfg(); });
                self.opt(&mut y, "إخفاء الأزرار بعد", "", c.hide, vec![("2 ث", 2), ("3 ث", 3), ("5 ث", 5), ("10 ث", 10)], |a, v| { a.cfg.hide = v; a.save_cfg(); });
                self.on_off(&mut y, "عجلة الماوس تغيّر الصوت", "", c.wheel_vol, |a, v| { a.cfg.wheel_vol = v; a.save_cfg(); });
                self.on_off(&mut y, "عرض الساعة في المشغل", "", s.show_clock_in_player, |a, v| a.settings(|s| s.show_clock_in_player = v));
                self.opt(&mut y, "جودة العرض", "العالية تكبّر الصورة بدقة أكثر وتشغّل كرت الشاشة أكثر", c.fine, vec![("عادية", false), ("عالية", true)], |a, v| { a.cfg.fine = v; a.save_cfg(); a.mpv = None; });
                self.on_off(&mut y, "تسريع العتاد", "يستخدم كرت الشاشة لفك الفيديو", s.hardware_decoding, |a, v| { a.settings(|s| s.hardware_decoding = v); a.mpv = None; });
                self.opt(&mut y, "مدة التقديم بالأسهم", "", s.seek_time_duration, vec![("5 ث", 5000), ("10 ث", 10000), ("15 ث", 15000), ("30 ث", 30000)], |a, v| a.settings(|s| s.seek_time_duration = v));
                self.opt(&mut y, "مدة التقديم مع Shift", "", s.seek_short_time_duration, vec![("1 ث", 1000), ("3 ث", 3000), ("5 ث", 5000)], |a, v| a.settings(|s| s.seek_short_time_duration = v));
            }
            1 => {
                let l = |x: &str| Some(x.to_string());
                self.on_off(&mut y, "تشغيل الترجمة تلقائيًا", "", s.subtitles_auto_select, |a, v| a.settings(|s| s.subtitles_auto_select = v));
                self.opt(&mut y, "لغة الترجمة", "", s.subtitles_language.clone(), vec![("العربية", l("ara")), ("الإنجليزية", l("eng")), ("بدون", None)], |a, v| a.settings(|s| s.subtitles_language = v));
                self.opt(&mut y, "اللغة الاحتياطية", "إذا ما توفرت لغتك", s.secondary_subtitles_language.clone(), vec![("الإنجليزية", l("eng")), ("العربية", l("ara")), ("بدون", None)], |a, v| a.settings(|s| s.secondary_subtitles_language = v));
                self.sub_places_list(&mut y);
                self.opt(&mut y, "ترجمة المدمجة للعربي بالذكاء الاصطناعي", "إذا الملف فيه ترجمة إنجليزية مدمجة تتحول عربي بنفس توقيتها. النص يترجم عن طريق ترجمة قوقل", c.ai_sub, vec![("حسب الترتيب", 2), ("من القائمة", 1), ("إيقاف", 0)], |a, v| { a.cfg.ai_sub = v; a.save_cfg(); });
                if c.ai_sub > 0 {
                    let b = r(30., y, w - 260., 122.);
                    self.g.fill(b, 14., C(0xffffff, 0.045));
                    self.g.text("ترجمة تفهم سياق الحوار", r(b.x + 18., b.y + 8., b.w - 36., 26.), t(17., W::Bold, HI));
                    self.g.text("تحتاج مفتاح Gemini مجاني من قوقل. بدونه تبقى الترجمة حرفية. نص الترجمة يُرسل لقوقل، وفي الخطة المجانية ممكن تستخدمه لتحسين خدماتها", r(b.x + 18., b.y + 34., b.w - 36., 22.), t(13., W::Medium, DIM).body());
                    self.field(Field::AiKey, r(b.x + 280., b.y + 66., b.w - 298., 44.), "الصق المفتاح هنا", icons::LINK);
                    self.button(r(b.x + 172., b.y + 66., 98., 44.), "", "حفظ", true, |a| a.save_ai_key());
                    self.button(r(b.x + 14., b.y + 66., 150., 44.), "", "خذ مفتاح مجاني", false, |_| crate::open_url("https://aistudio.google.com/apikey"));
                    y += 130.;
                }
                self.on_off(&mut y, "ضبط التوقيت تلقائيًا", "إذا الملف فيه ترجمة مدمجة بأي لغة، نمشّي ترجمتك على توقيتها", c.auto_sync, |a, v| { a.cfg.auto_sync = v; a.save_cfg(); });
                self.opt(&mut y, "متى تطلع الترجمة", "لكل الأعمال. وأثناء المشاهدة: Z أبكر وX أأخر", c.sub_shift, vec![("أبكر", -0.3), ("أبكر شوي", -0.15), ("على وقتها", 0.), ("أأخر شوي", 0.15), ("أأخر", 0.3)], |a, v| { a.cfg.sub_shift = v; a.save_cfg(); });
                self.on_off(&mut y, "إخفاء وصف الأصوات", "يشيل مثل [موسيقى] و(يضحك) من الترجمة", c.no_sdh, |a, v| { a.cfg.no_sdh = v; a.save_cfg(); });
                self.on_off(&mut y, "تنسيق الترجمة الأصلي", "يحافظ على ألوان وخطوط ترجمات ASS", s.ass_subtitles_styling, |a, v| { a.settings(|s| s.ass_subtitles_styling = v); a.mpv = None; });
                // Live sample over a picture-like backdrop.
                let b = r(30., y + 4., w - 260., 220.);
                self.g.fill(b, 16., raw(0x2b3640));
                self.g.circle(b.x + b.w * 0.24, b.y + 70., 34., raw(0xe8d9b0));
                self.g.fill(r(b.x, b.y + 140., b.w, 80.), 0., raw(0x5b6b4c));
                self.clip(b);
                // Same proportions as a 1080p screen, enlarged to stay readable.
                self.draw_cue(crate::lang::tl("هذا شكل الترجمة عندك\nThank you"), r(b.x, b.bottom() - 430., b.w, 430.), 0.);
                self.unclip();
                y += 236.;
                y += self.style_rows(30., y, w - 260.) + 10.;
            }
            2 => {
                let l = |x: &str| Some(x.to_string());
                self.opt(&mut y, "اللغة المفضلة", "يدخلك على مصدر فيه هذي اللغة ويشغل الصوت عليها. الأصلية: لغة العمل نفسه", s.audio_language.clone(), vec![("الأصلية", None), ("العربية", l("ara")), ("الإنجليزية", l("eng")), ("اليابانية", l("jpn"))], |a, v| { a.settings(|s| s.audio_language = v); a.mpv = None; });
                self.on_off(&mut y, "المصدر حسب اللغة", "المصادر اللي فيها لغتك المفضلة قبل غيرها، وبنفس الجودة اللي اخترتها", c.src_lang, |a, v| { a.cfg.src_lang = v; a.save_cfg(); });
                self.opt(&mut y, "أقصى مستوى للصوت", "", c.vol_max, vec![("100%", 100), ("150%", 150), ("200%", 200)], |a, v| { a.cfg.vol_max = v; a.cfg.volume = a.cfg.volume.min(v as f64); a.save_cfg(); a.mpv = None; });
                self.on_off(&mut y, "توحيد مستوى الصوت", "يرفع الكلام الهادي ويخفض الأصوات العالية، مناسب لليل", c.even, |a, v| { a.cfg.even = v; a.save_cfg(); a.mpv = None; });
                self.on_off(&mut y, "صوت محيطي", "للسماعات 5.1 و7.1", s.surround_sound, |a, v| { a.settings(|s| s.surround_sound = v); a.mpv = None; });
                self.on_off(&mut y, "تمرير الصوت الخام", "لأجهزة الاستقبال اللي تدعم Dolby وDTS", s.audio_passthrough, |a, v| { a.settings(|s| s.audio_passthrough = v); a.mpv = None; });
            }
            3 => {
                let k = c.look;
                self.action(&mut y, "محرر الواجهة", "يفتح فوق الرئيسية، وكل تعديل تشوفه بنفس اللحظة", icons::PEN, "افتحه", |a| a.open_studio());
                self.designs(&mut y);
                self.opt(&mut y, "مكان القائمة", "", k.nav, vec![("جانبية", 0), ("جانبية نحيفة", 1), ("فوق", 2), ("عائمة تحت", 3)], |a, v| { a.cfg.look.nav = v; a.save_cfg(); });
                self.opt(&mut y, "العرض الكبير في الرئيسية", "", k.hero, vec![("عادي", 0), ("كامل الشاشة", 1), ("داخل إطار", 2), ("بدون", 3)], |a, v| { a.cfg.look.hero = v; a.save_cfg(); });
                self.opt(&mut y, "شكل البطاقات", "", k.wide, vec![("بوستر طولي", false), ("صورة عريضة", true)], |a, v| { a.cfg.look.wide = v; a.save_cfg(); });
                self.opt(&mut y, "الحواف", "", k.corners, vec![("حادة", 0), ("ناعمة", 1), ("دائرية", 2), ("دائرية أكثر", 3)], |a, v| { a.cfg.look.corners = v; a.cfg.look.round = 0.; a.save_cfg(); });
                self.opt(&mut y, "كلام العرض الكبير", "", k.mid, vec![("على الجنب", false), ("في النص", true)], |a, v| { a.cfg.look.mid = v; a.save_cfg(); });
                self.opt(&mut y, "المسافة بين البطاقات", "", k.air, vec![("متقاربة", 1), ("متوسطة", 0), ("واسعة", 2)], |a, v| { a.cfg.look.air = v; a.cfg.look.space = 0.; a.save_cfg(); });
                self.opt(&mut y, "أزرار المشغل", "", k.float, vec![("على عرض الشاشة", false), ("لوحة عائمة", true)], |a, v| { a.cfg.look.float = v; a.save_cfg(); });
                self.on_off(&mut y, "أرقام العشرة الأوائل", "أول صف في الرئيسية يطلع بأرقام كبيرة", k.rank, |a, v| { a.cfg.look.rank = v; a.save_cfg(); });
                self.opt(&mut y, "الألوان تتبع الصورة", "خلفية التطبيق تاخذ لون العمل اللي قدامك", k.ambient, vec![("قوي", 2), ("خفيف", 1), ("إيقاف", 0)], |a, v| { a.cfg.look.ambient = v; a.save_cfg(); });
                self.opt(&mut y, "البطاقة تحت المؤشر", "", k.hover, vec![("ترتفع وتلمع", 1), ("تكبر", 0), ("ثابتة", 2)], |a, v| { a.cfg.look.hover = v; a.save_cfg(); });
                self.on_off(&mut y, "صور مصغرة للعرض الكبير", "", k.thumbs, |a, v| { a.cfg.look.thumbs = v; a.save_cfg(); });
                self.on_off(&mut y, "العرض الكبير يدخل بحركة", "", k.settle, |a, v| { a.cfg.look.settle = v; a.save_cfg(); });
                self.on_off(&mut y, "زر المحرر في الرئيسية", "", c.pen, |a, v| { a.cfg.pen = v; a.save_cfg(); });
                self.opt(&mut y, "الزجاج السائل", "القوائم واللوحات تصير زجاج يكسر الصورة اللي وراه عند الحواف", c.glass, vec![("شفاف", 1), ("ضبابي", 2), ("إيقاف", 0)], |a, v| { a.cfg.glass = v; a.save_cfg(); });
                self.on_off(&mut y, "إضاءة خلف الصفحات", "ضوء خفيف من فوق بلون التمييز", k.glow, |a, v| { a.cfg.look.glow = v; a.save_cfg(); });
            }
            4 => {
                self.themes(&mut y);
                self.accents(&mut y);
                self.opt(&mut y, "حجم البوسترات", "", c.poster, vec![("صغير", 82), ("وسط", 100), ("كبير", 125)], |a, v| { a.cfg.poster = v; a.save_cfg(); });
                self.on_off(&mut y, "أسماء تحت البطاقات", "", c.titles, |a, v| { a.cfg.titles = v; a.save_cfg(); });
                self.on_off(&mut y, "حركة الواجهة", "", c.motion, |a, v| { a.cfg.motion = v; a.save_cfg(); });
                self.on_off(&mut y, "موجة الانتقال", "موجة لون تمر على الشاشة لما تضغط شاهد أو تغيّر الثيم أو اللغة", c.sweep, |a, v| { a.cfg.sweep = v; a.save_cfg(); });
                self.on_off(&mut y, "لمسات الضوء", "حواف تضيء صوب الماوس، ولمعة على الأزرار والصور اللي تتحمل", c.gleam, |a, v| { a.cfg.gleam = v; a.save_cfg(); });
                self.opt(&mut y, "حجم الواجهة", "", c.scale, vec![("90%", 90), ("100%", 100), ("115%", 115), ("130%", 130)], |a, v| { a.cfg.scale = v; a.save_cfg(); crate::rescale(a); });
                self.on_off(&mut y, "إخفاء الحرق", "يخفي صور ووصف الحلقات اللي ما شفتها", s.hide_spoilers, |a, v| a.settings(|s| s.hide_spoilers = v));
                // Custom Arabic & English UI fonts
                let ar_name = self.g.ar_font_name().unwrap_or_else(|| crate::lang::tl("الافتراضي").to_string());
                let en_name = self.g.en_font_name().unwrap_or_else(|| crate::lang::tl("الافتراضي").to_string());
                for (is_ar, title, cur_name, has_own) in [
                    (true, "الخط العربي للواجهة", ar_name, !c.ui_font_ar.is_empty()),
                    (false, "الخط الإنجليزي للواجهة", en_name, !c.ui_font_en.is_empty()),
                ] {
                    let b = r(30., y, w - 260., 64.);
                    self.g.fill(b, 14., C(0xffffff, 0.045));
                    self.g.text(title, r(b.x + 260., b.y + 6., b.w - 278., 28.), t(17., W::Bold, HI));
                    self.g.text(&cur_name, r(b.x + 260., b.y + 34., b.w - 278., 22.), t(13., W::Medium, DIM).body().verbatim());
                    self.button(r(b.x + 14., b.y + 11., 120., 42.), "", "اختر خطًا", false, move |a| a.pick_ui_font(is_ar));
                    if has_own {
                        self.button(r(b.x + 142., b.y + 11., 98., 42.), "", "افتراضي", false, move |a| a.drop_ui_font(is_ar));
                    }
                    y += 72.;
                }
                // Custom CSS
                self.on_off(&mut y, "تخصيص الواجهة بـ CSS", "عدّل الألوان والحواف من ملف custom.css وتُطبّق التغييرات تلقائيًا", c.css_on, |a, v| {
                    a.cfg.css_on = v;
                    a.save_cfg();
                    a.css = if v { crate::css::load() } else { Default::default() };
                    a.dirty = true;
                });
                if c.css_on {
                    let b = r(30., y, w - 260., 64.);
                    self.g.fill(b, 14., C(0xffffff, 0.045));
                    self.g.text("ملف CSS المخصص", r(b.x + 360., b.y + 6., b.w - 378., 28.), t(17., W::Bold, HI));
                    self.g.text("data/custom.css", r(b.x + 360., b.y + 34., b.w - 378., 22.), t(13., W::Medium, DIM).body().verbatim());
                    self.button(r(b.x + 14., b.y + 11., 116., 42.), icons::PEN, "تعديل CSS", true, |a| a.open_css());
                    self.button(r(b.x + 138., b.y + 11., 112., 42.), icons::REFRESH, "تحديث", false, |a| a.reload_css());
                    self.button(r(b.x + 258., b.y + 11., 86., 42.), icons::TRASH, "مسح", false, |a| a.clear_css());
                    y += 72.;
                }
                // TMDB & MDBList API keys
                let tb = r(30., y, w - 260., 114.);
                self.g.fill(tb, 14., C(0xffffff, 0.045));
                self.g.text("مفتاح TMDB", r(tb.x + 18., tb.y + 8., tb.w - 36., 26.), t(17., W::Bold, HI));
                self.g.text("اختياري: يسرّع بيانات الأفلام العربية ومسيرة الممثلين مباشرة من TMDB", r(tb.x + 18., tb.y + 34., tb.w - 36., 22.), t(13., W::Medium, DIM).body());
                self.field(Field::TmdbKey, r(tb.x + 280., tb.y + 60., tb.w - 298., 42.), "الصق مفتاح TMDB هنا", icons::LINK);
                self.button(r(tb.x + 172., tb.y + 60., 98., 42.), "", "حفظ", true, |a| a.save_tmdb());
                self.button(r(tb.x + 14., tb.y + 60., 150., 42.), "", "خذ مفتاح مجاني", false, |_| crate::open_url("https://www.themoviedb.org/settings/api"));
                y += 122.;

                let mb = r(30., y, w - 260., 114.);
                self.g.fill(mb, 14., C(0xffffff, 0.045));
                self.g.text("مفتاح MDBList", r(mb.x + 18., mb.y + 8., mb.w - 36., 26.), t(17., W::Bold, HI));
                self.g.text("يعرض تقييمات IMDb وRotten Tomatoes وMetacritic وLetterboxd داخل صفحة العمل", r(mb.x + 18., mb.y + 34., mb.w - 36., 22.), t(13., W::Medium, DIM).body());
                self.field(Field::MdblistKey, r(mb.x + 280., mb.y + 60., mb.w - 298., 42.), "الصق مفتاح MDBList هنا", icons::LINK);
                self.button(r(mb.x + 172., mb.y + 60., 98., 42.), "", "حفظ", true, |a| a.save_mdblist());
                self.button(r(mb.x + 14., mb.y + 60., 150., 42.), "", "خذ مفتاح مجاني", false, |_| crate::open_url("https://mdblist.com/preferences/"));
                y += 122.;
            }
            5 => {
                self.opt(&mut y, "مساحة التورنت على القرص", "تُمسح الأقدم تلقائيًا. الأكبر يخلي إعادة المشاهدة أسرع", c.cache_gb, vec![("1 ق.ب", 1), ("2 ق.ب", 2), ("5 ق.ب", 5), ("10 ق.ب", 10), ("20 ق.ب", 20)], |a, v| { a.cfg.cache_gb = v; a.server.cache_gb = v; a.save_cfg(); a.server.stop(); });
                let b = r(30., y, w - 260., 64.);
                self.g.fill(b, 14., C(0xffffff, 0.045));
                self.g.text("الملفات المؤقتة", r(b.x + 200., b.y + 6., b.w - 218., 28.), t(17., W::Bold, HI));
                let size = self.cache_mb.map(|m| crate::lang::pick(format!("الصور والبيانات والتورنت: {m} م.ب"), format!("Pictures, data and torrents: {m} MB"))).unwrap_or("نحسب الحجم".into());
                self.g.text(&size, r(b.x + 200., b.y + 34., b.w - 218., 22.), t(13., W::Medium, DIM).body());
                self.button(r(b.x + 14., b.y + 11., 120., 42.), icons::TRASH, "مسح", false, |a| a.clear_cache());
                y += 72.;
                self.action(&mut y, "مجلد البيانات", "إعداداتك ومكتبتك والملفات المؤقتة", "", "افتح", |_| crate::open_folder(&crate::env::DATA));
            }
            9 => {
                self.on_off(&mut y, "نتابع سوا", "زر فوق يفتح غرفة بكود، وتتابع مع أخوياك نفس الفلم أو الحلقة بنفس الثانية", c.party, |a, v| { a.cfg.party = v; a.save_cfg(); });
                if c.party { self.on_off(&mut y, "نفس مصدر اللي شغّل", "تكونون على نفس النسخة، وهذا أدق للتزامن. طفّها ويختار التطبيق أنسب مصدر لك", c.party_same, |a, v| { a.cfg.party_same = v; a.save_cfg(); }); }
                if c.party { self.on_off(&mut y, "رسائل الغرفة فوق الفلم", "تطلع ثواني وتختفي", c.party_pop, |a, v| { a.cfg.party_pop = v; a.save_cfg(); }); }
                self.on_off(&mut y, "نشاط ديسكورد", "يعرض في حسابك بديسكورد الفلم أو الحلقة اللي تتابعها الآن", c.discord, |a, v| { a.cfg.discord = v; a.save_cfg(); if !v { a.discord.clear(); a.discord_last = None; } });
                self.on_off(&mut y, "المصادر الأسرع أولًا", "من الأسرع للأبطأ: الجاهز بسرعته المقاسة، وبعده الأكثر مشاركين. طفّها ويصير الترتيب حسب الجودة", c.by_speed, |a, v| { a.cfg.by_speed = v; a.sorted = None; a.save_cfg(); });
                self.on_off(&mut y, "ترتيب معلومات المصادر", "الجودة والمشاركين والحجم والصوت واللغات بأيقونات، بدل نص الإضافة", c.src_tidy, |a, v| { a.cfg.src_tidy = v; a.save_cfg(); });
                self.on_off(&mut y, "فاجئني", "زر في صفحة استكشف يفتح لك عمل عشوائي", c.lucky, |a, v| { a.cfg.lucky = v; a.save_cfg(); });
                self.on_off(&mut y, "المنصات", "صف نتفليكس وديزني وغيرها في الرئيسية", c.services, |a, v| { a.cfg.services = v; a.save_cfg(); });
                self.on_off(&mut y, "سلاسل الأفلام", "صف في الرئيسية يجمع أفلام كل سلسلة في صفحة", c.sets, |a, v| { a.cfg.sets = v; a.save_cfg(); });
                self.on_off(&mut y, "صفوف الأنمي", "صف أنمي وصف أفلام أنمي في الرئيسية", c.anime, |a, v| { a.cfg.anime = v; a.save_cfg(); });
                self.on_off(&mut y, "باقي السلسلة", "أجزاء السلسلة الثانية في صفحة الفيلم", c.set_row, |a, v| { a.cfg.set_row = v; a.extra = Default::default(); a.save_cfg(); });
                self.on_off(&mut y, "صور طاقم العمل", "اضغط على الممثل تنفتح أعماله", c.cast, |a, v| { a.cfg.cast = v; a.extra = Default::default(); a.save_cfg(); });
                self.on_off(&mut y, "أعمال مشابهة", "من موقع JustWatch", c.similar, |a, v| { a.cfg.similar = v; a.extra = Default::default(); a.save_cfg(); });
                self.on_off(&mut y, "المشاهدة على", "المنصات اللي فيها العمل، من موقع JustWatch", c.offers, |a, v| { a.cfg.offers = v; a.extra = Default::default(); a.save_cfg(); });
                self.opt(&mut y, "دولتك", "لقائمة المشاهدة على", c.country.clone(), vec![("السعودية", "SA".to_string()), ("الإمارات", "AE".to_string()), ("الكويت", "KW".to_string()), ("قطر", "QA".to_string()), ("مصر", "EG".to_string()), ("أمريكا", "US".to_string())], |a, v| { a.cfg.country = v; a.extra = Default::default(); a.save_cfg(); });
                self.opt(&mut y, "زر التشغيل على البوستر", "بدونه، الضغط على البوستر يفتح التفاصيل دايمًا", c.card_play, vec![("ظاهر", true), ("مخفي", false)], |a, v| { a.cfg.card_play = v; a.save_cfg(); });
            }
            7 => {
                // Each language in its own letters.
                self.opt(&mut y, "لغة الواجهة", "", c.lang.clone(), vec![("\u{200f}العربية", "ar".to_string()), ("English", "en".to_string())], |a, v| a.turn_page(move |a| a.set_lang(&v))); // ar
                self.on_off(&mut y, "المحتوى بالعربي", "أسماء وأوصاف وبوسترات عربية من TMDB", c.arabic, |a, v| { a.set_arabic(v); });
                self.opt(&mut y, "صفحة البداية", "", c.start, vec![("الرئيسية", 0), ("استكشف", 1), ("مكتبتي", 2)], |a, v| { a.cfg.start = v; a.save_cfg(); });
                self.opt(&mut y, "النافذة عند الفتح", "", c.open, vec![("عادي", 0), ("مكبّرة", 1), ("كامل الشاشة", 2)], |a, v| { a.cfg.open = v; a.save_cfg(); });
                self.on_off(&mut y, "فوق النوافذ دائمًا", "", c.on_top, |a, v| { a.cfg.on_top = v; a.save_cfg(); crate::on_top(a); });
                self.on_off(&mut y, "إيقاف مؤقت عند التصغير", "", s.pause_on_minimize, |a, v| a.settings(|s| s.pause_on_minimize = v));
                self.on_off(&mut y, "زر Esc يخرج من ملء الشاشة", "", s.esc_exit_fullscreen, |a, v| a.settings(|s| s.esc_exit_fullscreen = v));
                let sure = self.sure;
                self.action(&mut y, "رجّع كل الإعدادات", "ترجع الخيارات مثل أول مرة. مكتبتك وإضافاتك ما تتأثر", "", if sure { "اضغط للتأكيد" } else { "رجّعها" }, |a| if a.sure { a.reset() } else { a.sure = true });
            }
            10 => self.updates_tab(&mut y),
            8 => {
                let left = crate::lang::pick("→  ←", "←  →");
                let play: [(&str, &str); 14] = [("C", "دردشة الغرفة"), ("مسافة", "إيقاف مؤقت وتشغيل"), (left, "تقديم وترجيع"), ("Shift + → ←", "تقديم وترجيع قصير"), ("↑  ↓", "رفع وخفض الصوت"), ("M", "كتم الصوت"), ("S", "قائمة الترجمة"), ("E", "قائمة الحلقات"), ("G", "مزامنة الترجمة"), ("Z  X", "الترجمة أبكر أو أأخر شوي"), ("A", "قائمة الصوت"), ("[  ]", "تبطيء وتسريع"), ("Enter", "تخطي المقدمة أو الحلقة التالية"), ("Esc", "خروج من المشغل")];
                let page: [(&str, &str); 4] = [("F11", "ملء الشاشة أو الخروج منه"), ("Ctrl + F", "بحث"), ("Ctrl + 1…6", "التنقل بين الصفحات"), ("Shift + ↕", "تمرير الصفوف بالعرض")];
                self.keys(&mut y, "في المشغل", &play);
                self.keys(&mut y, "في الصفحات", &page);
            }
            _ => {
                // Local Profile: Avatar + Display Name + Appear Offline
                let pb = r(30., y, w - 260., 136.);
                self.g.fill(pb, 16., C(0xffffff, 0.045));
                let my_name = self.profile_name();
                let portrait = r(pb.right() - 88., pb.y + 18., 68., 68.);
                if self.hov(portrait) { self.g.circle(portrait.x + 34., portrait.y + 34., 37., ACC); }
                crate::friends::draw_avatar(&self.g, &mut self.img, portrait, c.avatar, &c.avatar_url, &my_name, Some(!c.appear_offline), true);
                self.hit(portrait, move |a| a.open_avatars((portrait.x + 34., portrait.y + 34.)));
                self.g.text(&my_name, r(pb.x + 180., pb.y + 16., pb.w - 282., 30.), t(21., W::Black, HI).verbatim());
                let st_txt = if c.appear_offline { "غير متصل (مخفي)" } else { "متصل الآن" };
                self.g.text(st_txt, r(pb.x + 180., pb.y + 46., pb.w - 282., 22.), t(13.5, W::Bold, if c.appear_offline { DIM } else { raw(0x4ade80) }));
                self.field(Field::ProfileName, r(pb.x + 124., pb.y + 74., pb.w - 226., 40.), "اسمك الظاهر للأصدقاء", icons::USER);
                self.button(r(pb.x + 18., pb.y + 74., 96., 40.), "", "حفظ", true, |a| a.save_profile_name());
                y += 146.;

                self.on_off(&mut y, "الظهور دون اتصال", "تظهر للأصدقاء غير متصل ولا يظهر لهم ما تشاهده", c.appear_offline, |a, v| {
                    a.cfg.appear_offline = v;
                    a.save_cfg();
                    if v {
                        let n = a.profile_name();
                        let av = a.cfg.avatar;
                        a.friends.go_offline(&n, av, &a.cfg.avatar_url);
                    }
                });

                // Friend Code + Add Friend + Friends List
                let fcount = self.friends.list.len();
                let fb = r(30., y, w - 260., 134.);
                self.g.fill(fb, 16., C(0xffffff, 0.045));
                self.g.text("الأصدقاء", r(fb.x + 220., fb.y + 12., fb.w - 238., 28.), t(19., W::Black, HI));
                let code_lbl = crate::lang::pick(format!("كودك: {}", c.friend_code), format!("Your code: {}", c.friend_code));
                self.g.text(&code_lbl, r(fb.x + 220., fb.y + 42., fb.w - 238., 24.), t(14., W::Bold, MUTED).verbatim());
                let my_code = c.friend_code.clone();
                self.button(r(fb.x + 18., fb.y + 16., 140., 38.), icons::LINK, "نسخ الكود", false, move |a| {
                    if crate::copy_text(&my_code) { a.say("تم نسخ كودك"); }
                });
                self.field(Field::FriendCode, r(fb.x + 158., fb.y + 78., fb.w - 176., 42.), "كود الصديق (RST-...)", icons::LINK);
                self.button(r(fb.x + 18., fb.y + 78., 130., 42.), icons::PLUS, "إرسال طلب", true, |a| a.add_friend());
                y += 144.;

                // Incoming Friend Requests (Accept / Decline)
                if !self.friends.requests.is_empty() {
                    self.g.text("طلبات الصداقة", r(36., y, w - 272., 26.), t(16., W::Black, ACC));
                    y += 30.;
                    let reqs = self.friends.requests.clone();
                    for req in reqs {
                        let row = r(30., y, w - 260., 64.);
                        self.g.fill(row, 14., C(0xffffff, 0.065));
                        crate::friends::draw_avatar(&self.g, &mut self.img, r(row.right() - 56., row.y + 12., 40., 40.), req.avatar, &req.avatar_url, &req.name, Some(true), false);
                        self.g.text(&req.name, r(row.x + 200., row.y + 8., row.w - 270., 26.), t(16., W::Bold, HI).verbatim());
                        self.g.text(&req.code, r(row.x + 200., row.y + 34., row.w - 270., 22.), t(13., W::Medium, MUTED).body().verbatim());
                        let rc1 = req.code.clone();
                        let rc2 = req.code.clone();
                        self.button(r(row.x + 100., row.y + 13., 88., 38.), "", "قبول", true, move |a| {
                            let (mc, mn, ma, tx) = (a.cfg.friend_code.clone(), a.profile_name(), a.cfg.avatar, a.tx.clone());
                            a.friends.accept_request(&tx, &rc1, &mc, &mn, ma, &a.cfg.avatar_url);
                            a.say("تمت إضافة الصديق");
                        });
                        self.button(r(row.x + 14., row.y + 13., 78., 38.), "", "رفض", false, move |a| {
                            let (mc, tx) = (a.cfg.friend_code.clone(), a.tx.clone());
                            a.friends.decline_request(&tx, &rc2, &mc);
                        });
                        y += 72.;
                    }
                }

                // Pending Outgoing Requests
                if !self.friends.pending_out.is_empty() {
                    let pend = self.friends.pending_out.clone();
                    for pcode in pend {
                        let row = r(30., y, w - 260., 54.);
                        self.g.fill(row, 14., C(0xffffff, 0.035));
                        self.g.text(&pcode, r(row.x + 190., row.y + 15., row.w - 210., 24.), t(15., W::Bold, MUTED).verbatim());
                        self.g.text("بانتظار القبول", r(row.x + 62., row.y + 15., 124., 24.), t(13., W::Bold, DIM).left());
                        let pc = pcode.clone();
                        self.button(r(row.x + 14., row.y + 9., 36., 36.), icons::TRASH, "", false, move |a| { a.friends.remove(&pc); });
                        y += 62.;
                    }
                }

                if fcount > 0 {
                    let flist = self.friends.list.clone();
                    for f in flist {
                        let live = self.friends.live.get(&f.code).cloned().unwrap_or_default();
                        let row = r(30., y, w - 260., 64.);
                        self.g.fill(row, 14., C(0xffffff, 0.045));
                        let show_name = if !live.name.is_empty() { live.name.clone() } else { f.name.clone() };
                        let show_av = if live.seen.is_some() { live.avatar } else { f.avatar };
                        let url = if live.seen.is_some() { &live.avatar_url } else { &f.avatar_url };
                        crate::friends::draw_avatar(&self.g, &mut self.img, r(row.right() - 56., row.y + 12., 40., 40.), show_av, url, &show_name, Some(live.online), false);
                        self.g.text(&show_name, r(row.x + 70., row.y + 8., row.w - 140., 26.), t(16., W::Bold, HI).verbatim());
                        let sub = if live.online && !live.watching.is_empty() {
                            crate::lang::pick(format!("متصل · يشاهد {}", live.watching), format!("Online · Watching {}", live.watching))
                        } else if live.online {
                            crate::lang::tl("متصل الآن").to_string()
                        } else {
                            crate::lang::pick(format!("غير متصل · {}", f.code), format!("Offline · {}", f.code))
                        };
                        self.g.text(&sub, r(row.x + 70., row.y + 34., row.w - 140., 22.), t(13., W::Medium, if live.online { raw(0x4ade80) } else { DIM }).body().verbatim());
                        let fcode = f.code.clone();
                        self.button(r(row.x + 14., row.y + 13., 38., 38.), icons::TRASH, "", false, move |a| { a.friends.remove(&fcode); a.say("تم حذف الصديق"); });
                        y += 72.;
                    }
                }

                // Stremio Account Sync
                let user = self.core.read().ctx.profile.auth.as_ref().map(|a| a.user.email.clone());
                let b = r(30., y, w - 260., 90.);
                self.g.fill(b, 16., C(0xffffff, 0.045));
                self.g.text(user.as_deref().unwrap_or("حساب ستريميو"), r(b.x + 200., b.y + 14., b.w - 220., 32.), t(20., W::Black, HI));
                self.g.text(if user.is_some() { "مكتبتك وإضافاتك متزامنة مع حساب ستريميو" } else { "سجّل دخولك بحساب ستريميو لتجي مكتبتك وإضافاتك" }, r(b.x + 200., b.y + 48., b.w - 220., 26.), t(14., W::Medium, MUTED).body());
                if user.is_some() { self.button(r(b.x + 20., b.y + 23., 150., 44.), "", "تسجيل الخروج", false, |a| a.sign_out()); }
                else { self.button(r(b.x + 20., b.y + 23., 150., 44.), "", "تسجيل الدخول", true, |a| a.account()); }
                y += 100.;
                self.on_off(&mut y, "زر Install في مواقع الإضافات", "إذا ضغطت Install في موقع إضافات ستريميو، تنفتح الإضافة هنا بدل ستريميو", c.links, |a, v| { a.cfg.links = v; a.save_cfg(); crate::links::apply(v); });
            }
        }
        self.set_len = y + off - 92. + 40. + self.pad();
        self.unclip();
    }

    // ------------------------------------------------------------ dialogs

    fn buffer_options(&mut self, y: &mut f32) {
        let width = self.g.w - self.nav() - 260.;
        let area = r(30., *y, width, 112.);
        self.g.fill(area, 14., C(0xffffff, 0.045));
        self.g.text("التخزين أثناء التشغيل", r(area.x + 18., area.y + 9., area.w - 36., 28.), t(17., W::Bold, HI));
        self.g.text("الأكبر يتحمل النت المتقطع ويستهلك ذاكرة أكثر", r(area.x + 18., area.y + 36., area.w - 36., 22.), t(13., W::Medium, DIM).body());
        let choices = [("40 MB", 40), ("80 MB", 80), ("250 MB", 250), ("500 MB", 500), ("750 MB", 750), ("1 GB", 1024)];
        let cw = ((area.w - 42.) / 6.).max(1.);
        for (i, (label, value)) in choices.into_iter().enumerate() {
            self.button(r(area.right() - 18. - (i + 1) as f32 * cw, area.y + 66., cw - 5., 34.), "", label, self.cfg.buffer == value, move |a| {
                a.cfg.buffer = value;
                if let Some(m) = &a.mpv { m.set("demuxer-max-bytes", &format!("{value}MiB")); }
                a.save_cfg();
            });
        }
        *y += 120.;
    }

    /// The picture that the account window comes out of stays in front of it.
    pub fn own_picture(&mut self) {
        let (a, name) = (self.popup.from, self.profile_name());
        // Turned around like the page, so that the dot lies where the one underneath is.
        let was = self.g.mirror(lang::en().then_some(self.g.w));
        let a = self.g.place(a);
        if a.w > 0. { crate::friends::draw_avatar(&self.g, &mut self.img, a.grow(-2.), self.cfg.avatar, &self.cfg.avatar_url, &name, Some(!self.cfg.appear_offline), true); }
        self.g.mirror(was);
    }
    fn account_menu(&mut self) {
        let mirror = self.g.mirror(None);
        let width = 312_f32.min(self.g.w - 24.);
        let x = if lang::en() { self.g.w - 116. - width + 44. } else { 72. };
        let b = r(x.clamp(12., (self.g.w - width - 12.).max(12.)), 78., width, 236. + 88. * self.anim(key("accmenu", 2), (self.modal == Modal::Friends) as u8 as f32));
        self.hit(b, |_| {});
        let ready = self.popup_at(b);
        self.own_picture();
        if ready {
            self.g.mirror(lang::en().then_some(b.x + b.right()));
            let name = self.profile_name();
            let photo = r(b.right() - 62., b.y + 15., 44., 44.);
            crate::friends::draw_avatar(&self.g, &mut self.img, photo, self.cfg.avatar, &self.cfg.avatar_url, &name, None, true);
            if self.hov(photo) {
                self.g.circle(photo.x + 22., photo.y + 22., 22., C(0, 0.62));
                self.g.icon(icons::PEN, photo.x + 22., photo.y + 22., 20., WHITE, false);
            }
            let anchor = self.g.place(photo);
            self.hit(photo, move |a| { a.back(); a.open_avatars((anchor.x + 22., anchor.y + 22.)); });
            let name_box = r(b.x + 16., b.y + 15., b.w - 90., 28.);
            if self.focus == Some(Field::ProfileName) {
                self.field(Field::ProfileName, r(name_box.x + 34., name_box.y, name_box.w - 34., 31.), "اسمك الظاهر للأصدقاء", "");
                self.button(r(name_box.x, name_box.y, 30., 30.), icons::CHECK, "", false, |a| a.save_profile_name());
            } else {
                self.g.text(&name, name_box, t(17., W::Bold, HI).verbatim());
                if self.hov(name_box) { self.g.icon(icons::PEN, name_box.x + 10., name_box.y + 14., 15., MUTED, false); }
                self.hit(name_box, |a| a.edit_profile_name());
            }
            self.g.text("الحساب", r(b.x + 16., b.y + 42., b.w - 90., 22.), t(13., W::Medium, MUTED));
            self.g.fill(r(b.x + 14., b.y + 76., b.w - 28., 1.), 0., LINE);
            if self.modal == Modal::Friends {
                self.button(r(b.x + 12., b.y + 82., b.w - 24., 34.), icons::PLUS, "إضافة صديق", false, |a| { a.back(); a.set_tab = 6; a.go(Page::Settings); });
                let area = r(b.x + 10., b.y + 123., b.w - 20., b.h - 133.);
                let friends = self.friends.list.clone();
                if friends.is_empty() {
                    self.g.text("ما عندك أصدقاء مضافين للحين", r(area.x + 8., area.y + 20., area.w - 16., 50.), t(14., W::Medium, MUTED).center().lines(2));
                }
                let off = self.scroll("account-friends", area, friends.len() as f32 * 54., false);
                self.clip(area);
                for (i, friend) in friends.into_iter().enumerate() {
                    let row = r(area.x, area.y + i as f32 * 54. - off, area.w, 50.);
                    if row.bottom() < area.y || row.y > area.bottom() { continue; }
                    let live = self.friends.live.get(&friend.code);
                    let current = live.filter(|s| s.seen.is_some());
                    let (avatar, url, name) = current.map_or((friend.avatar, friend.avatar_url.as_str(), friend.name.as_str()), |s| (s.avatar, s.avatar_url.as_str(), s.name.as_str()));
                    crate::friends::draw_avatar(&self.g, &mut self.img, r(row.right() - 44., row.y + 6., 36., 36.), avatar, url, name, live.map(|s| s.online), false);
                    self.g.text(name, r(row.x + 88., row.y, (row.w - 138.).max(1.), row.h), t(15., W::Bold, HI).mid().verbatim());
                    self.button(r(row.x + 4., row.y + 7., 78., 36.), icons::PARTY, "دعوة", false, move |a| { a.back(); a.invite_friend_to_party(friend.code.clone()); });
                }
                self.unclip();
                self.g.mirror(mirror);
                return;
            }
            let actions: [(&str, &'static str, fn(&mut App)); 3] = [
                ("الأصدقاء والدعوات", icons::PARTY, |a| { a.modal = Modal::Friends; }),
                ("إعدادات الحساب", icons::GEAR, |a| { a.back(); a.set_tab = 6; a.go(Page::Settings); }),
                ("تسجيل الخروج", icons::BACK, |a| { a.back(); if a.core.read().ctx.profile.auth.is_some() { a.sign_out(); } else { a.account_web(); } }),
            ];
            let row_on = (0..3).find(|i| self.hov(r(b.x + 10., b.y + 86. + *i as f32 * 44., b.w - 20., 40.)));
            for (i, (label, icon, action)) in actions.into_iter().enumerate() {
                let label = if i == 2 && self.core.read().ctx.profile.auth.is_none() { "تسجيل الدخول" } else { label };
                let row = r(b.x + 10., b.y + 86. + i as f32 * 44., b.w - 20., 40.);
                if row_on == Some(i) { let q = self.glide("accmenu", (b.x, b.y), row); self.g.fill(q, 10., C(0xffffff, 0.10)); }
                self.g.icon(icon, row.right() - 24., row.y + 20., 20., HI, false);
                self.g.text(label, r(row.x + 14., row.y, row.w - 58., row.h), t(15., W::Bold, HI).mid());
                self.hit(row, action);
            }
        }
        self.g.mirror(mirror);
    }

    fn avatar_modal(&mut self) {
        let (w, h) = (self.g.w, self.g.h);
        let (panel_w, panel_h) = ((w - 32.).min(790.).max(1.), (h - 32.).min(648.).max(1.));
        let b = r((w - panel_w) / 2., (h - panel_h) / 2., panel_w, panel_h);
        let (t0, (ax, ay)) = self.avatars.opening.unwrap_or((self.t0, (w / 2., h / 2.)));
        let k = if self.cfg.motion { (t0.elapsed().as_secs_f32() / 0.22).min(1.) } else { 1. };
        let ease = 1. - (1. - k).powi(3);
        self.g.fill(r(0., 0., w, h), 0., C(0, 0.63 * ease));
        if ease < 0.96 {
            let s = 0.08 + 0.92 * ease;
            let cx = ax + (w / 2. - ax) * ease;
            let cy = ay + (h / 2. - ay) * ease;
            self.sheet(r(cx - b.w * s / 2., cy - b.h * s / 2., b.w * s, b.h * s), 26., PANEL);
            self.animating = true;
            return;
        }
        self.sheet(b, 26., PANEL);
        self.g.fill(b, 26., BG.a(0.68));
        self.hit(b, |_| {});
        let inner = r(b.x + 24., b.y + 18., (b.w - 48.).max(1.), (b.h - 36.).max(1.));
        self.g.text("صورة الحساب", r(inner.x + 46., inner.y, inner.w - 46., 38.), t(25., W::Black, HI).mid());
        self.button(r(inner.x, inner.y, 36., 36.), icons::CLOSE, "", false, |a| a.back());
        let upload_w = if inner.w > 460. { 142. } else { 43. };
        let (search_x, upload_x) = if lang::en() { (inner.x + upload_w + 10., inner.x) }
            else { (inner.x, inner.right() - upload_w) };
        let upload_y = inner.y + 49.;
        let upload_label = if upload_w < 50. { "" } else if self.avatars.uploading { "جاري فتح الصورة…" } else { "رفع صورة" };
        self.button(r(upload_x, upload_y, upload_w, 43.), icons::UPLOAD, upload_label, false, crate::friends::pick_avatar_file);
        self.field(Field::AvatarSearch, r(search_x, upload_y, (inner.w - upload_w - 10.).max(1.), 43.), "اسم عمل أو شخصية", icons::SEARCH);

        self.avatar_tabs(r(inner.x, inner.y + 104., inner.w, 34.));
        let grid = r(inner.x, inner.y + 151., inner.w, (inner.h - 151.).max(0.));
        if grid.h >= 35. { self.avatar_grid(grid); }
    }

    pub fn draw_modal(&mut self) {
        let (w, h) = (self.g.w, self.g.h);
        // Only the dialog reacts while it is open.
        self.hit(r(0., 0., w, h), |a| a.back());
        if matches!(self.modal, Modal::Account | Modal::Friends) { return self.account_menu(); }
        if self.modal == Modal::Avatar { return self.avatar_modal(); }
        self.g.fill(r(0., 0., w, h), 0., C(0, 0.72));
        let bh = if self.modal == Modal::Party { self.party_height() } else { 340. };
        let b = r(w / 2. - 250., (h - bh) / 2., 500., bh);
        self.sheet(b, 24., PANEL);
        self.hit(b, |_| {});
        self.button(r(b.x + 18., b.y + 18., 38., 38.), icons::CLOSE, "", false, |a| a.back());
        let i = r(b.x + 36., b.y, b.w - 72., b.h);
        let btn = r(b.x + b.w / 2. - 110., b.bottom() - 76., 220., 48.);
        match self.modal.clone() {
            Modal::Party => self.party_modal(b),
            Modal::Login if !self.login.web => {
                self.g.text("تسجيل الدخول", r(i.x, b.y + 20., i.w, 40.), t(27., W::Black, HI).center());
                self.g.text("بحساب ستريميو حقك، وتجي معه إضافاتك ومكتبتك", r(i.x, b.y + 60., i.w, 26.), t(15., W::Medium, MUTED).body().center());
                self.field(Field::Email, r(i.x + 20., b.y + 98., i.w - 40., 44.), "البريد الإلكتروني", icons::USER);
                self.field(Field::Pass, r(i.x + 20., b.y + 150., i.w - 40., 44.), "كلمة المرور", icons::LOCK);
                if self.login.bad { self.g.text("ما ضبط الدخول. تأكد من البريد وكلمة المرور والنت", r(i.x, b.y + 200., i.w, 24.), t(14., W::Bold, HI).center()); }
                if self.login.busy { self.g.spinner(w / 2., b.y + 256., 16., self.t0.elapsed().as_secs_f32()); self.animating = true; }
                else {
                    let half = (i.w - 50.) / 2.;
                    self.button(r(b.right() - 56. - half, b.y + 232., half, 48.), "", "دخول", true, |a| a.sign_in());
                    self.button(r(i.x + 20., b.y + 232., half, 48.), "", "من المتصفح", false, |a| a.account_web());
                }
                self.g.text("سجلت في ستريميو بقوقل أو فيسبوك أو أبل؟ ادخل من المتصفح", r(i.x, b.y + 292., i.w, 24.), t(13., W::Medium, DIM).body().center());
            }
            Modal::Keep(list) => {
                self.g.text("تضيفها لحسابك؟", r(i.x, b.y + 24., i.w, 40.), t(25., W::Black, HI).center());
                self.g.text("هذي الإضافات كانت في التطبيق وما هي في حسابك. إذا ضفتها تطلع لك في ستريميو بعد", r(i.x, b.y + 66., i.w, 52.), t(15., W::Medium, MUTED).body().center().lines(2));
                let names = list.iter().map(|a| a.manifest.name.clone()).collect::<Vec<_>>().join(crate::lang::comma());
                self.g.text(&names, r(i.x, b.y + 128., i.w, 110.), t(17., W::Bold, HI).center().lines(4));
                let half = (i.w - 50.) / 2.;
                self.button(r(b.right() - 56. - half, b.bottom() - 76., half, 48.), "", "أضفها", true, move |a| {
                    a.modal = Modal::None;
                    for d in list.iter() { a.core.send(Action::Ctx(ActionCtx::InstallAddon(d.clone()))); }
                });
                self.button(r(i.x + 20., b.bottom() - 76., half, 48.), "", "لا", false, |a| a.back());
            }
            Modal::Login => {
                self.g.text("تسجيل الدخول", r(i.x, b.y + 22., i.w, 40.), t(27., W::Black, HI).center());
                let code = self.core.read().auth_link.code.clone();
                match code {
                    Some(Loadable::Ready(c)) => {
                        self.g.text("افتح صفحة ستريميو في متصفحك ووافق على هذا الرمز", r(i.x, b.y + 78., i.w, 30.), t(16., W::Medium, MUTED).body().center());
                        self.g.text(&c.code, r(i.x, b.y + 120., i.w, 90.), t(54., W::Black, HI).center());
                        self.g.text("ننتظر موافقتك", r(i.x, b.y + 212., i.w, 26.), t(14., W::Bold, DIM).center());
                        self.button(btn, "", "افتح الصفحة", true, move |_| crate::open_url(&c.link));
                        self.button(r(b.right() - 62., b.y + 20., 42., 42.), icons::REFRESH, "", false, |a| a.account_web());
                    }
                    Some(Loadable::Err(_)) => { self.g.text("تعذّر الاتصال بستريميو", r(i.x, b.y + 140., i.w, 40.), t(18., W::Bold, MUTED).center()); self.button(btn, "", "حاول مرة ثانية", true, |a| a.account_web()); }
                    _ => { self.g.spinner(w / 2., h / 2., 20., self.t0.elapsed().as_secs_f32()); self.animating = true; }
                }
            }
            Modal::Addon => {
                let (local, remote) = { let c = self.core.read(); (c.addon_details.local_addon.is_some(), c.addon_details.remote_addon.clone().map(|r| r.content)) };
                match remote {
                    Some(Loadable::Ready(d)) => {
                        self.g.text(&d.manifest.name, r(i.x, b.y + 24., i.w, 44.), t(26., W::Black, HI).center());
                        self.g.text(d.transport_url.host_str().unwrap_or(""), r(i.x, b.y + 66., i.w, 24.), t(14., W::Medium, DIM).body().center());
                        self.g.text(d.manifest.description.as_deref().unwrap_or(""), r(i.x, b.y + 100., i.w, 130.), t(15., W::Medium, MUTED).body().center().lines(5));
                        if local { self.button(btn, "", "مثبتة من قبل", false, |a| a.back()); }
                        else if d.manifest.behavior_hints.configuration_required { let u = d.transport_url.as_str().replace("manifest.json", "configure"); self.button(btn, "", "تحتاج إعدادًا", true, move |_| crate::open_url(&u)); }
                        else { self.button(btn, "", "تثبيت", true, move |a| a.core.send(Action::Ctx(ActionCtx::InstallAddon(d.clone())))); }
                    }
                    Some(Loadable::Err(_)) => { self.g.text("ما قدرنا نقرأ هذه الإضافة. تأكد من الرابط", r(i.x, b.y + 130., i.w, 60.), t(18., W::Bold, MUTED).center().lines(2)); }
                    _ => { self.g.spinner(w / 2., h / 2., 20., self.t0.elapsed().as_secs_f32()); self.animating = true; }
                }
            }
            Modal::Ask(q, d) => {
                self.g.text(&q, r(i.x, b.y + 90., i.w, 100.), t(24., W::Black, HI).center().lines(2));
                self.button(btn, icons::TRASH, "حذف", true, move |a| { a.modal = Modal::None; a.core.send(Action::Ctx(ActionCtx::UninstallAddon((*d).clone()))); });
            }
            Modal::None | Modal::Avatar | Modal::Account | Modal::Friends => {}
        }
    }
}
pub fn soon_at(d: Option<chrono::DateTime<chrono::Utc>>) -> bool { d.is_some_and(|d| d > chrono::Utc::now()) }
