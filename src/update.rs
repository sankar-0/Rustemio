//! Updates from GitHub releases: looks for a newer one, fetches its installer, checks it and hands over to it.
use crate::{app::*, env::*, gfx::*, icons};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{cmp::Ordering, io::Write, sync::{Arc, atomic::{AtomicU32, Ordering::Relaxed}}, time::{Duration, Instant}};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// "owner/name" on GitHub; empty in a build that has no place to look.
const REPO: &str = include_str!("../assets/update-repo.txt");
const FILE: &str = "RustemioSetup.exe";
fn repo() -> &'static str { REPO.trim() }

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub ver: String, pub notes: String, pub beta: bool, url: String, sha: String, size: u64 }
#[derive(Default, PartialEq)]
pub enum Stage { #[default] Idle, Checking, Latest, Failed, Found, Getting, Broken }
#[derive(Default)]
pub struct Updates { pub stage: Stage, pub found: Option<Release>, asked: Option<Instant>, got: Arc<AtomicU32>, hidden: bool }

#[derive(Deserialize)]
struct Asset { name: String, browser_download_url: String, #[serde(default)] digest: Option<String>, size: u64 }
#[derive(Deserialize)]
struct Item { tag_name: String, #[serde(default)] body: Option<String>, draft: bool, prerelease: bool, assets: Vec<Asset> }

/// 1.2.3 is newer than 1.2.3-beta.2, which is newer than 1.2.3-beta.1.
fn parts(v: &str) -> Option<(u32, u32, u32, u32)> {
    let v = v.trim().trim_start_matches('v');
    let (main, pre) = v.split_once('-').map(|(a, b)| (a, Some(b))).unwrap_or((v, None));
    let mut n = main.split('.').map(|x| x.parse::<u32>().ok());
    let pre = match pre { None => u32::MAX, Some(p) => p.rsplit('.').next().and_then(|x| x.parse().ok()).unwrap_or(0) };
    Some((n.next()??, n.next()??, n.next()??, pre))
}
fn newer(a: &str, b: &str) -> bool { matches!((parts(a), parts(b)), (Some(a), Some(b)) if a.cmp(&b) == Ordering::Greater) }

/// The newest release worth offering. One without a checksum, or whose file lies elsewhere, is passed over.
fn choose(items: Vec<Item>, repo: &str, beta: bool, now: &str) -> Option<Release> {
    let from = format!("https://github.com/{}/releases/download/", repo.to_lowercase());
    items.into_iter().filter(|i| !i.draft && (beta || !i.prerelease) && newer(&i.tag_name, now)).filter_map(|i| {
        let a = i.assets.into_iter().find(|a| a.name == FILE && a.browser_download_url.to_lowercase().starts_with(&from))?;
        let sha = a.digest?.strip_prefix("sha256:")?.to_lowercase();
        Some(Release { ver: i.tag_name.trim_start_matches('v').into(), notes: i.body.unwrap_or_default(), beta: i.prerelease, url: a.browser_download_url, sha, size: a.size })
    }).max_by_key(|r| parts(&r.ver))
}
async fn look(beta: bool) -> Result<Option<Release>, String> {
    let s = get_text(&format!("https://api.github.com/repos/{}/releases?per_page=20", repo())).await?;
    Ok(choose(serde_json::from_str(&s).map_err(|e| e.to_string())?, repo(), beta, VERSION))
}
async fn fetch(rel: Release, got: Arc<AtomicU32>) -> Result<std::path::PathBuf, String> {
    let dir = DATA.join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut r = HTTP.get(&rel.url).timeout(Duration::from_secs(3600)).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let (part, to) = (dir.join("setup.part"), dir.join(FILE));
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let (mut sum, mut n) = (Sha256::new(), 0u64);
    while let Some(b) = tokio::time::timeout(Duration::from_secs(40), r.chunk()).await.map_err(|_| "stalled")?.map_err(|e| e.to_string())? {
        n += b.len() as u64;
        if n > rel.size { return Err("too long".into()) }
        sum.update(&b);
        f.write_all(&b).map_err(|e| e.to_string())?;
        got.store((n * 1000 / rel.size.max(1)) as u32, Relaxed);
    }
    drop(f);
    // Never start a file that is not exactly the published one.
    if format!("{:x}", sum.finalize()) != rel.sha { let _ = std::fs::remove_file(&part); return Err("checksum".into()) }
    std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
    Ok(to)
}
/// Notes hold both languages with a line of dashes between, in either order.
/// Share of Arabic among the letters: English notes may quote an Arabic word, and the other way round.
fn letters(s: &str) -> f32 { let n = |f: fn(&char) -> bool| s.chars().filter(f).count() as f32; n(|c| ('\u{600}'..='\u{6ff}').contains(c)) / n(|c| c.is_alphabetic()).max(1.) }
fn notes(s: &str) -> String {
    let s = s.replace('\r', "");
    let (a, b) = s.split_once("\n---\n").unwrap_or((&s, &s));
    let (ar, en) = if letters(a) >= letters(b) { (a, b) } else { (b, a) };
    crate::lang::pick(ar, en).lines().map(|l| l.trim().trim_start_matches(['#', '*', '-']).trim().replace("**", "")).filter(|l| !l.is_empty()).take(9).map(|l| format!("•  {l}")).collect::<Vec<_>>().join("\n") // ar
}

impl App {
    pub fn tick_update(&mut self) {
        if self.up.stage == Stage::Getting { self.dirty = true; }
        if repo().is_empty() || !self.cfg.up_note { return }
        let due = match self.up.asked { None => self.t0.elapsed().as_secs() >= 8, Some(t) => t.elapsed().as_secs() > 6 * 3600 };
        if due && self.up.stage != Stage::Getting { self.check_update(); }
    }
    pub fn check_update(&mut self) {
        if repo().is_empty() || matches!(self.up.stage, Stage::Checking | Stage::Getting) { return }
        self.up.asked = Some(Instant::now());
        self.up.stage = Stage::Checking;
        self.dirty = true;
        let beta = self.cfg.beta;
        self.spawn(async move {
            let r = look(beta).await;
            Box::new(move |a: &mut App| {
                a.dirty = true;
                // The beta switch was flipped meanwhile.
                if a.cfg.beta != beta { a.up.stage = Stage::Idle; return a.check_update() }
                a.up.stage = match r {
                    Ok(Some(r)) => { a.up.hidden = false; a.up.found = Some(r); Stage::Found }
                    Ok(None) => { a.up.found = None; Stage::Latest }
                    Err(e) => { eprintln!("update: {e}"); if a.up.found.is_some() { Stage::Found } else { Stage::Failed } }
                };
            }) as Job
        });
    }
    pub fn get_update(&mut self) {
        if self.up.stage == Stage::Getting { return }
        let Some(rel) = self.up.found.clone() else { return };
        self.up.stage = Stage::Getting;
        self.up.hidden = false;
        self.up.got = Default::default();
        self.dirty = true;
        let got = self.up.got.clone();
        self.spawn(async move {
            let r = fetch(rel, got).await;
            Box::new(move |a: &mut App| {
                a.dirty = true;
                let ok = r.and_then(|p| {
                    let mut c = std::process::Command::new(p);
                    // The installer closes this window, puts the new version in and opens it again.
                    if exe_dir().join("uninstall.exe").exists() { c.arg("/update").arg(format!("/dir={}", exe_dir().display())); }
                    c.arg(format!("/lang={}", a.cfg.lang)).spawn().map(|_| ()).map_err(|e| e.to_string())
                });
                a.up.stage = match ok { Ok(()) => { a.up.hidden = true; Stage::Found } Err(e) => { eprintln!("update: {e}"); Stage::Broken } };
            }) as Job
        });
    }
    pub fn has_update(&self) -> bool { self.up.found.is_some() }
    fn progress(&mut self, a: R) {
        let k = self.up.got.load(Relaxed) as f32 / 1000.;
        self.g.fill(a, a.h / 2., C(0xffffff, 0.14));
        let w = (a.w * k).max(a.h);
        self.g.fill(r(a.right() - w, a.y, w, a.h), a.h / 2., ACC);
    }
    /// Small card in the corner, until it is answered. Never over a film.
    pub fn update_card(&mut self) {
        let Some(rel) = self.up.found.clone() else { return };
        let getting = self.up.stage == Stage::Getting;
        if self.pl.is_some() || self.in_modal || self.up.hidden || self.page == Page::Settings && self.set_tab == 10 { return }
        if !getting && (!self.cfg.up_note || self.cfg.up_seen == rel.ver) { return }
        let k = self.anim(key("upcard", 0), 1.);
        let a = r(22. - 30. * (1. - k), self.g.h - self.pad() - 22. - 142., 384., 142.);
        self.g.fade(k);
        self.g.fill(a.grow(1.), 21., C(0xffffff, 0.14));
        self.g.fill(a, 20., C(0x17171a, 1.));
        self.hit(a, |_| {});
        self.g.icon(icons::MARK, a.right() - 38., a.y + 40., 34., HI, true);
        let x = a.w - 90.;
        self.g.text(if rel.beta { "نسخة بيتا جديدة" } else { "تحديث جديد" }, r(a.x + 18., a.y + 12., x, 28.), t(18., W::Black, HI));
        self.g.text(&format!("Rustemio {}", rel.ver), r(a.x + 18., a.y + 40., x, 24.), t(14., W::Medium, MUTED).body());
        if self.up.stage == Stage::Broken { self.g.text("ما كمل التحميل، حاول مرة ثانية", r(a.x + 18., a.y + 62., x, 22.), t(13., W::Medium, DIM).body()); }
        if getting {
            self.g.text("نحمّل التحديث، ويفتح لك التطبيق من جديد أول ما يخلص", r(a.x + 18., a.y + 72., a.w - 36., 24.), t(13., W::Medium, DIM).body());
            self.progress(r(a.x + 18., a.bottom() - 30., a.w - 36., 8.));
        } else {
            self.button(r(a.right() - 18. - 128., a.bottom() - 54., 128., 38.), "", "حدّث الآن", true, |a| a.get_update());
            self.button(r(a.right() - 156. - 104., a.bottom() - 54., 104., 38.), "", "وش الجديد", false, |a| { a.set_tab = 10; a.go(Page::Settings); });
            self.button(r(a.x + 14., a.bottom() - 54., 88., 38.), "", "بعدين", false, |a| { a.cfg.up_seen = a.up.found.as_ref().map(|r| r.ver.clone()).unwrap_or_default(); a.save_cfg(); });
        }
        self.g.unfade();
    }
    pub fn updates_tab(&mut self, y: &mut f32) {
        // Opening the page asks again, but not on every visit.
        if self.up.asked.is_none_or(|t| t.elapsed().as_secs() > 600) { self.check_update(); }
        let a = r(30., *y, self.g.w - self.nav() - 260., 112.);
        self.g.fill(a, 16., C(0xffffff, 0.045));
        self.g.icon(icons::MARK, a.right() - 54., a.y + 56., 52., HI, true);
        let (x, w) = (a.x + 230., a.w - 330.);
        let ver = self.up.found.as_ref().map(|r| r.ver.clone());
        let status = if repo().is_empty() { "التحديثات غير متاحة في هذي النسخة" } else { match self.up.stage {
            Stage::Idle | Stage::Checking => "نشوف إذا فيه جديد", Stage::Latest => "عندك آخر نسخة", Stage::Failed => "ما قدرنا نوصل للتحديثات، تأكد من النت",
            Stage::Broken => "ما كمل التحميل، حاول مرة ثانية", Stage::Getting => "نحمّل التحديث، ويفتح لك التطبيق من جديد أول ما يخلص",
            Stage::Found => if self.up.found.as_ref().is_some_and(|r| r.beta) { "نسخة بيتا جديدة" } else { "تحديث جديد" },
        } };
        self.g.text(status, r(x, a.y + 22., w, 32.), t(20., W::Black, HI));
        let line = match &ver { Some(v) => crate::lang::pick(format!("الجديدة {v}، ونسختك {VERSION}"), format!("New {v}, yours is {VERSION}")), None => crate::lang::pick(format!("نسختك {VERSION}"), format!("Your version is {VERSION}")) };
        self.g.text(&line, r(x, a.y + 58., w, 24.), t(14., W::Medium, MUTED).body());
        let b = r(a.x + 20., a.y + 34., 190., 44.);
        if self.up.stage == Stage::Getting { self.progress(r(b.x, a.y + 52., b.w, 8.)); }
        else if ver.is_some() { self.button(b, "", "حدّث الآن", true, |a| a.get_update()); }
        else if !repo().is_empty() { self.button(b, "", "ابحث عن تحديث", false, |a| a.check_update()); }
        *y += a.h + 8.;
        if let Some(n) = self.up.found.as_ref().map(|r| notes(&r.notes)).filter(|n| !n.is_empty()) {
            let st = t(15., W::Medium, MUTED).body().lines(12);
            let h = self.g.measure(&n, a.w - 36., st).1;
            let q = r(a.x, *y, a.w, h + 62.);
            self.g.fill(q, 14., C(0xffffff, 0.045));
            self.g.text("وش الجديد", r(q.x + 18., q.y + 10., q.w - 36., 28.), t(17., W::Bold, HI));
            self.g.text(&n, r(q.x + 18., q.y + 44., q.w - 36., h + 4.), st);
            *y += q.h + 8.;
        }
        let (note, beta) = (self.cfg.up_note, self.cfg.beta);
        self.on_off(y, "إشعار التحديثات", "بطاقة صغيرة إذا نزل تحديث. بدونها تشوف التحديثات من هنا بس", note, |a, v| { a.cfg.up_note = v; a.save_cfg(); });
        self.on_off(y, "نسخ البيتا", "توصلك المميزات الجديدة قبل غيرك، وممكن يكون فيها مشاكل", beta, |a, v| {
            if a.cfg.beta == v { return }
            a.cfg.beta = v; a.save_cfg();
            if a.up.stage != Stage::Getting { a.up.found = None; a.up.stage = Stage::Idle; a.check_update(); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(tag: &str, pre: bool, sha: Option<&str>, url: &str) -> Item {
        Item { tag_name: tag.into(), body: None, draft: false, prerelease: pre, assets: vec![Asset { name: FILE.into(), browser_download_url: url.into(), digest: sha.map(|s| format!("sha256:{s}")), size: 1 }] }
    }
    #[test]
    fn versions() {
        assert!(newer("v0.10.0", "0.9.9") && newer("0.3.0", "0.3.0-beta.4") && newer("0.3.0-beta.10", "0.3.0-beta.9"));
        assert!(!newer("0.2.0", "0.2.0") && !newer("0.2.0-beta.1", "0.2.0") && !newer("junk", "0.1.0"));
    }
    #[test]
    fn offers_only_what_fits() {
        let u = "https://github.com/me/app/releases/download/v1/RustemioSetup.exe";
        let all = || vec![item("v0.3.0", false, Some("aa"), u), item("v0.4.0-beta.1", true, Some("bb"), u), item("v0.9.0", false, None, u), item("v0.8.0", false, Some("cc"), "https://example.com/RustemioSetup.exe")];
        assert_eq!(choose(all(), "Me/App", false, "0.2.0").unwrap().ver, "0.3.0");
        assert_eq!(choose(all(), "Me/App", true, "0.2.0").unwrap().ver, "0.4.0-beta.1");
        assert!(choose(all(), "Me/App", true, "0.4.0").is_none());
    }
}

#[cfg(test)]
mod notes_test {
    #[test]
    fn notes_in_the_chosen_language() {
        for s in ["## New\n- The letter ع is fixed\n\n---\n\n- إصلاح What's new\n", "- إصلاح What's new\n\n---\n\n## New\n- The letter ع is fixed\n"] {
            crate::lang::set(true);
            assert_eq!(super::notes(s), "•  New\n•  The letter ع is fixed");
            crate::lang::set(false);
            assert_eq!(super::notes(s), "•  إصلاح What's new");
        }
    }
}
