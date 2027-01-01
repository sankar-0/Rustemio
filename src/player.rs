//! Playback: picks a source, falls through to the next one on failure, draws controls over mpv.
use crate::{app::*, gfx::*, icons, model::*, mpv::{Ev, Mpv}, race::torrent_url, skip::Segs, subs::Cue};
use std::{collections::VecDeque, time::Instant};
use stremio_core::{
    models::{common::Loadable, player::Selected},
    runtime::msg::{Action, ActionLoad, ActionPlayer},
    types::{addon::ResourcePath, player::VideoParams, resource::{Stream, StreamSource}},
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(PartialEq, Clone, Debug)]
pub enum Phase { Find, Server, Url, Open, Playing, Failed(String) }
#[derive(PartialEq, Clone, Copy)]
pub enum Menu { None, Party, Subs, Audio, Speed, Sources }
#[derive(Clone, Default, Debug)]
pub struct Track { pub id: i64, pub kind: String, pub lang: String, pub title: String, pub on: bool, pub ext: Option<String>, pub codec: String, pub forced: bool,
    /// Its number in the file.
    pub src: i64 }
/// An episode opened ahead of the click: paused on its first frame in the hidden video window.
pub struct Pre { video: String, src: Src, queue: VecDeque<Src>, url: Option<String>, start: f64, evs: Vec<Ev>, dead: bool, at: Instant }
struct Sub { lang: String, code: String, label: String, source: String, on: bool, id: Option<i64>, url: String, rank: usize }

pub struct Pl {
    pub phase: Phase, pub visible: bool, pub title: String, pub sub: String, pub bg: Option<String>, pub logo: Option<String>,
    pub want: Option<String>, any: bool, cur: Option<Src>, queue: VecDeque<Src>, tried: Vec<Stream>, manual: bool,
    /// Picked from the list by the user: nothing takes its place, however slow it is.
    pub chosen: bool,
    pub since: Instant, pub begun: Instant,
    pub time: f64, dur: f64, pub cache: f64, pub paused: bool, buffering: bool, muted: bool, pub tracks: Vec<Track>, pub speed: f64, scale: u8, pub sub_delay: f64,
    pub menu: Menu, moved: Instant, sent: Instant, pub sub_done: bool, sub_lang: Option<String>, next_closed: bool, pub resume: f64, height: String, pub seek_to: Option<f64>,
    /// Subtitle line on screen, lines seen so far, and the moment the user marked as "heard".
    pub cue: String, pub seen: Vec<Cue>, pub mark: Option<f64>, pub sub_tab: u8, pub native: bool,
    segs: Segs, chapters: Segs, zone: u8, lead: f64, skipped: u8, ahead: bool, ahead_stream: bool, jumped: bool,
    /// The first frame arrived before the core had finished loading.
    early: bool,
    /// Taken over from what was prepared before the click.
    was_ready: bool,
    /// Since when the picture has been standing still for want of data, and how often that happened.
    stall: Instant, stalls: u32, jumped_at: Instant,
    /// Address and language of the add-on subtitle being shown; its lines are drawn by us.
    pub own: Option<(String, String)>,
    /// The embedded English subtitle is being turned into Arabic; `own` then stands for the result.
    pub ai: Option<crate::ai::Ai>,
    /// The embedded subtitle, read from the file itself, and what the engine shows of it.
    pub reader: Option<crate::reader::Reader>, pub fit: crate::fit::Match, pub raw: String,
    /// When the user asked for this title; stays when the source changes before the first picture.
    clicked: Instant,
    /// The file that the sync tab will need has been asked for.
    sub_warm: bool,
    /// Held on the first picture until the user has picked a subtitle.
    pub asking: bool,
    pub panel: bool, seasons: bool,
    /// The source that plays has been written down.
    noted: bool,
    /// Height and size last given to the video engine for subtitles it draws itself.
    placed: (f32, f32),
    /// The sound track has been looked at.
    heard: bool,
    /// Second to go on from after changing the source by hand.
    at: f64,
    /// How fast the source being opened comes in, bytes a second, and when that was last asked.
    pub flow: Option<f64>, flow_at: Instant, pub peers: u64,
    /// Times the source picked by hand was opened again, and when the next time is due.
    again: u8, again_at: Option<Instant>,
    /// Resolved HTTP stream URL (used by Web Watch Party streaming proxy).
    pub stream_url: String,
}

impl Pl {
    /// Torrent being opened or played.
    pub fn current(&self) -> Option<String> { self.cur.as_ref().and_then(|c| crate::race::hash_of(&c.stream)) }
    pub fn source(&self) -> Option<&Src> { self.cur.as_ref() }
    pub fn by_hand(&self) -> bool { self.manual }
    pub fn length(&self) -> f64 { self.dur }
    /// Where it goes on from once it opens.
    pub fn start_at(&mut self, t: f64) { self.at = t.max(0.01); }
    /// No picture to go on with; a short wait does not count.
    pub fn stalled(&self, held: bool) -> bool { (self.buffering && self.stall.elapsed().as_millis() > 500) || (!held && self.seek_to.is_some() && self.jumped_at.elapsed().as_millis() > 120) }
    pub fn length_known(&self) -> bool { self.dur > 0. }
    /// Milliseconds the user has been waiting for a picture.
    pub fn waiting(&self) -> Option<u128> {
        match self.phase { Phase::Url | Phase::Open if self.again_at.is_none() => Some(self.begun.elapsed().as_millis()), Phase::Playing if self.buffering && !self.paused => Some(self.stall.elapsed().as_millis()),
            // A jump that has not arrived yet.
            Phase::Playing if self.seek_to.is_some() && !self.paused => Some(self.jumped_at.elapsed().as_millis()), _ => None }
    }
    /// Second the user is at, or has just jumped to.
    pub fn place(&self) -> f64 { self.seek_to.unwrap_or(if self.visible && self.time > 0. { self.time } else { self.at }) }
    pub fn plays(&self, s: &Src) -> bool {
        self.cur.as_ref().is_some_and(|c| match crate::race::hash_of(&c.stream) { Some(h) => crate::race::hash_of(&s.stream) == Some(h), None => c.stream.source == s.stream.source })
    }
    /// 1 intro, 2 recap, 3 credits, 0 the episode itself.
    fn zone_at(&self, t: f64) -> u8 {
        let within = |s: Option<(f64, f64)>| s.is_some_and(|(a, b)| a < self.dur * 0.5 && t >= a - 0.5 && t < b - 1.);
        if self.dur <= 0. { 0 } else if within(self.segs.intro) { 1 } else if within(self.segs.recap) { 2 }
        else if self.dur > 120. && (self.segs.outro.is_some_and(|o| o > self.dur * 0.6 && t >= o) || self.dur - t <= self.lead) { 3 } else { 0 }
    }
}
pub fn lang_ar(l: &str) -> String {
    match l.to_lowercase().split(['-', '_']).next().unwrap_or("") {
        "ar" | "ara" => "العربية", "en" | "eng" => "الإنجليزية", "fr" | "fre" | "fra" => "الفرنسية", "es" | "spa" | "spn" => "الإسبانية", "de" | "ger" | "deu" => "الألمانية",
        "tr" | "tur" => "التركية", "it" | "ita" => "الإيطالية", "ja" | "jpn" => "اليابانية", "ko" | "kor" => "الكورية", "ru" | "rus" => "الروسية", "hi" | "hin" => "الهندية",
        "pt" | "por" => "البرتغالية", "pob" | "pb" => "البرتغالية (البرازيل)", "nl" | "dut" | "nld" => "الهولندية", "pl" | "pol" => "البولندية", "sv" | "swe" => "السويدية",
        "no" | "nor" | "nob" | "nb" => "النرويجية", "da" | "dan" => "الدنماركية", "fi" | "fin" => "الفنلندية", "el" | "gre" | "ell" => "اليونانية", "he" | "heb" => "العبرية",
        "id" | "ind" => "الإندونيسية", "ms" | "may" | "msa" => "الماليزية", "th" | "tha" => "التايلندية", "vi" | "vie" => "الفيتنامية", "ro" | "rum" | "ron" => "الرومانية",
        "cs" | "cze" | "ces" => "التشيكية", "hu" | "hun" => "المجرية", "bg" | "bul" => "البلغارية", "uk" | "ukr" => "الأوكرانية", "hr" | "hrv" => "الكرواتية", "sr" | "srp" | "scc" => "الصربية",
        "sl" | "slv" => "السلوفينية", "sk" | "slo" | "slk" => "السلوفاكية", "ur" | "urd" => "الأردية", "bn" | "ben" => "البنغالية", "sq" | "alb" | "sqi" => "الألبانية", "bs" | "bos" => "البوسنية",
        "mk" | "mac" | "mkd" => "المقدونية", "et" | "est" => "الإستونية", "lv" | "lav" => "اللاتفية", "lt" | "lit" => "الليتوانية", "is" | "ice" | "isl" => "الآيسلندية", "ka" | "geo" | "kat" => "الجورجية",
        "ta" | "tam" => "التاميلية", "te" | "tel" => "التيلوغوية", "ml" | "mal" => "المالايالامية", "si" | "sin" => "السنهالية", "ku" | "kur" => "الكردية", "az" | "aze" => "الأذربيجانية", "ca" | "cat" => "الكتالونية", "glg" | "gl" => "الجاليكية", "mne" | "cnr" => "الجبل الأسود", "spl" | "ea" => "الإسبانية (لاتينية)", "zht" | "zt" => "الصينية التقليدية", "zhe" | "ze" => "الصينية والإنجليزية", "baq" | "eus" | "eu" => "الباسكية",
        "hy" | "arm" | "hye" => "الأرمينية", "kk" | "kaz" => "الكازاخية", "be" | "bel" => "البيلاروسية", "kan" | "kn" => "الكنادية", "mr" | "mar" => "الماراثية", "ne" | "nep" => "النيبالية", "my" | "bur" | "mya" => "البورمية",
        "km" | "khm" => "الخميرية", "mn" | "mon" => "المنغولية", "uz" | "uzb" => "الأوزبكية", "sw" | "swa" => "السواحلية", "af" | "afr" => "الأفريقانية", "so" | "som" => "الصومالية", "am" | "amh" => "الأمهرية", "ps" | "pus" => "البشتوية",
        "tl" | "fil" | "tgl" => "الفلبينية", "zh" | "chi" | "zho" => "الصينية", "fa" | "per" | "fas" => "الفارسية", "" | "und" => "غير محددة", o => return o.to_string(),
    }.into()
}
/// Country whose flag stands for a language.
pub fn flag(l: &str) -> Option<String> {
    let c = match lang_ar(l).as_str() {
        "العربية" => "sa", "الإنجليزية" => "us", "الفرنسية" => "fr", "الإسبانية" => "es", "الألمانية" => "de", "التركية" => "tr", "الإيطالية" => "it", "اليابانية" => "jp", "الكورية" => "kr",
        "الروسية" => "ru", "الهندية" | "التاميلية" | "التيلوغوية" | "المالايالامية" => "in", "البرتغالية" => "pt", "البرتغالية (البرازيل)" => "br", "الصينية" => "cn", "الفارسية" => "ir", "الهولندية" => "nl",
        "البولندية" => "pl", "السويدية" => "se", "النرويجية" => "no", "الدنماركية" => "dk", "الفنلندية" => "fi", "اليونانية" => "gr", "العبرية" => "il", "الإندونيسية" => "id", "الماليزية" => "my",
        "التايلندية" => "th", "الفيتنامية" => "vn", "الرومانية" => "ro", "التشيكية" => "cz", "المجرية" => "hu", "البلغارية" => "bg", "الأوكرانية" => "ua", "الكرواتية" => "hr", "الصربية" => "rs",
        "السلوفينية" => "si", "السلوفاكية" => "sk", "الأردية" => "pk", "البنغالية" => "bd", "الألبانية" => "al", "البوسنية" => "ba", "المقدونية" => "mk", "الإستونية" => "ee", "اللاتفية" => "lv",
        "الليتوانية" => "lt", "الآيسلندية" => "is", "الجورجية" => "ge", "السنهالية" => "lk", "الأذربيجانية" => "az", "الكتالونية" => "es-ct", "الفلبينية" => "ph", "الجاليكية" => "es-ga", "الجبل الأسود" => "me", "الإسبانية (لاتينية)" => "mx", "الصينية التقليدية" => "tw", "الصينية والإنجليزية" => "cn", "الباسكية" => "es-pv", "الأرمينية" => "am",
        "الكازاخية" => "kz", "البيلاروسية" => "by", "الكنادية" | "الماراثية" => "in", "النيبالية" => "np", "البورمية" => "mm", "الخميرية" => "kh", "المنغولية" => "mn", "الأوزبكية" => "uz", "السواحلية" => "ke",
        "الأفريقانية" => "za", "الصومالية" => "so", "الأمهرية" => "et", "البشتوية" => "af", _ => return None,
    };
    Some(format!("https://flagcdn.com/w80/{c}.png"))
}
/// "#RRGGBBAA" as stremio-core stores it, to mpv's "#AARRGGBB".
fn argb(c: &str) -> String { if c.len() == 9 && c.is_ascii() { format!("#{}{}", &c[7..], &c[1..7]) } else { c.to_string() } }
pub fn same_lang(a: &str, b: &str) -> bool { !a.is_empty() && !b.is_empty() && lang_ar(a) == lang_ar(b) }
pub fn clock(s: f64) -> String {
    let s = s.max(0.) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
pub fn needs_server(s: &Stream) -> bool {
    match &s.source { StreamSource::Url { url } => !matches!(url.scheme(), "http" | "https") || s.behavior_hints.proxy_headers.is_some(), _ => true }
}

/// Many addons send bare hashes. Peers are then found through DHT alone, which measured about 5 s
/// against 1.3 s with a few public trackers.
pub fn add_trackers(s: &mut Stream) {
    // Those that answered, within 0.7 s, when tested in December 2026.
    const T: [&str; 9] = ["udp://tracker.opentrackr.org:1337/announce", "udp://open.stealth.si:80/announce", "udp://tracker.torrent.eu.org:451/announce", "udp://open.demonii.com:1337/announce",
        "udp://tracker.qu.ax:6969/announce", "udp://tracker.theoks.net:6969/announce", "udp://open.tracker.cl:1337/announce", "udp://tracker.bittor.pw:1337/announce", "udp://explodie.org:6969/announce"];
    if let StreamSource::Torrent { info_hash, announce, .. } = &mut s.source && announce.len() < 30 {
        let dht = format!("dht:{}", info_hash.iter().map(|b| format!("{b:02x}")).collect::<String>());
        if !announce.contains(&dht) { announce.push(dht); }
        for t in T { if !announce.iter().any(|a| a.ends_with(t)) { announce.push(format!("tracker:{t}")); } }
    }
}

pub fn set_lite(on: bool) { LITE.store(on, std::sync::atomic::Ordering::Relaxed) }
static LITE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
fn load(m: &Mpv, url: &str, start: f64, sound: &str) {
    // Nothing of the last file's choices is carried over, and no subtitle shows before one is chosen.
    m.set("aid", "auto");
    m.set("sid", "no");
    m.set("alang", sound);
    m.set("start", &if start > 0. { format!("{start:.1}") } else { "none".into() });
    // Fonts and covers inside the file would all be read before the first picture. Only styled subtitles need them.
    let lite = LITE.load(std::sync::atomic::Ordering::Relaxed) && url.starts_with("http://127.0.0.1");
    m.cmd(&["loadfile", &if lite { format!("{url}{}lite=1", if url.contains('?') { "&" } else { "?" }) } else { url.to_string() }]);
}

pub fn is_picture(codec: &str) -> bool { ["pgs", "dvd", "dvb", "xsub"].iter().any(|c| codec.contains(c)) }
/// mpv's position (100 is where the disc put it) and scale for our own height and size.
fn native_place(pos: f32, size: f32) -> (f32, f32) {
    let d = crate::subs::SubStyle::default();
    ((100. - (pos - d.pos) * 100.).clamp(0., 110.), (size / d.size).clamp(0.3, 4.))
}
fn tongue_of(country: &str) -> &'static str {
    match country.split(',').next().unwrap_or("").trim() {
        "United States" | "USA" | "United Kingdom" | "UK" | "Canada" | "Australia" | "Ireland" | "New Zealand" => "eng", "Japan" => "jpn", "South Korea" | "Korea" => "kor", "Turkey" | "Türkiye" => "tur",
        "Spain" | "Mexico" | "Argentina" | "Colombia" | "Chile" => "spa", "France" => "fre", "Germany" | "Austria" => "ger", "Italy" => "ita", "China" | "Hong Kong" | "Taiwan" => "chi", "Brazil" | "Portugal" => "por",
        "Egypt" | "Saudi Arabia" | "United Arab Emirates" | "Kuwait" | "Lebanon" | "Syria" | "Jordan" | "Iraq" | "Morocco" | "Tunisia" => "ara", "Russia" | "Soviet Union" => "rus",
        "Sweden" => "swe", "Denmark" => "dan", "Norway" => "nor", "Finland" => "fin", "Poland" => "pol", "Thailand" => "tha", "Iran" => "per", "Netherlands" => "dut", _ => "",
    }
}
/// Track to change to, when the one that is `on` is not what is wanted.
fn sound_track(all: &[&Track], on: &Track, want: &str) -> Option<i64> {
    let aside = |t: &Track| { let n = t.title.to_lowercase(); n.contains("comment") || n.contains("descri") };
    if same_lang(&on.lang, want) && !aside(on) { return None }
    let ru = |t: &Track| same_lang(&t.lang, "rus") || same_lang(&t.lang, "ukr");
    let find = |l: &str| all.iter().find(|t| same_lang(&t.lang, l) && !aside(t));
    if let Some(t) = find(want) { return Some(t.id) }
    // Not there: anything but a Russian dub.
    if ru(on) { find("eng").or_else(|| all.iter().find(|t| !ru(t) && !aside(t))).map(|t| t.id) } else { None }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_follow_the_style() {
        let d = crate::subs::SubStyle::default();
        assert_eq!(native_place(d.pos, d.size), (100., 1.));
        let (up, big) = native_place(d.pos + 0.2, d.size * 1.5);
        assert!((up - 80.).abs() < 0.01 && (big - 1.5).abs() < 0.01);
        assert!(is_picture("hdmv_pgs_subtitle") && is_picture("dvd_subtitle") && !is_picture("subrip") && !is_picture("ass"));
    }
    #[test]
    fn russian_is_left() {
        let t = |id, lang: &str, title: &str| Track { id, kind: "audio".into(), lang: lang.into(), title: title.into(), ..Default::default() };
        let v = [t(1, "rus", "LostFilm"), t(2, "eng", "Commentary"), t(3, "en", "Original")];
        let all: Vec<&Track> = v.iter().collect();
        assert_eq!(sound_track(&all, &v[0], "eng"), Some(3));
        assert_eq!(sound_track(&all, &v[0], ""), Some(3));
        assert_eq!(sound_track(&all, &v[0], "jpn"), Some(3));
        assert_eq!(sound_track(&all, &v[0], "rus"), None);
        assert_eq!(sound_track(&all, &v[2], "ara"), None);
        assert_eq!(sound_track(&all[..1], &v[0], "eng"), None);
    }
}

impl App {
    fn new_pl(&self, title: String) -> Pl {
        let now = Instant::now();
        Pl { phase: Phase::Find, visible: false, title, sub: String::new(), bg: None, logo: None, want: None, any: false, cur: None, queue: VecDeque::new(), tried: vec![], chosen: false, manual: false,
            since: now, begun: now, time: 0., dur: 0., cache: 0., paused: false, buffering: false, muted: false, tracks: vec![], speed: self.pl.as_ref().map_or(self.cfg.speed, |p| p.speed), scale: self.pl.as_ref().map_or(self.cfg.fit, |p| p.scale), sub_delay: 0.,
            menu: Menu::None, moved: now, sent: now, sub_done: false, sub_lang: None, next_closed: false, resume: 0., height: String::new(), seek_to: None,
            was_ready: false, stall: now, stalls: 0, jumped_at: now, cue: String::new(), seen: vec![], mark: None, sub_tab: 0, native: false, segs: Segs::default(), chapters: Segs::default(), zone: 0, lead: 0., skipped: 0, ahead: false, ahead_stream: false, jumped: false, early: false, own: None, ai: None, reader: None, fit: Default::default(), raw: String::new(), clicked: now, sub_warm: false, asking: false, panel: false, seasons: false, flow: None, flow_at: now, noted: false, placed: (-1., -1.), heard: false, at: 0., peers: 0, again: 0, again_at: None, stream_url: String::new() }
    }
    /// Sound languages to look for, the wanted one first: the setting, or else the title's own.
    fn sound(&self) -> String {
        let l = self.core.read().ctx.profile.settings.audio_language.clone();
        match l.as_deref().unwrap_or(self.made_in()) {
            "" => String::new(), "ara" => "ara,ar".into(), "eng" => "eng,en".into(), "jpn" => "jpn,ja".into(), "kor" => "kor,ko".into(), "tur" => "tur,tr".into(), "spa" => "spa,es".into(), "fre" => "fre,fra,fr".into(),
            "ger" => "ger,deu,de".into(), "ita" => "ita,it".into(), "chi" => "chi,zho,zh".into(), "hin" => "hin,hi".into(), "por" => "por,pt".into(), "rus" => "rus,ru".into(), o => o.into(),
        }
    }
    pub fn made_in(&self) -> &'static str { if self.origin.0 == self.det.id { self.origin.1 } else if ["kitsu:", "mal:", "anilist:", "anidb:"].iter().any(|k| self.det.id.starts_with(k)) { "jpn" } else { "" } }
    /// The language a title was made in, by its country.
    pub fn find_origin(&mut self) {
        if !self.det.ready || self.origin.0 == self.det.id || !self.det.id.starts_with("tt") { return }
        let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
        self.origin = (id.clone(), "");
        self.spawn(async move {
            let v: serde_json::Value = crate::env::cached_get(format!("https://v3-cinemeta.strem.io/meta/{ty}/{id}.json")).await.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let l = tongue_of(v["meta"]["country"].as_str().unwrap_or(""));
            Box::new(move |a: &mut App| if a.origin.0 == id { a.origin.1 = l; if !l.is_empty() { a.again_details(); } }) as Job
        });
    }
    /// Leaves a dub that the release put first, when the wanted sound is there too.
    fn pick_audio(&mut self) {
        let want = self.sound();
        let want = want.split(',').next().unwrap_or("");
        let Some(p) = &mut self.pl else { return };
        let all: Vec<&Track> = p.tracks.iter().filter(|t| t.kind == "audio").collect();
        let Some(on) = all.iter().find(|t| t.on) else { return };
        if p.heard { return }
        p.heard = true;
        if let Some(id) = sound_track(&all, on, want) && let Some(m) = &self.mpv { m.set("aid", &id.to_string()); }
    }
    /// The user wants another source: whatever was wrong with the last one, it does not come back by itself.
    pub fn switch_src(&mut self, s: Src) { self.change_src(s); if let Some(p) = &mut self.pl { p.chosen = true; } }
    /// Another source for what is playing, from the same second.
    pub fn change_src(&mut self, s: Src) {
        let Some(p) = &self.pl else { return };
        if p.plays(&s) { return self.menu(Menu::None) }
        let (at, want, clicked) = (p.place(), p.want.clone(), (!p.visible).then_some(p.clicked));
        self.core.send_to(CoreField::Player, Action::Unload);
        if let Some(m) = &self.mpv { m.cmd(&["stop"]); }
        crate::show_video(self, false);
        self.pre = None;
        self.play_from(s, want, at);
        if let (Some(p), Some(c)) = (&mut self.pl, clicked) { p.clicked = c; }
    }
    /// Subtitle track made of pictures instead of letters, as discs have them.
    fn picture_sub(&self) -> Option<&Track> { self.pl.as_ref()?.tracks.iter().find(|t| t.kind == "sub" && t.on && is_picture(&t.codec)) }
    /// Subtitles that the video engine draws follow the height and size of the others.
    fn place_native(&mut self) {
        let (pos, size) = (self.cfg.sub.pos, self.cfg.sub.size);
        let Some(p) = self.pl.as_mut().filter(|p| p.native && p.placed != (pos, size)) else { return };
        p.placed = (pos, size);
        let (at, scale) = native_place(pos, size);
        if let Some(m) = &self.mpv { m.set("sub-pos", &format!("{at:.1}")); m.set("sub-scale", &format!("{scale:.3}")); }
    }
    pub fn warm_mpv(&mut self) {
        self.mpv_idle = Instant::now();
        if self.mpv.is_some() || self.mpv_starting { return }
        let s = self.core.read().ctx.profile.settings.clone();
        let o: Vec<(&str, String)> = vec![
            ("vo", "gpu-next,gpu".into()), ("gpu-api", "d3d11".into()), ("profile", if self.cfg.fine { "high-quality" } else { "fast" }.into()),
            ("hwdec", if s.hardware_decoding { "auto-safe" } else { "no" }.into()),
            ("terminal", "no".into()), ("osc", "no".into()), ("osd-level", "0".into()), ("input-default-bindings", "no".into()), ("input-vo-keyboard", "no".into()), ("input-cursor", "no".into()),
            ("idle", "yes".into()), ("keep-open", "no".into()), ("audio-client-name", "Rustemio".into()), ("ytdl", "no".into()),
            // Start on the first decodable data instead of filling a buffer first.
            ("cache", "yes".into()), ("cache-pause-initial", "no".into()), ("cache-pause-wait", "1".into()), ("demuxer-max-bytes", format!("{}MiB", self.cfg.buffer)), ("demuxer-max-back-bytes", "20MiB".into()),
            ("network-timeout", "45".into()), ("volume-max", self.cfg.vol_max.to_string()), ("volume", self.cfg.volume.to_string()),
            ("slang", String::new()), ("subs-fallback", "no".into()), ("subs-fallback-forced", "no".into()), ("sid", "no".into()), ("sub-auto", "no".into()),
            ("sub-font", "thmanyah serif display".into()), ("sub-bold", if s.subtitles_bold { "yes" } else { "no" }.into()), ("sub-visibility", "no".into()), ("sub-border-size", "2.4".into()), ("sub-font-size", (s.subtitles_size as f32 * 0.42).to_string()),
            ("sub-color", s.subtitles_text_color.chars().take(7).collect()), ("sub-pos", (100 - s.subtitles_offset.min(40)).to_string()),
            ("sub-back-color", argb(&s.subtitles_background_color)), ("audio-channels", if s.surround_sound { "auto" } else { "auto-safe" }.into()),
            ("audio-spdif", if s.audio_passthrough { "ac3,eac3,dts,dts-hd,truehd" } else { "" }.into()),
            ("sub-ass-override", if s.ass_subtitles_styling { "no" } else { "scale" }.into()),
        ];
        let mut o = o;
        if self.cfg.smooth && !self.cfg.fine { o.extend([("deband", "yes".to_string()), ("deband-iterations", "1".into()), ("deband-threshold", "40".into()), ("deband-grain", "10".into())]); }
        if self.cfg.even { o.push(("af", "lavfi=[dynaudnorm=f=250:g=15:p=0.9:m=8]".into())); }
        if !matches!(s.subtitles_background_color.get(7..), Some("00")) { o.push(("sub-border-style", "background-box".into())); }
        if let Ok(f) = std::env::var("RUSTEMIO_MPV_LOG") { o.push(("log-file", f)); }
        self.mpv_starting = true;
        let (wid, tx) = (self.video.0 as isize, self.tx.clone());
        std::thread::spawn(move || {
            let at = Instant::now();
            let result = Mpv::new(wid, &o);
            crate::env::note(&format!("video engine initialized in {} ms", at.elapsed().as_millis()));
            let _ = tx.send(Box::new(move |a: &mut App| {
                a.mpv_starting = false;
                match result {
                    Ok(m) => { a.mpv = Some(m); a.film_glass = None; a.glass_loaded = false; a.over_sent.clear(); }
                    Err(e) => if let Some(p) = &mut a.pl { p.phase = Phase::Failed(e); }
                }
            }) as Job);
            crate::env::wake();
        });
    }
    /// Best source of this title/episode, chosen automatically.
    pub fn play(&mut self, video: Option<String>) {
        if self.cfg.ask_src && !self.keeps() { return self.ask_source(video) }
        self.play_best(video);
    }
    /// Opens the list of sources instead of taking the best one.
    fn ask_source(&mut self, video: Option<String>) {
        self.close_player();
        self.page = Page::Details;
        match video.or_else(|| (self.det.ty != "movie").then(|| self.next_ep()).flatten()) { Some(v) => self.pick_source(&v), None => self.show_src = true }
    }
    fn play_best(&mut self, video: Option<String>) {
        let video = video.or_else(|| (self.det.ty == "movie").then(|| self.det.id.clone()));
        let mut p = self.new_pl(self.det.name.clone());
        eprintln!("play {video:?}, prepared {:?}, showing {:?}", self.pre.as_ref().map(|x| (&x.video, x.dead, x.url.is_some())), self.det.video);
        // What was being prepared of another title must not share the line any longer.
        if self.race.as_ref().is_some_and(|r| video.as_ref().is_some_and(|v| *v != r.video)) { self.race_end(None); self.stop_pre(); }
        p.want = video;
        p.any = true;
        p.manual = self.keeps();
        self.pl = Some(p);
        if self.cfg.torrents { let _ = self.server.ensure(self.cfg.torrent); }
        self.warm_mpv();
        self.dirty = true;
    }
    pub fn play_src(&mut self, s: Src) {
        if s.res > 0 && self.cfg.picked != s.res { self.cfg.picked = s.res; self.save_cfg(); }
        let v = self.det.video.clone(); self.play_from(s, v, 0.);
        if let Some(p) = &mut self.pl { p.chosen = true; }
    }
    /// Plays one source, from second `at` or from where the title was left.
    pub fn play_from(&mut self, mut s: Src, video: Option<String>, at: f64) {
        if self.race.as_ref().is_some_and(|r| Some(&r.video) == video.as_ref()) { self.race_park(Some(&s.stream), Some(s.res)); } else { self.race_end(Some(&s.stream)); }
        let start = if at > 5. { at - 3. } else if at > 0. { 0. } else { video.as_deref().map_or(0., |v| self.resume_secs(v)) };
        let mut p = self.new_pl(self.det.name.clone());
        p.want = video.clone();
        p.manual = true;
        p.at = at;
        self.pl = Some(p);
        self.warm_mpv();
        add_trackers(&mut s.stream);
        // The file is opened at once instead of after the core has looked it up, unless it stands ready already.
        if self.mpv.is_some() && let Some(u) = self.server.url().and_then(|b| torrent_url(&b, &s.stream)) && !self.pre.as_ref().is_some_and(|x| !x.dead && x.url.as_ref() == Some(&u) && (x.start - start).abs() < 10.) {
            self.race_warm(&s.stream, start);
            let sound = self.sound();
            if let Some(m) = &self.mpv { m.set("pause", "yes"); load(m, &u, start, &sound); }
            self.pre = Some(Pre { video: video.unwrap_or_default(), src: s.clone(), queue: VecDeque::new(), url: Some(u), start, evs: vec![], dead: false, at: Instant::now() });
        }
        self.begin(s);
    }
    pub fn play_raw(&mut self, stream: Stream, title: String) {
        self.race_end(None);
        self.pl = Some(self.new_pl(title.clone()));
        self.warm_mpv();
        self.begin(Src { stream, req: None, addon: String::new(), title, desc: String::new(), score: 0., playable: true, res: 0, tongue: 0, thin: false });
        if let Some(p) = &mut self.pl { p.manual = true; }
    }
    /// Sources of `video`, best first, once waiting longer is not worth it.
    fn choose(&mut self, video: &str, wait: u128) -> Option<VecDeque<Src>> {
        if self.det.video.as_deref() != Some(video) { return None }
        let done = self.det.pending == 0 && self.det.addons_asked > 0;
        let same = if self.cfg.same_src { self.same_source(video).filter(|s| s.0 > 1 || done) } else { None };
        if self.keeps() { return same.map(|s| [s.1].into()) }
        let mut q: VecDeque<Src> = self.lineup().into();
        let mut first = q.front()?.score;
        // The torrent that just played holds the other episodes too, and its peers are still connected.
        if let Some(h) = &self.last_hash && let Some(s) = self.det.srcs.iter().find(|s| s.playable && crate::race::hash_of(&s.stream).as_ref() == Some(h) && self.fits(s) && s.tongue >= 0 && !s.thin) {
            let s = Src { score: 1100., ..s.clone() };
            q.retain(|x| x.stream.source != s.stream.source);
            q.push_front(s);
            first = 1000.;
        }
        if let Some((3, s)) = same.filter(|s| self.fits(&s.1) && (!s.1.thin || self.played.get(&self.det.id).is_some_and(|l| l.video == video))) {
            let s = Src { score: 1200., ..s };
            q.retain(|x| x.stream.source != s.stream.source);
            q.push_front(s);
            first = 1000.;
        }
        if self.srcs_at.as_ref().is_none_or(|s| s.0 != video) { self.srcs_at = Some((video.into(), Instant::now())); }
        // Torrents are tried from the first answer on; what the slower add-ons bring joins them, and the race waits for the better ones.
        let wait = if self.cfg.torrents && needs_server(&q.front()?.stream) { 0 } else { wait };
        // 4K was asked for and has not turned up yet: slower add-ons get a little longer.
        let wait = if wait > 0 && self.want_quality() >= 2160 && !self.det.srcs.iter().any(|s| s.playable && s.res >= 2160) { wait.max(3000) } else { wait };
        (done || first > 850. || self.srcs_at.as_ref().is_some_and(|s| s.1.elapsed().as_millis() >= wait)).then_some(q)
    }
    /// The pointer rests on something that would play `video`.
    pub fn intend(&mut self, video: &str) { if self.intent.as_ref().is_none_or(|i| i.0 != video) { self.intent = Some((video.into(), Instant::now())); } }
    /// The pointer rests on a card that resumes `video`.
    pub fn rest_on(&mut self, ty: &str, id: &str, video: &str) {
        if !id.starts_with("tmdb:") && self.resting.as_ref().is_none_or(|c| c.1 != id) { self.resting = Some((ty.into(), id.into(), video.into(), Instant::now())); }
    }
    pub fn drop_pre(&mut self) {
        self.race_end(None);
        self.stop_pre();
    }
    fn stop_pre(&mut self) {
        if let Some(x) = self.pre.take() && x.url.is_some() && let Some(m) = &self.mpv { m.cmd(&["stop"]); self.mpv_idle = Instant::now(); self.in_use(None, false); }
    }
    /// Opens the likely episode ahead of the click, so playing it only has to reveal the picture.
    pub fn tick_preload(&mut self) {
        if self.pl.is_some() { return }
        if self.page == Page::Details { self.resting = None; }
        // A continue-watching card under the pointer counts as well: a click on it plays at once.
        let ask = self.cfg.ask_src;
        let card = self.resting.clone().filter(|c| !ask && self.page == Page::Home && c.3.elapsed().as_millis() > 180).map(|c| (c.0, c.1, Some(c.2)));
        // Any other card the pointer stays on: what its play button would start is prepared before the page opens.
        let card = if self.page == Page::Details { None } else { self.hovered().filter(|h| card.as_ref().is_none_or(|c| c.1 != h.1)).or(card).or_else(|| self.likely()) };
        if (self.page != Page::Details && card.is_none()) || self.cfg.preload == 0 { self.drop_pre(); self.intent = None; return }
        if let Some((ty, id, v)) = &card && (self.det.id != *id || v.is_some() && self.det.video != *v) { self.load_details(ty, id, v.clone()); return }
        if !self.det.ready { return }
        let on_card = card.is_some();
        let hovered = card.and_then(|c| c.2).or_else(|| self.intent.as_ref().filter(|i| i.1.elapsed().as_millis() > 100).map(|i| i.0.clone()));
        let main = if self.det.eps.is_empty() { Some(self.det.id.clone()) } else { self.next_ep() };
        // With the list of sources open, the sources in it are what will be clicked.
        let listed = self.det.video.clone().filter(|_| ask && self.show_src);
        let Some(want) = listed.or(hovered.clone()).or(main.filter(|_| on_card || self.cfg.preload == 2)) else { return };
        if self.det.video.as_ref() != Some(&want) {
            if self.show_src { return } // the list on screen belongs to another episode
            let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
            self.load_details(&ty, &id, Some(want));
            return;
        }
        if self.pre.as_ref().is_none_or(|x| x.video != want) {
            let Some(mut q) = self.choose(&want, 500) else { return };
            self.stop_pre();
            // Loading the engine takes a moment too; it happens while the sources are being tried.
            self.warm_mpv();
            self.race_for(&want, q.clone());
            let mut src = q.pop_front().unwrap();
            add_trackers(&mut src.stream);
            let start = self.resume_secs(&want);
            self.pre = Some(Pre { video: want.clone(), src, queue: q, url: None, start, evs: vec![], dead: false, at: Instant::now() });
        }
        let x = self.pre.as_ref().unwrap();
        if x.dead { return }
        // An idle connection would be cut by the other side sooner or later.
        if x.at.elapsed().as_secs() > 150 { self.drop_pre(); return self.dead_pre(want) }
        let shown = x.evs.iter().any(|e| matches!(e, Ev::Restart));
        if shown { return }
        if x.url.is_some() || needs_server(&x.src.stream) {
            // Torrents: whichever delivers first. Links: replaced only when they lag behind.
            if x.url.is_some() && (needs_server(&x.src.stream) || x.at.elapsed().as_secs() < 4) { return }
            let grace = self.cfg.pick as u128;
            match self.race_winner(&want, grace) {
                Some((s, rest)) => if let Some(x) = &mut self.pre { x.src = s; x.queue = rest; }
                None => { if self.race_lost(&want) && x.url.is_none() { self.dead_pre(want); } return }
            }
        }
        let x = self.pre.as_ref().unwrap();
        let (s, start) = (x.src.clone(), x.start);
        let url = match &s.stream.source {
            StreamSource::Url { url } if !needs_server(&s.stream) => url.to_string(),
            _ => match self.server.url().and_then(|b| torrent_url(&b, &s.stream)) { Some(u) => u, None => return },
        };
        self.warm_mpv();
        if self.mpv.is_none() { return; }
        let sound = self.sound();
        if let Some(m) = &self.mpv {
            m.set("demuxer-max-bytes", "16MiB");
            m.set("pause", "yes");
            load(m, &url, start, &sound);
        }
        self.in_use(Some(&s.stream), false);
        if let Some(x) = &mut self.pre { x.url = Some(url); x.evs.clear(); }
    }
    /// Remembers that `video` was tried, so it is not opened over and over.
    fn dead_pre(&mut self, video: String) {
        if let Some(src) = self.det.srcs.first().cloned() { self.pre = Some(Pre { video, src, queue: VecDeque::new(), url: None, start: 0., evs: vec![], dead: true, at: Instant::now() }); }
    }
    fn pre_event(&mut self, e: Ev) {
        let Some(x) = self.pre.as_mut().filter(|x| x.url.is_some()) else { return };
        match &e {
            Ev::End { .. } => {
                x.url = None;
                let s = x.src.stream.clone();
                match x.queue.pop_front() { Some(mut s) => { add_trackers(&mut s.stream); x.src = s; } None => x.dead = true }
                self.race_drop(&s);
                return;
            }
            Ev::Text(k, _) if k == "pause" || k == "paused-for-cache" => return,
            Ev::Text(k, _) => x.evs.retain(|o| !matches!(o, Ev::Text(j, _) if j == k)),
            Ev::Num(k, _) => x.evs.retain(|o| !matches!(o, Ev::Num(j, _) if j == k)),
            Ev::Restart => eprintln!("prepared in {} ms", x.at.elapsed().as_millis()),
        }
        let first = matches!(e, Ev::Restart).then(|| x.src.stream.clone());
        x.evs.push(e);
        if let Some(s) = first {
            self.in_reserve(&s);
            // While the user is choosing, the others stay connected too.
            if self.cfg.ask_src && !self.keeps() { return }
            self.race_park(Some(&s), None); self.last_hash = crate::race::hash_of(&s); }
    }
    fn begin(&mut self, mut s: Src) {
        add_trackers(&mut s.stream);
        if let StreamSource::External { external_url: Some(u), .. } = &s.stream.source { crate::open_url(u.as_str()); self.close_player(); return }
        self.warm_stop(&s.stream);
        self.in_use(Some(&s.stream), true);
        let server = needs_server(&s.stream);
        if self.cfg.torrents != server { self.cfg.torrents = server; self.save_cfg(); }
        if server && let Err(e) = self.server.ensure(self.cfg.torrent) { if let Some(p) = &mut self.pl { p.phase = Phase::Failed(e); } return }
        let Some(p) = &mut self.pl else { return };
        p.tried.push(s.stream.clone());
        p.cur = Some(s);
        p.phase = Phase::Server;
        p.since = Instant::now();
        (p.time, p.dur, p.cache, p.sub_done, p.next_closed) = (0., 0., 0., false, false);
        (p.segs, p.chapters, p.zone, p.skipped, p.mark, p.ahead, p.native) = (Segs::default(), Segs::default(), 0, 0, None, false, false);
        p.early = false;
        p.noted = false;
        p.heard = false;
        p.jumped = false;
        let (speed, fit) = (p.speed, p.scale);
        (p.cue, p.seen, p.sub_delay) = (String::new(), vec![], 0.);
        (p.own, p.sub_warm, p.asking) = (None, false, false);
        p.ai = None;
        p.reader = None;
        p.fit = Default::default();
        p.raw.clear();
        (p.flow, p.flow_at) = (None, Instant::now());
        p.lead = self.core.read().ctx.profile.settings.next_video_notification_duration as f64 / 1000.;
        p.tracks.clear();
        if let Some(m) = &self.mpv { m.set("cache-pause-wait", "1"); m.set("sub-delay", &self.cfg.sub_shift.to_string()); m.set("sub-visibility", "no"); m.set("speed", &speed.to_string()); }
        self.fit(fit);
    }
    /// Opens the same source again where it stood.
    pub fn reopen(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if !p.cur.as_ref().is_some_and(|c| needs_server(&c.stream)) || matches!(p.phase, Phase::Find | Phase::Failed(_)) { return }
        if p.visible && p.time > 3. { p.at = p.time; }
        (p.visible, p.phase, p.again_at) = (false, Phase::Url, Some(Instant::now()));
        self.core.send_to(CoreField::Player, Action::Unload);
        if let Some(m) = &self.mpv { m.cmd(&["stop"]); }
        crate::show_video(self, false);
        self.dirty = true;
    }
    fn load_core_player(&mut self) {
        let Some(p) = &mut self.pl else { return };
        let Some(s) = p.cur.clone() else { return };
        p.phase = Phase::Url;
        let video = p.want.clone();
        if needs_server(&s.stream) && let Some(u) = self.server.url().and_then(|u| url::Url::parse(&u).ok())
            && self.core.read().ctx.profile.settings.streaming_server_url != u { self.settings(|x| x.streaming_server_url = u); }
        let meta_request = s.req.is_some().then(|| self.det.meta_req.clone()).flatten();
        let subtitles_path = video.map(|v| ResourcePath::without_extra("subtitles", &self.det.ty, &v));
        self.core.send_to(CoreField::Player, Action::Load(ActionLoad::Player(Box::new(Selected { stream: s.stream, stream_request: s.req, meta_request, subtitles_path }))));
    }
    fn fail(&mut self, why: String) {
        let auto = self.cfg.auto_fallback;
        let Some(p) = &mut self.pl else { return };
        eprintln!("source failed: {why}");
        // A torrent picked by hand is mostly just slow. What has come in is kept, so opening it again gets further.
        if p.manual && p.again < 3 && p.cur.as_ref().is_some_and(|c| needs_server(&c.stream)) {
            p.again += 1;
            p.again_at = Some(Instant::now());
            p.visible = false;
            p.phase = Phase::Url;
            self.core.send_to(CoreField::Player, Action::Unload);
            if let Some(m) = &self.mpv { m.cmd(&["stop"]); }
            crate::show_video(self, false);
            self.dirty = true;
            return;
        }
        p.again_at = None;
        let why = if is_arabic(&why) { why } else { "تعذّر فتح هذا المصدر".to_string() };
        p.visible = false;
        if auto && !p.manual && let (Some(w), Some(c)) = (p.want.clone(), p.cur.as_ref().map(|c| c.stream.clone())) && self.race.is_some() {
            self.race_drop(&c);
            if !self.race_lost(&w) { if let Some(p) = &mut self.pl { p.phase = Phase::Find; p.since = Instant::now(); } self.dirty = true; return }
        }
        let Some(p) = &mut self.pl else { return };
        if auto && !p.manual && let Some(n) = p.queue.pop_front() { self.begin(n); return }
        p.phase = Phase::Failed(why);
        self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::PlaybackFailed));
    }
    pub fn close_player(&mut self) {
        if self.pl.take().is_none() { return }
        if self.discord_last.take().is_some() { self.discord.clear(); }
        if std::mem::take(&mut self.full_ours) && self.fullscreen.is_some() { crate::toggle_fullscreen(self); }
        self.race_park(None, None);
        self.in_use(None, false);
        self.pre = None;
        self.focus = None;
        // First, so that the place in the film is kept even if the player should hang.
        self.core.send_to(CoreField::Player, Action::Unload);
        if let Some(m) = &self.mpv { m.cmd(&["stop"]); m.set("pause", "no"); }
        self.mpv_idle = Instant::now();
        self.server.last_used = Some(Instant::now());
        crate::show_video(self, false);
        self.dirty = true;
    }
    pub fn play_next(&mut self) {
        let (next, prepared) = {
            let c = self.core.read();
            let req = c.player.next_streams.as_ref().map(|r| r.request.clone());
            (c.player.next_video.clone(), c.player.next_stream.clone().zip(req))
        };
        let Some(v) = next else { return };
        let preferred = self.want_quality();
        let prepared = prepared.filter(|(stream, _)| {
            let (rank, playable) = score(stream, preferred);
            let res = crate::app::lines_of(stream);
            playable && res == preferred && rank > 300.
        });
        let reuse = prepared.as_ref().map(|(stream, _)| stream)
            .filter(|stream| needs_server(stream))
            .or_else(|| self.pl.as_ref().and_then(Pl::source).map(|s| &s.stream)).cloned();
        self.race_end(reuse.as_ref());
        self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::NextVideo));
        if let Some(m) = &self.mpv { m.cmd(&["stop"]); }
        crate::show_video(self, false);
        if let Some(e) = self.det.eps.iter().find(|e| e.id == v.id) { self.season = e.season; }
        self.play_best(Some(v.id.clone()));
        let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
        self.load_details(&ty, &id, Some(v.id));
        self.pre = None;
        // The addon's own pick for the next episode goes first, but it has to win like any other torrent.
        if let Some((stream, req)) = prepared {
            let link = !needs_server(&stream);
            let s = Src { title: stream.name.clone().unwrap_or_default(), res: crate::app::lines_of(&stream), stream, req: Some(req), addon: String::new(), desc: String::new(), score: 900., playable: true, tongue: 0, thin: false };
            if let Some(v) = self.pl.as_ref().and_then(|p| p.want.clone()) { self.race_for(&v, [s.clone()]); }
            if link { self.begin(s); }
        }
    }

    /// Goes from the running episode straight to another one.
    fn switch_to(&mut self, video: String) {
        if self.pl.as_ref().is_some_and(|p| p.want.as_ref() == Some(&video)) { return self.set_panel(false) }
        if self.cfg.ask_src && !self.keeps() { return self.play(Some(video)) }
        self.core.send_to(CoreField::Player, Action::Unload);
        if let Some(m) = &self.mpv { m.cmd(&["stop"]); }
        crate::show_video(self, false);
        self.play_best(Some(video.clone()));
        let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
        self.load_details(&ty, &id, Some(video));
        self.pre = None;
        self.race_end(None);
    }
    fn set_panel(&mut self, on: bool) {
        if self.det.eps.is_empty() { return }
        // Opens on the season being watched.
        let cur = self.pl.as_ref().and_then(|p| p.want.clone());
        if on && let Some(e) = self.det.eps.iter().find(|e| Some(&e.id) == cur.as_ref()) { self.season = e.season; self.scrolls.remove("panel"); }
        if let Some(p) = &mut self.pl { (p.panel, p.seasons, p.menu, p.moved) = (on, false, Menu::None, Instant::now()); }
        self.dirty = true;
    }

    pub fn tick_player(&mut self) {
        if self.pl.is_some() && self.mpv.is_none() {
            if !self.pl.as_ref().is_some_and(|p| matches!(p.phase, Phase::Failed(_))) { self.warm_mpv(); }
            return;
        }
        let sound = self.sound();
        // mpv events
        let evs: Vec<Ev> = self.mpv.as_ref().map(|m| m.rx.try_iter().collect()).unwrap_or_default();
        for e in evs { self.on_mpv(e); }
        let seen = self.pl.as_mut().filter(|p| p.visible && !p.noted).and_then(|p| { p.noted = true; Some((p.want.clone()?, p.cur.clone().filter(|c| c.req.is_some())?)) });
        if let Some((v, s)) = seen { self.remember(&v, &s); }
        let next = self.next_ep();
        let logo = self.pl.as_ref().filter(|p| !p.visible).and_then(|_| self.logo_of(&self.det.ty, &self.det.id, self.det.logo.as_ref())).flatten();
        let Some(p) = &mut self.pl else { return };
        // Keep heading in step with what loads.
        if p.cur.as_ref().is_none_or(|c| c.req.is_some()) {
            let ar = self.cfg.arabic.then(|| crate::ar::get(&self.det.ty, &self.det.id)).flatten().flatten();
            p.title = ar.as_ref().map(|a| a.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| self.det.name.clone());
            p.bg = self.det.bg.clone();
            p.logo = logo;
            if let Some(e) = p.want.as_ref().and_then(|w| self.det.eps.iter().find(|e| e.id == *w)) {
                let n = crate::ar::episodes(&self.det.id).get(&e.id).map(|a| a.name.clone()).filter(|_| self.cfg.arabic).unwrap_or_else(|| e.name.clone());
                p.sub = crate::lang::pick(format!("الموسم {} · الحلقة {} · {n}", e.season, e.ep), format!("Season {} · Episode {} · {n}", e.season, e.ep));
            }
        }
        if let Some(t) = p.again_at {
            // The core needs a moment to let go of the last attempt.
            if t.elapsed().as_millis() < if p.again > 0 { 1500 } else { 300 } { return }
            p.again_at = None;
            if let Some(s) = p.cur.clone() { self.begin(s); }
            return;
        }
        let (cur, want) = (p.cur.as_ref().map(|c| c.stream.source.clone()), p.want.clone().unwrap_or_default());
        // Another source is ready while this one is still opening.
        let behind = !p.manual && matches!(p.phase, Phase::Url | Phase::Open) && self.race_other(&want, cur.as_ref());
        let quality = self.want_quality();
        let Some(p) = &mut self.pl else { return };
        match p.phase.clone() {
            Phase::Find => {
                if self.det.failed { p.phase = Phase::Failed("تعذّر تحميل بيانات هذا العنوان".into()); self.dirty = true; return }
                if p.want.is_none() {
                    if self.det.ty == "movie" { p.want = Some(self.det.id.clone()); }
                    else if self.det.ready { p.want = Some(if self.det.eps.is_empty() { self.det.id.clone() } else { next.unwrap_or_default() }); }
                    else { return }
                }
                let Some(p) = &mut self.pl else { return };
                let want = p.want.clone();
                if self.det.video != want {
                    let (ty, id) = (self.det.ty.clone(), self.det.id.clone());
                    self.load_details(&ty, &id, want);
                    return;
                }
                // Last time's source is gone: the user picks another.
                if self.keeps() && self.det.pending == 0 && self.det.addons_asked > 0 && want.as_deref().is_some_and(|w| self.same_source(w).is_none()) {
                    self.say("المصدر السابق ما عاد متوفر، اختر غيره");
                    return self.ask_source(want);
                }
                // Already prepared while the page was open.
                let ready = self.pre.as_ref()
                    .filter(|x| !x.dead && x.url.is_some() && Some(&x.video) == want.as_ref() && self.auto_resolution(&self.det.ty, &self.det.id, x.src.res))
                    .map(|x| { let mut q = x.queue.clone(); q.retain(|s| self.auto_resolution(&self.det.ty, &self.det.id, s.res)); q.push_front(x.src.clone()); q });
                let (w, pick) = (want.unwrap_or_default(), self.cfg.pick as u128);
                let mut start = ready;
                if start.is_none() && !self.racing(&w) && let Some(q) = self.choose(&w, pick) {
                    self.race_for(&w, q.clone());
                    // A direct link opens at once, with the race running behind it.
                    if !needs_server(&q[0].stream) { start = Some(q); }
                }
                if start.is_none() && let Some((s, mut rest)) = self.race_winner(&w, pick) {
                    // The file is opened right away, while the core is still looking the source up.
                    self.warm_mpv();
                    let url = match &s.stream.source { StreamSource::Url { url } if !needs_server(&s.stream) => Some(url.to_string()), _ => self.server.url().and_then(|b| torrent_url(&b, &s.stream)) };
                    let at = self.resume_secs(&w);
                    if let (Some(m), Some(u)) = (&self.mpv, &url) { m.set("pause", "yes"); load(m, u, at, &self.sound()); }
                    self.pre = Some(Pre { video: w.clone(), src: s.clone(), queue: VecDeque::new(), url, start: at, evs: vec![], dead: false, at: Instant::now() });
                    rest.push_front(s);
                    start = Some(rest);
                }
                if let Some(mut q) = start {
                    let first = q.pop_front().unwrap();
                    if let Some(p) = &mut self.pl { p.queue = q; }
                    self.begin(first);
                    self.tick_player();
                    return;
                }
                if self.racing(&w) {
                    if self.race_lost(&w) && let Some(p) = &mut self.pl { p.phase = Phase::Failed("المصادر المتوفرة ما فيها أحد يشارك الملف الآن. جرّب مصدرًا ثانيًا".into()); self.dirty = true; }
                    return;
                }
                let done = self.det.pending == 0 && self.det.addons_asked > 0;
                let playable = self.det.srcs.iter().any(|s| s.playable);
                let none = !self.det.srcs.iter().any(|s| s.playable && self.auto_resolution(&self.det.ty, &self.det.id, s.res));
                let Some(p) = &mut self.pl else { return };
                if none && ((done && self.det.ready) || p.since.elapsed().as_secs() > 25) {
                    p.phase = Phase::Failed(if playable { "المصادر المتاحة أعلى من جودة الأنمي المحددة. اختر مصدرًا يدويًا أو غيّر الجودة" } else { "ما لقينا مصدر تشغيل. ثبّت إضافة مصادر من صفحة الإضافات" }.into());
                    self.dirty = true;
                }
            }
            Phase::Server => {
                let need = p.cur.as_ref().is_some_and(|c| needs_server(&c.stream));
                if !need || self.server.url().is_some() { self.load_core_player(); self.tick_player(); }
                else if p.since.elapsed().as_secs() > 20 { p.phase = Phase::Failed("خادم التورنت ما اشتغل".into()); self.dirty = true; }
            }
            Phase::Url => {
                let (url, offset) = {
                    let c = self.core.read();
                    let url = match &c.player.stream { Some(Loadable::Ready((u, _))) => Some(Ok(u.streaming_url.as_ref().map(|u| u.to_string()))), Some(Loadable::Err(e)) => Some(Err(e.message())), _ => None };
                    let off = c.player.library_item.as_ref().filter(|l| l.state.video_id == p.want || self.det.ty == "movie").map(|l| (l.state.time_offset, l.state.duration)).unwrap_or_default();
                    (url, if off.1 > 0 && off.0 * 100 / off.1 >= 95 { 0. } else { off.0 as f64 / 1000. })
                };
                match url {
                    Some(Ok(Some(u))) => {
                        p.stream_url = u.clone();
                        if p.at > 0. { p.resume = p.at; } else if p.resume > 0. && offset == 0. { } else { p.resume = offset; }
                        eprintln!("url ready after {} ms", p.begun.elapsed().as_millis());
                        p.phase = Phase::Open;
                        p.since = Instant::now();
                        let start = if p.resume > 5. { p.resume - 3. } else { 0. };
                        let pre = self.pre.take().filter(|x| !x.dead && x.url.as_deref() == Some(&u) && (x.start - start).abs() < 10.);
                        let cold = pre.is_none();
                        if let Some(m) = &self.mpv {
                            // 80 MB are but seven seconds of a heavy 4K film.
                            let room = if p.source().is_some_and(|s| s.res >= 2160) { (self.cfg.buffer * 3).min(400).max(self.cfg.buffer) } else { self.cfg.buffer };
                            m.set("demuxer-max-bytes", &format!("{room}MiB"));
                            if pre.is_none() { load(m, &u, start, &sound); }
                            m.set("pause", "no");
                        }
                        // The core only asks addons for subtitles once it knows the file.
                        let h = p.cur.as_ref().map(|c| c.stream.behavior_hints.clone()).unwrap_or_default();
                        let video_params = Some(VideoParams { hash: h.video_hash, size: h.video_size, filename: h.filename, embedded_subtitle_signature: None, fps_milli: None });
                        self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::VideoParamsChanged { video_params }));
                        crate::show_video(self, true);
                        let early = self.pl.as_ref().is_some_and(|p| p.early) && pre.is_some();
                        if let Some(x) = pre { eprintln!("was prepared"); if let Some(p) = &mut self.pl { p.was_ready = true; } for e in x.evs { self.on_mpv(e); } }
                        if early { self.on_mpv(Ev::Restart); }
                        if let Some(s) = self.pl.as_ref().filter(|p| cold && p.manual && p.phase == Phase::Open).and_then(|p| p.cur.as_ref()).map(|c| c.stream.clone()) { self.race_warm(&s, start); }
                    }
                    Some(Ok(None)) => self.fail("هذا المصدر ما يدعم التشغيل المباشر".into()),
                    Some(Err(e)) => self.fail(e),
                    None if p.since.elapsed().as_secs() > if behind { 4 } else if p.manual { 45 } else { 12 } => self.fail("انتهت مهلة تجهيز المصدر".into()),
                    None => {}
                }
            }
            Phase::Open => {
                self.server.last_used = Some(Instant::now());
                let link = p.cur.as_ref().is_some_and(|c| matches!(c.stream.source, StreamSource::Url { .. }));
                // Once the length is known the picture is about to appear.
                // One that is really coming in is left alone: starting over with another costs more. So does changing again and again.
                let slow = p.flow.is_some_and(|f| f < 250e3);
                // 4K needs more before its first picture.
                let big = quality >= 2160 && p.cur.as_ref().is_some_and(|c| c.res >= 2160);
                let turn = p.tried.len().clamp(1, 3) as u128;
                let limit = match (behind, slow) { (true, true) => 2500 * turn, (true, false) => 6500 * turn, _ if link => 9000, _ => 15000 } * if big { 2 } else { 1 };
                if !link && p.flow_at.elapsed().as_millis() > 280 && let (Some(b), Some(h)) = (self.server.url(), p.cur.as_ref().and_then(|c| crate::race::hash_of(&c.stream))) {
                    p.flow_at = Instant::now();
                    crate::race::ask_flow(b, h, self.tx.clone());
                }
                let Some(p) = &mut self.pl else { return };
                if p.since.elapsed().as_millis() > limit && (behind || !p.queue.is_empty()) && !p.manual { self.fail("المصدر بطيء".into()); }
            }
            Phase::Playing => {
                self.server.last_used = Some(Instant::now());
                if p.sent.elapsed().as_millis() > 1000 && !p.paused && p.dur > 0. {
                    p.sent = Instant::now();
                    let (time, duration) = ((p.time * 1000.) as u64, (p.dur * 1000.) as u64);
                    self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::TimeChanged { time, duration, device: "mpv".into() }));
                }
                if (p.buffering || p.seek_to.is_some()) && p.flow_at.elapsed().as_millis() > 600 && let (Some(b), Some(h)) = (self.server.url(), p.current()) { p.flow_at = Instant::now(); crate::race::ask_flow(b, h, self.tx.clone()); }
                self.auto_subs();
                self.tick_reader();
                self.tick_fit();
                self.tick_ai();
            }
            Phase::Failed(_) => {}
        }
    }
    /// Picks the preferred subtitle language: embedded first, then the first addon result.
    fn auto_subs(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if p.ai.is_some() { return }
        if p.sub_done && !p.sub_warm && p.time > 4. && !self.core.read().player.subtitles.iter().any(|r| matches!(r.content, Some(Loadable::Loading))) {
            p.sub_warm = true;
            let lang = p.tracks.iter().find(|t| t.kind == "sub" && t.on && t.ext.is_none()).map(|t| t.lang.clone());
            if let Some((u, _)) = lang.and_then(|l| self.sub_files(&l).into_iter().next()) { self.load_cues(&u); }
            return;
        }
        if p.sub_done || p.tracks.is_empty() { return }
        if let Some((u, code)) = self.pick_sub() { self.use_sub(u, code); }
    }
    /// Takes a fitting embedded track at once; an add-on's file is handed back.
    fn pick_sub(&mut self) -> Option<(String, String)> {
        let ai = self.ai_track().is_some();
        let p = self.pl.as_mut()?;
        let c = self.core.read();
        let s = &c.ctx.profile.settings;
        if !s.subtitles_auto_select || s.subtitles_language.is_none() { p.sub_done = true; return None }
        let loading = c.player.subtitles.iter().any(|r| matches!(r.content, Some(Loadable::Loading)));
        // Down the user's list. One that is still answering is waited for before the next gets its turn, but not forever.
        let places = order_subs(&self.cfg, &c.ctx.profile.addons);
        let patient = p.since.elapsed().as_secs() < 20;
        for (i, want) in [&s.subtitles_language, &s.secondary_subtitles_language].into_iter().enumerate() {
            let Some(want) = want else { continue };
            if i == 1 && loading { return None }
            for (id, _) in &places {
                if id == "ai" { if ai && same_lang("ara", want) { return Some((crate::ai::MARK.into(), "ara".into())) } continue }
                if id == "embedded" {
                    // Letters before pictures: only those take the user's font and colours.
                    let Some(t) = p.tracks.iter().filter(|t| t.kind == "sub" && t.ext.is_none() && same_lang(&t.lang, want)).min_by_key(|t| is_picture(&t.codec)) else { continue };
                    if let Some(m) = &self.mpv { m.set("sid", &t.id.to_string()); }
                    p.sub_done = true;
                    return None;
                }
                let own = |r: &url::Url| c.ctx.profile.addons.iter().any(|a| a.transport_url == *r && a.manifest.id == *id);
                for r in c.player.subtitles.iter().filter(|r| own(&r.request.base)) {
                    match &r.content {
                        Some(Loadable::Ready(l)) => if let Some(x) = l.iter().find(|x| same_lang(&x.lang, want)) { return Some((x.url.to_string(), x.lang.clone())) },
                        Some(Loadable::Loading) if patient => return None,
                        _ => {}
                    }
                }
            }
        }
        if !loading { p.sub_done = true; if let Some(m) = &self.mpv { m.set("sid", "no"); } }
        None
    }
    /// An add-on's subtitle goes to our own drawing, unless styled ones are left to the video engine.
    fn use_sub(&mut self, url: String, code: String) {
        if url == crate::ai::MARK { return self.ai_start() }
        self.ai_stop();
        if !self.core.read().ctx.profile.settings.ass_subtitles_styling { return self.use_file(url, code) }
        if let Some(m) = &self.mpv { m.cmd(&["sub-add", &url, "select", "", &code]); }
        if let Some(p) = &mut self.pl { p.sub_done = true; p.own = None; p.seen.clear(); }
    }
    /// Add-on files in this language: address and language code.
    pub fn sub_files(&self, lang: &str) -> Vec<(String, String)> {
        let c = self.core.read();
        let places = order_subs(&self.cfg, &c.ctx.profile.addons);
        let rank = |base: &url::Url| c.ctx.profile.addons.iter().find(|a| a.transport_url == *base).and_then(|a| places.iter().position(|p| p.0 == a.manifest.id)).unwrap_or(usize::MAX);
        let mut v: Vec<_> = c.player.subtitles.iter().filter_map(|r| Some((rank(&r.request.base), r.content.as_ref()?.ready()?))).collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().flat_map(|x| x.1).filter(|s| same_lang(&s.lang, lang)).map(|s| (s.url.to_string(), s.lang.clone())).collect()
    }
    fn on_mpv(&mut self, e: Ev) {
        if self.pl.is_none() { self.pre_event(e); return }
        let Some(p) = &mut self.pl else { return };
        let mut redraw = p.phase != Phase::Playing || p.paused || p.menu != Menu::None || p.panel || p.moved.elapsed().as_secs_f32() < self.cfg.hide as f32 + 0.2;
        let (mut first, zone, mut note) = (None, p.zone, None);
        match e {
            Ev::Num(k, v) => match k.as_str() {
                "time-pos" => { p.time = v; if p.seek_to.is_some_and(|s| (s - v).abs() < 8. || p.jumped_at.elapsed().as_millis() > 1500) { p.seek_to = None; } let z = p.zone_at(v); if z != p.zone { p.zone = z; redraw = true; } }
                "duration" => p.dur = v, "demuxer-cache-time" => p.cache = v,
                "volume" => self.cfg.volume = v, _ => redraw = false,
            },
            Ev::Text(k, v) => match k.as_str() {
                "pause" => p.paused = v == "yes", "mute" => p.muted = v == "yes", "paused-for-cache" => {
                    p.buffering = v == "yes";
                    if p.buffering && p.phase == Phase::Playing {
                        (p.stall, p.stalls) = (Instant::now(), p.stalls + 1);
                        // One longer stop is easier to bear than one every few seconds.
                        if let Some(m) = &self.mpv { m.set("cache-pause-wait", match p.stalls { 1 => "2", 2 => "5", _ => "10" }); }
                    }
                    redraw = true;
                }
                "video-params/h" => p.height = v,
                "sub-text" if p.own.is_some() => redraw = false,
                "sub-text" => {
                    let v = crate::subs::tidy_cue(&v);
                    p.raw = v.clone();
                    if !v.trim().is_empty() && std::env::var_os("RUSTEMIO_TEST").is_some() && let Some(r) = &p.reader { eprintln!("engine {:.2} {:?}, {:?} from the file's", p.time, v, r.off(&v, p.time)); }
                    if !v.trim().is_empty() && p.cue != v {
                        let at = p.time - p.sub_delay - self.cfg.sub_shift;
                        if !p.seen.iter().any(|c| c.text == v && (c.at - at).abs() < 6.) { let i = p.seen.partition_point(|c| c.at < at); p.seen.insert(i, Cue { at, end: at + 4., text: v.clone() }); }
                    }
                    if p.reader.as_ref().is_none_or(|r| !r.ok) && p.cue != v { p.cue = v; redraw = true; }
                }
                "chapter-list" => { p.chapters = crate::skip::chapters(&v); p.segs = p.chapters.clone().or(p.segs.clone()); }
                "track-list" => {
                    let j: serde_json::Value = serde_json::from_str(&v).unwrap_or_default();
                    let g = |t: &serde_json::Value, k: &str| t[k].as_str().unwrap_or("").to_string();
                    p.tracks = j.as_array().into_iter().flatten().map(|t| Track { id: t["id"].as_i64().unwrap_or(0), kind: g(t, "type"), lang: g(t, "lang"), title: g(t, "title"), on: t["selected"] == true, ext: (t["external"] == true).then(|| g(t, "external-filename")), codec: g(t, "codec"), forced: t["forced"] == true, src: t["src-id"].as_i64().unwrap_or(-1) }).collect();
                    // Picture subtitles, and styled ones when asked for, stay with mpv.
                    let ass = self.core.read().ctx.profile.settings.ass_subtitles_styling;
                    let native = p.ai.is_none() && p.tracks.iter().any(|t| t.kind == "sub" && t.on && (is_picture(&t.codec) || (ass && t.codec == "ass")));
                    if native != p.native { p.native = native; if let Some(m) = &self.mpv { m.set("sub-visibility", if native { "yes" } else { "no" }); } }
                }
                _ => {}
            },
            Ev::Restart => {
                p.buffering = false;
                if matches!(p.phase, Phase::Server | Phase::Url) { p.early = true; }
                if p.phase == Phase::Open {
                    p.phase = Phase::Playing;
                    if self.cfg.auto_full && self.fullscreen.is_none() { self.want_full = true; self.full_ours = true; }
                    p.visible = true;
                    p.moved = Instant::now();
                    eprintln!("first frame after {} ms", p.begun.elapsed().as_millis());
                    note = Some(format!("picture {} ms after the click, {} ms after opening, prepared {}, sources tried {}, {}p, seeds {:?}", p.clicked.elapsed().as_millis(), p.begun.elapsed().as_millis(), p.early || p.was_ready, p.tried.len(), p.cur.as_ref().map_or(0, |c| c.res), p.cur.as_ref().and_then(|c| crate::about::about(&c.stream).seeds)));
                    first = Some((p.cur.as_ref().map(|c| c.stream.clone()), p.want.clone()));
                }
                redraw = true;
            }
            Ev::End { eof, error } => {
                redraw = true;
                if p.phase == Phase::Open || (error.is_some() && p.time < 1.) { self.fail(error.unwrap_or_else(|| "انقطع المصدر".into())); }
                else if p.phase == Phase::Playing && eof {
                    self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::Ended));
                    let (next, binge) = { let c = self.core.read(); (c.player.next_video.is_some(), c.ctx.profile.settings.binge_watching) };
                    if next && binge { self.play_next(); } else { self.close_player(); }
                } else if p.phase == Phase::Playing { p.visible = false; p.phase = Phase::Failed("انقطع البث".into()); }
            }
        }
        if redraw { self.dirty = true; }
        if let Some(n) = note { crate::env::note(&n); }
        self.pick_audio();
        self.own_cue();
        if let Some((s, video)) = first {
            if self.cfg.ask_sub && self.pl.as_ref().is_some_and(|p| p.at == 0.) && !self.party_on() { self.ask_subs(); }
            self.race_park(s.as_ref(), None);
            self.last_hash = s.as_ref().and_then(crate::race::hash_of);
            if self.cfg.skip < 2 && let Some(v) = video { self.load_segs(&v); }
        }
        if self.cfg.skip == 1 && self.party_free() && self.pl.as_ref().is_some_and(|p| p.zone != zone && matches!(p.zone, 1 | 2) && p.skipped & p.zone == 0) { self.skip_now(); }
        if self.cfg.preload > 0 && self.pl.as_ref().is_some_and(|p| {
            p.visible && !p.buffering && p.dur > 60. && (!p.ahead || !p.ahead_stream)
                && p.time >= (p.dur - 140.).max(p.dur * 0.5)
        }) {
            let (next, stream) = { let c = self.core.read(); (c.player.next_video.as_ref().map(|v| v.id.clone()), c.player.next_stream.clone()) };
            if let Some(v) = next && !self.pl.as_ref().unwrap().ahead {
                self.pl.as_mut().unwrap().ahead = true;
                self.prefetch(&self.det.ty, &self.det.id, Some(&v));
            }
            let p = self.pl.as_ref().unwrap();
            if !p.ahead_stream && p.time >= (p.dur - 75.).max(p.dur * 0.55) && let Some(s) = stream {
                if self.auto_resolution(&self.det.ty, &self.det.id, crate::app::lines_of(&s)) { self.race_warm(&s, 0.); }
                self.pl.as_mut().unwrap().ahead_stream = true;
            }
        }
    }
    /// Holds the first picture with the list of subtitles open.
    fn ask_subs(&mut self) {
        let Some(p) = &mut self.pl else { return };
        (p.asking, p.menu, p.sub_tab, p.paused) = (true, Menu::Subs, 0, true);
        if let Some(m) = &self.mpv { m.set("pause", "yes"); }
    }
    fn start_now(&mut self) {
        let Some(p) = &mut self.pl else { return };
        (p.asking, p.menu, p.paused, p.moved) = (false, Menu::None, false, Instant::now());
        if let Some(m) = &self.mpv { m.set("pause", "no"); }
    }
    pub fn got_segs(&mut self, video: &str, s: Segs) {
        let Some(p) = self.pl.as_mut().filter(|p| p.want.as_deref() == Some(video)) else { return };
        eprintln!("segments {s:?}");
        p.segs = p.chapters.clone().or(s);
        self.dirty = true;
    }
    /// Jumps past the intro or recap, or on to the next episode, depending on where we are.
    fn skip_now(&mut self) {
        let Some(p) = &mut self.pl else { return };
        match p.zone {
            1 | 2 => { p.skipped |= p.zone; let to = if p.zone == 1 { p.segs.intro } else { p.segs.recap }; if let Some((_, to)) = to { self.seek_exact(to); } }
            3 if !p.next_closed => self.play_next(),
            _ => {}
        }
    }

    pub fn player_moved(&mut self) { if let Some(p) = &mut self.pl { p.moved = Instant::now(); } }
    pub fn cursor_hidden(&self) -> bool { self.pl.as_ref().is_some_and(|p| p.phase == Phase::Playing && !p.paused && p.menu == Menu::None && !p.panel && p.moved.elapsed().as_secs_f32() > self.cfg.hide as f32 - 0.2) }
    pub fn seek_exact(&mut self, to: f64) { self.seek_as(to, "absolute+exact") }
    fn seek(&mut self, to: f64) { self.seek_as(to, "absolute+keyframes") }
    /// To where the others are, without telling them.
    pub fn seek_quiet(&mut self, to: f64) { let m = self.pl.as_ref().map(|p| p.moved); self.jump(to, "absolute+exact"); if let (Some(p), Some(m)) = (&mut self.pl, m) { p.moved = m; } }
    fn seek_as(&mut self, to: f64, how: &str) {
        let Some(p) = &mut self.pl else { return };
        let to = to.clamp(0., (p.dur - 1.).max(0.));
        if !self.party_do(|c| c.pos = to) { if let Some(p) = &mut self.pl { p.seek_to = None; } return }
        // Together the exact second counts.
        self.jump(to, if self.party_on() { "absolute+exact" } else { how })
    }
    fn jump(&mut self, to: f64, how: &str) {
        let Some(p) = &mut self.pl else { return };
        let to = to.clamp(0., (p.dur - 1.).max(0.));
        p.seek_to = Some(to);
        p.jumped_at = Instant::now();
        p.moved = Instant::now();
        let (time, duration) = ((to * 1000.) as u64, (p.dur * 1000.) as u64);
        if let Some(m) = &self.mpv { m.cmd(&["seek", &format!("{to:.2}"), how]); }
        self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::Seek { time, duration, device: "mpv".into() }));
    }
    fn nudge(&mut self, d: f64) { if let Some(p) = &self.pl { let t = p.seek_to.unwrap_or(p.time) + d; self.seek(t); } }
    pub fn pause(&mut self) {
        let Some(p) = &mut self.pl else { return };
        if p.phase != Phase::Playing { return }
        if p.asking { return self.start_now() }
        p.moved = Instant::now();
        let paused = !p.paused;
        if self.party_pause() { return }
        self.set_paused(paused);
    }
    pub fn set_paused(&mut self, paused: bool) {
        let Some(p) = &mut self.pl else { return };
        p.paused = paused;
        if let Some(m) = &self.mpv { m.set("pause", if paused { "yes" } else { "no" }); }
        self.core.send_to(CoreField::Player, Action::Player(ActionPlayer::PausedChanged { paused }));
    }
    fn fit(&self, s: u8) { if let Some(m) = &self.mpv { m.set("panscan", if s == 1 { "1" } else { "0" }); m.set("keepaspect", if s == 2 { "no" } else { "yes" }); } }
    fn vol(&mut self, v: f64) { self.cfg.volume = v.clamp(0., self.cfg.vol_max as f64); if let Some(m) = &self.mpv { m.set("volume", &self.cfg.volume.to_string()); m.set("mute", "no"); } self.player_moved(); self.save_cfg(); }
    fn set_speed(&mut self, v: f64) { let v = v.clamp(0.25, 3.); if !self.party_do(|c| c.speed = v) { return } if let Some(p) = &mut self.pl { p.speed = v; } if let Some(m) = &self.mpv { m.set("speed", &v.to_string()); } }
    pub fn menu(&mut self, x: Menu) {
        if let Some(p) = &mut self.pl {
            p.menu = if p.menu == x { Menu::None } else { x };
            p.moved = Instant::now();
            self.popup.open = p.menu != Menu::None;
            if self.popup.open {
                self.popup.start_at(x, r(self.g.w - 180., self.g.h - 82., 46., 46.));
            }
        }
    }
    fn mute(&mut self) { if let Some(m) = &self.mpv { m.cmd(&["cycle", "mute"]); } self.player_moved(); }
    pub fn player_key(&mut self, vk: VIRTUAL_KEY) {
        let (long, short) = { let c = self.core.read(); let s = &c.ctx.profile.settings; (s.seek_time_duration as f64 / 1000., s.seek_short_time_duration as f64 / 1000.) };
        let step = if self.shift { short } else { long };
        let speed = self.pl.as_ref().map(|p| p.speed).unwrap_or(1.);
        match vk {
            VK_SPACE | VK_K => self.pause(),
            VK_LEFT => self.nudge(-step), VK_RIGHT => self.nudge(step),
            VK_UP => self.vol(self.cfg.volume + 5.), VK_DOWN => self.vol(self.cfg.volume - 5.),
            VK_M => self.mute(), VK_C if self.cfg.party => { self.eat = true; self.party_chat() } VK_S => self.menu(Menu::Subs), VK_A => self.menu(Menu::Audio), VK_N => self.play_next(), VK_E => { let on = self.pl.as_ref().is_some_and(|p| !p.panel); self.set_panel(on) } VK_RETURN => self.skip_now(), VK_G | VK_Y => self.mark_heard(), VK_Z => self.shift_sub(-0.1), VK_X => self.shift_sub(0.1),
            VK_OEM_4 => self.set_speed(speed - 0.25), VK_OEM_6 => self.set_speed(speed + 0.25),
            VK_ESCAPE => {
                let exit = self.core.read().ctx.profile.settings.esc_exit_fullscreen;
                if self.pl.as_ref().is_some_and(|p| p.asking) { self.close_player(); }
                else if self.pl.as_ref().is_some_and(|p| p.panel) { self.set_panel(false); }
                else if self.pl.as_ref().is_some_and(|p| p.menu != Menu::None) { self.menu(Menu::None); }
                else if self.fullscreen.is_some() && exit { crate::toggle_fullscreen(self); } else { self.close_player(); }
            }
            VK_BACK => self.close_player(),
            _ => {}
        }
    }

    pub fn draw_player(&mut self) {
        let (w, h) = (self.g.w, self.g.h);
        // The controls run left to right in both languages; only headings and menus turn around.
        let turned = crate::lang::en().then_some(w);
        self.g.mirror(turned);
        let full = r(0., 0., w, h);
        let p = self.pl.as_ref().unwrap();
        let (phase, title, sub) = (p.phase.clone(), p.title.clone(), p.sub.clone());
        if !p.visible {
            let (bg, logo, src) = (p.bg.clone(), p.logo.clone(), p.cur.as_ref().map(|c| if c.addon.is_empty() { c.title.clone() } else { format!("{} · {}", c.addon, c.title) }));
            let secs = p.since.elapsed().as_secs();
            if let Some(u) = bg && let Some((b, f)) = self.img.get(&u, 1280) { self.g.image(&b, full, 0., 0.45 * f, true); if f < 1. { self.animating = true; } }
            self.g.grad(full, C(0, 0.3), C(0, 0.92), false);
            let cy = h * 0.42;
            match logo.and_then(|u| self.img.get(&u, 500)) {
                Some((b, f)) => self.g.contain(&b, r(w / 2. - 200., cy - 130., 400., 130.), f, true),
                None => { self.g.text(&title, r(60., cy - 100., w - 120., 80.), t(48., W::Black, HI).center()); }
            }
            self.g.text(&sub, r(60., cy + 14., w - 120., 34.), t(20., W::Bold, MUTED).center());
            if let Phase::Failed(why) = &phase {
                self.g.text(why, r(w / 2. - 320., cy + 70., 640., 90.), t(20., W::Bold, HI).center().lines(2));
                let raw = self.pl.as_ref().is_some_and(|p| p.cur.as_ref().is_some_and(|c| c.req.is_none()));
                self.button(r(w / 2. + 8., cy + 150., 170., 46.), "", if raw { "رجوع" } else { "اختر مصدرًا" }, true, |a| { a.close_player(); a.show_src = true; });
                if raw || self.pl.as_ref().is_some_and(|p| p.cur.is_none()) { self.button(r(w / 2. - 178., cy + 150., 170., 46.), "", "الإضافات", false, |a| { a.close_player(); a.go(Page::Addons); }); }
                else { self.button(r(w / 2. - 178., cy + 150., 170., 46.), "", "حاول مرة ثانية", false, |a| {
                    a.core.send_to(CoreField::Player, Action::Unload);
                    if let Some(p) = &mut a.pl { (p.manual, p.again, p.again_at, p.phase) = (true, 0, Some(Instant::now()), Phase::Url); }
                }); }
            } else {
                self.g.spinner(w / 2., cy + 105., 20., self.t0.elapsed().as_secs_f32() * 0.9);
                self.animating = true;
                let (again, flow, peers) = self.pl.as_ref().map(|p| (p.again, p.flow, p.peers)).unwrap_or_default();
                let s = match phase { _ if again > 0 => "المصدر بطيء، نحاول معه مرة ثانية", Phase::Find => "نختار أسرع مصدر", Phase::Server => "نشغّل خادم التورنت", _ => "يبدأ التشغيل" };
                // Most of the time there is nothing worth saying before the picture is there.
                let s = if secs > 3 || again > 0 { s } else { "" };
                self.g.text(s, r(60., cy + 145., w - 120., 30.), t(17., W::Bold, HI).center());
                if let Some(s) = src.filter(|_| secs > 3) { self.g.text(&s, r(w / 2. - 350., cy + 178., 700., 26.), t(14., W::Medium, DIM).body().center()); }
                if let Some(f) = flow.filter(|_| secs > 3) {
                    let s = crate::lang::pick(format!("{:.1} ميجا في الثانية  ·  متصلين: {peers}", f / 1e6), format!("{:.1} MB/s  ·  {peers} peers", f / 1e6));
                    self.g.text(&s, r(60., cy + 268., w - 120., 26.), t(14., W::Bold, MUTED).center());
                }
                if secs > 6 || again > 0 { self.button(r(w / 2. - 85., cy + 215., 170., 42.), "", "مصدر آخر", false, |a| { if let Some(p) = &mut a.pl { p.manual = false; } a.fail("تخطي".into()); }); }
            }
            self.button(r(w - 70., 24., 46., 46.), icons::BACK, "", false, |a| a.back());
            return;
        }
        let idle = self.cursor_hidden();
        if self.core.read().ctx.profile.settings.show_clock_in_player { let s = chrono::Local::now().format("%H:%M").to_string(); self.g.text(&s, r(28., 24., 90., 30.), t(18., W::Bold, HI.a(0.8)).left()); }
        self.g.mirror(None);
        let p = self.pl.as_ref().unwrap();
        let (time, dur, cache, paused, buffering, muted, menu, speed, height) = (p.seek_to.unwrap_or(p.time), p.dur, p.cache, p.paused, p.buffering, p.muted, p.menu, p.speed, p.height.clone());
        let k = self.anim(key("osd", 0), !idle as u8 as f32);
        if buffering { self.g.circle(w / 2., h / 2., 44., C(0, 0.55)); self.g.spinner(w / 2., h / 2., 22., self.t0.elapsed().as_secs_f32()); self.animating = true; }
        // With the episode list open the wheel belongs to it.
        let listed = self.pl.as_ref().is_some_and(|p| p.panel);
        if menu == Menu::None && !listed && self.cfg.wheel_vol && self.wheel != 0. { let v = self.cfg.volume + self.wheel as f64 * 5.; self.wheel = 0.; self.vol(v); }
        self.hit(full, |a| match a.pl.as_ref().map(|p| (p.asking, p.panel, p.menu != Menu::None)) { Some((true, ..)) => {} Some((_, true, _)) => a.set_panel(false), Some((_, _, true)) => a.menu(Menu::None), _ => a.pause() });
        if k >= 0.02 {
            self.g.grad(r(0., 0., w, 150.), C(0, 0.8 * k), C(0, 0.), false);
            self.g.grad(r(0., h - 210., w, 210.), C(0, 0.), C(0, 0.9 * k), false);
        }
        let p = self.pl.as_ref().unwrap();
        let styling = menu == Menu::Subs && p.sub_tab == 1;
        let line = if p.native { String::new() } else if p.cue.trim().is_empty() && styling { crate::lang::tl("هذا شكل الترجمة عندك").into() } else if self.cfg.no_sdh { crate::subs::spoken(&p.cue) } else { p.cue.clone() };
        let lift = (self.osd_h() - 2.) * k;
        // The subtitle moves beside its own menu, so changes can be seen.
        // The controls make way for the list of episodes.
        self.place_native();
        let side = self.panel_w() * self.anims_at(key("panel", 0));
        let room = if menu == Menu::Subs { w - 640f32.min(w - 56.) - 28. } else { w - side };
        self.draw_cue(&line, if room > 300. { r(0., 0., room, h) } else { full }, lift);
        self.skip_ui(dur, k);
        self.party_over(menu != Menu::None || listed);
        if k < 0.02 { return }
        if k < 0.4 { return }
        let whole = w;
        let w = w - side;
        self.g.mirror(turned.map(|_| w));
        self.button(r(w - 70., 24., 46., 46.), icons::BACK, "", false, |a| a.back());
        let from = if whole > w { 24. } else { 300. };
        // The title as it is drawn on the poster; in letters for a trailer or a pasted link, and where there is no such art.
        let known = self.pl.as_ref().is_some_and(|p| p.cur.as_ref().is_some_and(|c| c.req.is_some()));
        let (id, ty, own) = (self.det.id.clone(), self.det.ty.clone(), self.det.logo.clone());
        let logo = if known { self.logo_of(&ty, &id, own.as_ref()) } else { Some(None) };
        // In line with the button beside it.
        let art = self.title_art_at(&id, logo, r(w - 90. - 300., 9., 300., 76.), 1., true, false);
        if art.is_none() { self.g.text(&title, r(from, 20., w - 90. - from, 40.), t(25., W::Black, HI)); }
        self.g.text(&sub, r(from, art.map_or(58., |h| 47. + (h / 2.).max(20.) + 8.), w - 90. - from, 26.), t(15., W::Bold, MUTED));
        self.g.mirror(None);
        // Timeline runs left to right, like the video itself.
        // As a floating panel the controls stand a little in from the edges.
        let (m, up) = if self.cfg.look.float { (20., 14.) } else { (0., 0.) };
        if m > 0. {
            let b = r(24., h - 126., w - 48., 104.);
            self.sheet(b, 24., C(0x101012, 0.86));
            self.hit(b, |_| {});
        }
        let bar = r(32. + m, h - 104. - up, w - 64. - 2. * m, 28.);
        let hov = self.hov(bar);
        let grip = self.grip("timeline", bar);
        let th = 5. + 3. * self.anim(key("bar", 0), (hov || grip > 0.) as u8 as f32);
        let line = |f: f64| r(bar.x, bar.y + 14. - th / 2., bar.w * f.clamp(0., 1.) as f32, th);
        self.g.fill(line(1.), th / 2., C(0xffffff, 0.22));
        if dur > 0. {
            self.g.fill(line(cache / dur), th / 2., C(0xffffff, 0.3));
            self.g.fill(line(time / dur), th / 2., ACC);
            self.knob(line(time / dur).right(), bar.y + 14., 46., 30., grip);
            if hov {
                let f = (self.mouse.0 - bar.x) / bar.w;
                let b = r((self.mouse.0 - 42.).clamp(8., w - 92.), bar.y - 42., 84., 32.);
                // A drop that grows out of the line, runs after the pointer and lags a little.
                let up = self.anim(key("tip", 0), 1.);
                let q = self.glide("tip", (0., 0.), b);
                let q = r(q.x, q.y + 22. * (1. - up), q.w, q.h * (0.4 + 0.6 * up));
                self.g.fill(q.grow(2.), 18., C(0x000000, 0.25 * up));
                self.g.fill(q, 16., ACC.a(up));
                self.g.circle(self.mouse.0, bar.y - 6., 2.5 * up, ACC);
                self.g.text(&clock(f as f64 * dur), q, t(14.5, W::Black, ONA.a(up)).center().mid());
            } else {
                // The next one grows where the pointer is then.
                for i in 0..8 { self.anims.remove(&key("tip", 110 + i)); }
                self.anims.remove(&key("tip", 0));
            }
        }
        self.slider(bar, |a, f, done| if let Some(p) = &mut a.pl { let to = f as f64 * p.dur; p.seek_to = Some(to); p.moved = Instant::now(); p.jumped_at = p.moved; if done { a.seek(to); } });
        // Under the buttons: a menu comes out from behind its own and goes back there.
        if menu != Menu::None { self.player_menu(menu, speed); self.g.mirror(None); } else if self.popup.active() { self.popup_surface(); }
        let y = h - 68. - up;
        let mut x = 28. + m;
        let mut b = |a: &mut App, i: &'static str, f: fn(&mut App)| { a.button(r(x, y, 46., 46.), i, "", false, f); x += 54.; };
        b(self, if paused { icons::PLAY } else { icons::PAUSE }, |a| a.pause());
        b(self, icons::BACK10, |a| a.nudge(-10.));
        b(self, icons::FWD10, |a| a.nudge(10.));
        let has_next = self.core.read().player.next_video.is_some();
        if has_next { b(self, icons::NEXT, |a| a.play_next()); }
        b(self, if muted { icons::MUTE } else { icons::VOLUME }, |a| a.mute());
        let v = r(x + 12., y, 94., 46.);
        self.g.fill(r(v.x, y + 21., v.w, 4.), 2., C(0xffffff, 0.22));
        let vf = (self.cfg.volume as f32 / self.cfg.vol_max as f32).min(1.);
        self.g.fill(r(v.x, y + 21., v.w * vf, 4.), 2., ACC);
        let grip = self.grip("volume", v);
        self.knob(v.x + v.w * vf, y + 23., 36., 24., grip);
        self.slider(v, |a, f, _| a.vol((f * a.cfg.vol_max as f32) as f64));
        self.g.text(&format!("{} / {}", clock(time), clock(dur)), r(x + 118., y, 220., 46.), t(15., W::Bold, HI).left().mid());
        let mut x = w - 74. - m;
        let fits = w > 930.;
        let mut b = |a: &mut App, i: &'static str, of: Menu, f: fn(&mut App)| {
            let q = r(x, y, 46., 46.);
            if of != Menu::None { a.popup.spots[of as usize] = if fits { q } else { R::default() }; }
            if !fits { return }
            // Stays where it is, and lit, for as long as its menu is open.
            if of != Menu::None { let k = a.anim(key("lit", of as usize), (menu == of) as u8 as f32); a.g.fill(q, 23., C(0xffffff, 0.16 * k)); }
            a.button(q, i, "", false, f);
            x -= 54.;
        };
        b(self, icons::FULL, Menu::None, crate::toggle_fullscreen);
        b(self, icons::SUBS, Menu::Subs, |a| a.menu(Menu::Subs));
        if self.cfg.party { b(self, icons::PARTY, Menu::Party, |a| a.party_chat()); }
        b(self, icons::AUDIO, Menu::Audio, |a| a.menu(Menu::Audio));
        b(self, icons::SPEED, Menu::Speed, |a| a.menu(Menu::Speed));
        if self.pl.as_ref().is_some_and(|p| p.want.is_some() && p.cur.as_ref().is_some_and(|c| c.req.is_some())) { b(self, icons::LIST, Menu::Sources, |a| a.open_sources()); }
        b(self, icons::FIT, Menu::None, |a| {
            let Some(p) = &mut a.pl else { return };
            p.scale = (p.scale + 1) % 3;
            let s = p.scale;
            a.fit(s);
            a.say(["ملاءمة", "ملء الشاشة", "تمديد"][s as usize]);
        });
        if !height.is_empty() && fits { self.g.text(&format!("{height}p"), r(x - 30., y, 70., 46.), t(14., W::Bold, MUTED).mid()); }
        if self.pl.as_ref().is_some_and(|p| p.asking) {
            let bw = 210.;
            self.button(r((room - bw) / 2., h * 0.5 - 28., bw, 56.), icons::PLAY, "ابدأ المشاهدة", true, |a| a.start_now());
            self.g.text("اختر الترجمة، وبعدها ابدأ", r(20., h * 0.5 + 40., room - 40., 30.), t(17., W::Bold, HI).center());
        }
        self.panel_ui();
    }
    /// The half circle on the right edge, and the list of episodes behind it.
    fn panel_ui(&mut self) {
        if self.det.eps.is_empty() || self.pl.as_ref().is_none_or(|p| p.asking) { return }
        let (w, h) = (self.g.w, self.g.h);
        let open = self.pl.as_ref().is_some_and(|p| p.panel);
        let k = self.anim(key("panel", 0), open as u8 as f32);
        if !open && k < 0.02 {
            // The next few pictures are fetched before the list is opened.
            if self.pl.as_ref().is_some_and(|p| p.phase == Phase::Playing) && !self.core.read().ctx.profile.settings.hide_spoilers {
                let cur = self.pl.as_ref().and_then(|p| p.want.clone());
                let names = if self.cfg.arabic { crate::ar::episodes(&self.det.id) } else { Default::default() };
                let i = self.det.eps.iter().position(|e| Some(&e.id) == cur.as_ref()).unwrap_or(0);
                let urls: Vec<String> = self.det.eps.iter().skip(i.saturating_sub(2)).take(9).filter_map(|e| names.get(&e.id).map(|n| n.thumb.clone()).filter(|t| !t.is_empty()).or(e.thumb.clone())).collect();
                for u in urls { let _ = self.img.soon(&u, 260); }
            }
            if self.pl.as_ref().is_some_and(|p| p.menu != Menu::None) { return }
            let z = r(w - 40., h / 2. - 40., 40., 80.);
            let s = self.anim(key("paneltab", 0), self.hov(z) as u8 as f32);
            let x = w - 30. - 6. * s;
            self.g.fill(r(x, h / 2. - 40., 80., 80.), 40., C(0x101012, 0.82 + 0.14 * s));
            self.g.stroke(r(x, h / 2. - 40., 80., 80.), 40., C(0xffffff, 0.22 + 0.4 * s), 1.2);
            self.g.icon(icons::FORWARD, x + 18., h / 2., 20., HI, false);
            self.hit(z, |a| a.set_panel(true));
            return;
        }
        let pw = self.panel_w();
        let b = r(w - pw * k, 0., pw, h);
        self.g.fill(b, 0., C(0x0b0b0d, 0.97));
        self.g.fill(r(b.x, 0., 1., h), 0., LINE);
        self.hit(b, |_| {});
        self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
        let (x, iw) = (b.x + 22., pw - 44.);
        // Heading: title art, year and length, what it is about.
        let ar = self.cfg.arabic.then(|| crate::ar::get(&self.det.ty, &self.det.id)).flatten().flatten();
        let (id, ty, own) = (self.det.id.clone(), self.det.ty.clone(), self.det.logo.clone());
        let logo = self.logo_of(&ty, &id, own.as_ref());
        if !self.title_art(&id, logo, r(x + 56., 20., iw - 56., 74.), 1.) {
            let name = self.pl.as_ref().map(|p| p.title.clone()).unwrap_or_default();
            self.g.text(&name, r(x + 56., 22., iw - 56., 70.), t(27., W::Black, HI).lines(2));
        }
        self.button(r(x, 34., 44., 44.), icons::BACK, "", false, |a| a.set_panel(false));
        let line = [self.det.year.clone(), self.det.runtime.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ·   ");
        self.g.text(&line, r(x, 104., iw, 24.), t(14.5, W::Bold, MUTED).body());
        let desc = ar.as_ref().map(|a| a.desc.clone()).filter(|d| !d.is_empty()).unwrap_or(self.det.desc.clone());
        self.g.text(&desc, r(x, 130., iw, 66.), t(14.5, W::Medium, MUTED).body().lines(3));
        // Season: one back, the list, one on.
        let seasons = self.det.seasons.clone();
        let at = seasons.iter().position(|s| *s == self.season).unwrap_or(0);
        let list = self.pl.as_ref().is_some_and(|p| p.seasons);
        let y = 208.;
        let go = |s: u32| move |a: &mut App| { a.season = s; a.scrolls.remove("panel"); if let Some(p) = &mut a.pl { p.seasons = false; } };
        // The arrow on the right goes to the season before, as the row reads.
        for (a, icon, to) in [(r(x + iw - 42., y, 42., 42.), icons::BACK, at.checked_sub(1)), (r(x, y, 42., 42.), icons::FORWARD, Some(at + 1))] {
            match to.and_then(|i| seasons.get(i)) {
                Some(s) => self.button(a, icon, "", false, go(*s)),
                None => { self.g.fill(a, 21., C(0xffffff, 0.04)); self.g.icon(icon, a.x + 21., a.y + 21., 18., C(0xffffff, 0.2), false); }
            }
        }
        let mid = r(x + 52., y, iw - 104., 42.);
        let hv = self.hov(mid);
        self.g.fill(mid, 21., C(0xffffff, if hv || list { 0.16 } else { 0.08 }));
        self.g.text(&crate::lang::season(self.season), mid, t(17., W::Black, HI).center().mid());
        self.g.icon(icons::DOWN, mid.x + 26., mid.y + 21., 18., MUTED, false);
        self.hit(mid, |a| if let Some(p) = &mut a.pl { p.seasons = !p.seasons; });
        let area = r(b.x + 10., y + 54., pw - 20., h - y - 66.);
        if list {
            let off = self.scroll("panelseasons", area, seasons.len() as f32 * 46., false);
            self.clip(area);
            for (i, s) in seasons.iter().enumerate() {
                let a = r(area.x, area.y + i as f32 * 46. - off, area.w, 42.);
                if a.bottom() < area.y || a.y > area.bottom() { continue }
                let on = *s == self.season;
                if on || self.hov(a) { self.g.fill(a, 12., C(0xffffff, if on { 0.16 } else { 0.08 })); }
                self.g.text(&crate::lang::season(*s), r(a.x + 20., a.y, a.w - 40., a.h), t(17., W::Bold, if on { HI } else { MUTED }).mid());
                self.hit(a, go(*s));
            }
            self.unclip();
        } else { self.panel_eps(area); }
        self.g.mirror(None);
    }
    fn panel_w(&self) -> f32 { 430f32.min(self.g.w * 0.6) }
    fn panel_eps(&mut self, area: R) {
        let cur = self.pl.as_ref().and_then(|p| p.want.clone());
        let done = self.pl.as_ref().map_or(0., |p| if p.dur > 0. { (p.time / p.dur) as f32 } else { 0. });
        let eps: Vec<std::rc::Rc<Ep>> = self.det.eps.iter().filter(|e| e.season == self.season).cloned().collect();
        let names = if self.cfg.arabic { crate::ar::episodes(&self.det.id) } else { Default::default() };
        let spoil = self.core.read().ctx.profile.settings.hide_spoilers;
        let rh = 88.;
        if !self.scrolls.contains_key("panel") {
            let i = eps.iter().position(|e| Some(&e.id) == cur.as_ref()).unwrap_or(0) as f32;
            let o = (i * rh - area.h * 0.3).clamp(0., (eps.len() as f32 * rh - area.h).max(0.));
            self.scrolls.insert("panel".into(), (o, o));
        }
        let off = self.scroll("panel", area, eps.len() as f32 * rh, false);
        self.clip(area);
        for (i, e) in eps.iter().enumerate() {
            let a = r(area.x, area.y + i as f32 * rh - off, area.w, rh - 8.);
            if a.bottom() < area.y || a.y > area.bottom() { continue }
            let (hv, on, soon) = (self.hov(a), Some(&e.id) == cur.as_ref(), crate::views::soon_at(e.date));
            let n = names.get(&e.id);
            let name = n.map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or(e.name.clone());
            if on || hv { self.g.fill(a, 12., C(0xffffff, if on { 0.17 } else { 0.08 })); }
            let th = r(a.right() - 126., a.y + 7., 118., 66.);
            self.g.fill(th, 8., C(0x1c1c20, 1.));
            if !(spoil && !e.watched && !on) { self.thumb(n.map(|n| n.thumb.clone()), e.thumb.clone(), th, 8., 260); }
            if hv && !on { self.g.fill(th, 8., C(0, 0.45)); self.g.icon(icons::PLAY, th.x + 59., th.y + 33., 26., WHITE, true); }
            let part = if on { done } else { e.progress };
            if part > 0. {
                self.g.fill(r(th.x + 6., th.bottom() - 9., th.w - 12., 4.), 2., C(0, 0.6));
                let bw = (th.w - 12.) * part.clamp(0.02, 1.);
                self.g.fill(r(th.right() - 6. - bw, th.bottom() - 9., bw, 4.), 2., ACC);
            }
            let tick = e.watched && !on;
            let tx = r(a.x + if tick { 44. } else { 14. }, a.y + 12., a.w - 140. - if tick { 44. } else { 14. }, 28.);
            self.g.text(&format!("{}. {name}", e.ep), tx, t(16.5, W::Bold, if e.watched && !on { MUTED } else { HI }));
            let date = e.date.map(|d| if soon { crate::lang::airs(date_ar(d)) } else { date_ar(d) }).unwrap_or_default();
            self.g.text(if on { crate::lang::tl("تشاهدها الآن") } else { &date }, r(tx.x, tx.y + 28., tx.w, 22.), t(13., W::Medium, if on { HI } else { DIM }).body());
            if tick { self.g.circle(a.x + 24., a.y + a.h / 2., 11., ACC); self.g.icon(icons::CHECK, a.x + 24., a.y + a.h / 2., 14., ONA, false); }
            let id = e.id.clone();
            self.hit(a, move |a| if soon { a.say("هذه الحلقة ما نزلت بعد") } else { a.switch_to(id.clone()) });
        }
        self.unclip();
    }
    /// Height the controls take at the bottom.
    pub fn osd_h(&self) -> f32 { if self.cfg.look.float { 134. } else { 118. } }
    fn skip_ui(&mut self, dur: f64, osd: f32) {
        let Some(p) = &self.pl else { return };
        let (zone, time, closed, known) = (p.zone, p.time, p.next_closed, p.segs.intro.is_some());
        let jumped = p.jumped;
        let y = self.g.h - 190.;
        match zone {
            1 | 2 if self.cfg.skip < 2 => self.button(r(32., y, 180., 48.), icons::NEXT, if zone == 1 { "تخطي المقدمة" } else { "تخطي الملخص" }, true, |a| a.skip_now()),
            // Nothing is known about this episode: a plain jump, of the usual length, until it is used once.
            0 if self.cfg.jump && !jumped && !known && osd > 0.6 && dur > 900. && time < 420. && self.det.ty == "series" => self.button(r(32., y, 130., 44.), icons::NEXT, "85 ثانية", false, |a| { let Some(p) = &mut a.pl else { return }; p.jumped = true; let t = p.time; a.seek_exact(t + 85.) }),
            3 if !closed => {
                let Some(v) = self.core.read().player.next_video.clone() else { return };
                let b = r(32., self.g.h - 260., 350., 124.);
                self.sheet(b, 16., C(0x101012, 0.96));
                self.hit(b, |_| {});
                self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
                self.g.text("انتهت الحلقة؟ التالية", r(b.x + 18., b.y + 12., b.w - 36., 24.), t(14., W::Bold, MUTED));
                let name = crate::ar::episodes(&self.det.id).get(&v.id).map(|e| e.name.clone()).filter(|n| self.cfg.arabic && !n.is_empty()).unwrap_or(v.title);
                self.g.text(&name, r(b.x + 18., b.y + 34., b.w - 36., 30.), t(18., W::Black, HI));
                self.button(r(b.x + 126., b.y + 72., b.w - 144., 40.), icons::NEXT, "الحلقة التالية", true, |a| a.play_next());
                self.button(r(b.x + 18., b.y + 72., 98., 40.), "", "إخفاء", false, |a| if let Some(p) = &mut a.pl { p.next_closed = true; });
                self.g.mirror(None);
            }
            _ => {}
        }
    }
    pub fn flag_at(&mut self, lang: &str, a: R) {
        match flag(lang).and_then(|u| self.img.get(&u, 80)) {
            Some((b, f)) => { self.g.image(&b, a, 4., f, false); self.g.stroke(a, 4., C(0xffffff, 0.18), 1.); if f < 1. { self.animating = true; } }
            None => self.g.fill(a, 4., C(0xffffff, 0.12)),
        }
    }
    /// Every subtitle on offer: embedded tracks, then what each addon returned.
    fn all_subs(&self) -> Vec<Sub> {
        let Some(p) = &self.pl else { return vec![] };
        let mut v: Vec<Sub> = p.tracks.iter().filter(|t| t.kind == "sub" && t.ext.is_none())
            .map(|t| Sub { lang: lang_ar(&t.lang), code: t.lang.clone(), label: t.title.clone(), source: "مدمجة".into(), on: t.on && p.ai.is_none(), id: Some(t.id), url: String::new(), rank: 0 }).collect();
        let c = self.core.read();
        let places = order_subs(&self.cfg, &c.ctx.profile.addons);
        let at = |id: &str| places.iter().position(|p| p.0 == id).unwrap_or(usize::MAX);
        for s in &mut v { s.rank = at("embedded"); }
        for r in &c.player.subtitles {
            let Some(list) = r.content.as_ref().and_then(|c| c.ready()) else { continue };
            let addon = c.ctx.profile.addons.iter().find(|a| a.transport_url == r.request.base);
            let source = addon.map(|a| a.manifest.name.clone()).unwrap_or_else(|| "إضافة".into());
            let rank = addon.map_or(usize::MAX, |a| at(&a.manifest.id));
            for s in list {
                let track = p.tracks.iter().find(|t| t.ext.as_deref() == Some(s.url.as_str()));
                let own = p.own.as_ref().is_some_and(|o| o.0 == s.url.as_str());
                v.push(Sub { lang: lang_ar(&s.lang), code: s.lang.clone(), label: s.label.clone().unwrap_or_default(), source: source.clone(), on: own || track.is_some_and(|t| t.on), id: track.map(|t| t.id), url: s.url.to_string(), rank });
            }
        }
        if self.cfg.ai_sub > 0 && self.ai_track().is_some() {
            let s = Sub { lang: lang_ar("ara"), code: "ara".into(), label: "ترجمة متزامنة من الإنجليزية".into(), source: "AI".into(), on: p.ai.is_some(), id: None, url: crate::ai::MARK.into(), rank: if self.cfg.ai_sub == 2 { at("ai") } else { 0 } };
            v.insert(0, s);
        }
        v.sort_by_key(|s| s.rank);
        v
    }
    fn subs_menu(&mut self) {
        let subs = self.all_subs();
        let (pref, second) = { let c = self.core.read(); let s = &c.ctx.profile.settings; (s.subtitles_language.clone().unwrap_or("ara".into()), s.secondary_subtitles_language.clone().unwrap_or("eng".into())) };
        let mut langs: Vec<(String, String, usize)> = vec![];
        for s in &subs { match langs.iter_mut().find(|l| l.0 == s.lang) { Some(l) => l.2 += 1, None => langs.push((s.lang.clone(), s.code.clone(), 1)) } }
        langs.sort_by_key(|l| (!same_lang(&l.1, &pref), !same_lang(&l.1, &second), l.0.clone()));
        let on = subs.iter().find(|s| s.on).map(|s| s.lang.clone());
        let sel = self.pl.as_ref().and_then(|p| p.sub_lang.clone()).filter(|l| langs.iter().any(|x| x.0 == *l)).or(on.clone()).or(langs.first().map(|l| l.0.clone())).unwrap_or_default();
        let w = 640f32.min(self.g.w - 56.);
        let h = (self.g.h - 200.).min(560.);
        let b = r(self.g.w - 28. - w, self.g.h - self.osd_h() - h, w, h);
        if !self.popup_at(b) { self.hit(b, |_| {}); return; }
        self.hit(b, |_| {});
        self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
        let tab = self.pl.as_ref().map(|p| p.sub_tab).unwrap_or(0);
        let mut x = b.right() - 14.;
        for (i, l) in ["الترجمات", "التنسيق", "المزامنة"].into_iter().enumerate() {
            x = self.pill(x, b.y + 12., l, tab == i as u8, move |a| if i == 2 { a.open_sync() } else if let Some(p) = &mut a.pl { p.sub_tab = i as u8; });
        }
        let b = r(b.x, b.y + 48., b.w, b.h - 48.);
        if tab == 1 {
            let area = r(b.x + 18., b.y + 10., b.w - 36., b.h - 20.);
            let off = self.scroll("style", area, self.style_len, false);
            self.clip(area);
            let mut top = 0.;
            if let Some(lang) = self.picture_sub().map(|t| t.lang.clone()) {
                let file = self.sub_files(&lang).into_iter().next();
                let n = r(area.x, area.y - off, area.w, if file.is_some() { 118. } else { 70. });
                self.g.fill(n, 12., C(0xffffff, 0.07));
                self.g.text("هذي الترجمة صور مب كتابة، فيتغير حجمها وارتفاعها بس. الخط واللون يحتاجون ترجمة نصية", r(n.x + 14., n.y + 9., n.w - 28., 54.), t(14.5, W::Medium, HI).body().lines(2));
                if let Some((u, code)) = file { self.button(r(n.right() - 14. - 230., n.y + 68., 230., 40.), "", "حوّلها لترجمة نصية", true, move |a| { a.use_sub(u.clone(), code.clone()); a.set_delay(0.); }); }
                top = n.h + 10.;
            }
            self.style_len = top + self.style_rows(area.x, area.y - off + top, area.w);
            self.unclip();
            return;
        }
        if tab == 2 { return self.sync_tab(r(b.x + 18., b.y + 12., b.w - 36., b.h - 24.)) }
        let rw = 236.;
        let (right, left) = (r(b.right() - rw - 10., b.y + 56., rw, b.h - 68.), r(b.x + 10., b.y + 56., b.w - rw - 34., b.h - 68.));
        self.g.text("اللغة", r(right.x, b.y + 14., rw - 12., 34.), t(21., W::Black, HI));
        self.g.text("مصدر الترجمة", r(left.x, b.y + 14., left.w - 12., 34.), t(21., W::Black, HI));
        self.g.fill(r(right.x - 7., b.y + 18., 1., b.h - 36.), 0., LINE);
        // Languages, flag on the left of each row.
        let off = self.scroll("sublang", right, (langs.len() + 1) as f32 * 46., false);
        self.clip(right);
        let none = on.is_none();
        let a = r(right.x, right.y - off, rw, 42.);
        if none || self.hov(a) { self.g.fill(a, 10., C(0xffffff, if none { 0.14 } else { 0.07 })); }
        self.g.text("بدون ترجمة", r(a.x + 50., a.y, a.w - 62., a.h), t(16., W::Bold, HI).mid());
        if none { self.g.icon(icons::CHECK, a.x + 26., a.y + 21., 17., HI, false); }
        self.hit(a, |a| { a.ai_stop(); if let Some(m) = &a.mpv { m.set("sid", "no"); } if let Some(p) = &mut a.pl { p.sub_done = true; p.own = None; p.cue.clear(); } });
        for (i, (name, code, n)) in langs.into_iter().enumerate() {
            let a = r(right.x, right.y + (i + 1) as f32 * 46. - off, rw, 42.);
            if a.bottom() < right.y || a.y > right.bottom() { continue }
            let cur = name == sel;
            if cur || self.hov(a) { self.g.fill(a, 10., C(0xffffff, if cur { 0.14 } else { 0.07 })); }
            self.flag_at(&code, r(a.x + 10., a.y + 10., 32., 22.));
            self.g.text(&n.to_string(), r(a.x + 50., a.y, 30., a.h), t(13., W::Medium, DIM).body().left().mid());
            self.g.text(&name, r(a.x + 80., a.y, a.w - 92., a.h), t(16., W::Bold, if on.as_ref() == Some(&name) || cur { HI } else { MUTED }).mid());
            self.hit(a, move |a| { if let Some(p) = &mut a.pl { p.sub_lang = Some(name.clone()); } a.scrolls.remove("subsrc"); });
        }
        self.unclip();
        // Versions of the chosen language, where each came from on the left.
        let list: Vec<Sub> = subs.into_iter().filter(|s| s.lang == sel).collect();
        if list.is_empty() { self.g.text("ما وصلت ترجمات لهذا الفيديو", left, t(16., W::Bold, DIM).center().mid()); }
        let off = self.scroll("subsrc", left, list.len() as f32 * 46., false);
        self.clip(left);
        for (i, s) in list.into_iter().enumerate() {
            let a = r(left.x, left.y + i as f32 * 46. - off, left.w, 42.);
            if a.bottom() < left.y || a.y > left.bottom() { continue }
            if s.on || self.hov(a) { self.g.fill(a, 10., C(0xffffff, if s.on { 0.14 } else { 0.07 })); }
            let own = s.url.is_empty();
            let tag = t(13., W::Bold, if own { ONA } else { MUTED }).mid();
            let tw = self.g.measure(&s.source, 150., tag).0 + 22.;
            let pill = r(a.x + 10., a.y + 8., tw, 26.);
            self.g.fill(pill, 13., if own { ACC } else { C(0xffffff, 0.1) });
            self.g.text(&s.source, pill, tag.center());
            let x = if s.on { self.g.icon(icons::CHECK, a.right() - 20., a.y + 21., 17., HI, false); 40. } else { 12. };
            let label = if s.label.trim().is_empty() || s.label == s.code { format!("{} {}", crate::lang::tl(&s.lang), i + 1) } else { s.label.clone() };
            self.g.text(&label, r(pill.right() + 10., a.y, a.right() - x - pill.right() - 10., a.h), t(16., W::Bold, HI).mid());
            self.hit(a, move |a| {
                match s.id {
                    Some(id) => {
                        a.ai_stop();
                        if let Some(p) = &mut a.pl { p.sub_done = true; p.own = None; p.cue.clear(); p.seen.clear(); }
                        if let Some(m) = &a.mpv { m.set("sid", &id.to_string()); }
                    }
                    None => a.use_sub(s.url.clone(), s.code.clone()),
                }
                a.set_delay(0.);
            });
        }
        self.unclip();
    }
    fn open_sources(&mut self) {
        let want = self.pl.as_ref().and_then(|p| p.want.clone());
        if self.det.video != want { let (ty, id) = (self.det.ty.clone(), self.det.id.clone()); self.load_details(&ty, &id, want); }
        self.src_menu = false;
        self.scrolls.remove("src");
        self.menu(Menu::Sources);
    }
    pub fn close_menu(&mut self) { self.popup.open = false; if let Some(p) = &mut self.pl { p.menu = Menu::None; p.moved = Instant::now(); } }
    fn player_menu(&mut self, menu: Menu, speed: f64) {
        if !self.popup.open {
            self.popup.start_at(menu, r(self.g.w - 180., self.g.h - 82., 46., 46.));
        }
        if menu == Menu::Party { if self.party.is_some() { self.party_menu(); } else { self.close_menu(); } return }
        if menu == Menu::Subs { return self.subs_menu() }
        if menu == Menu::Sources {
            let (w, h) = (480f32.min(self.g.w - 56.), (self.g.h - 200.).min(620.));
            let b = r(self.g.w - 28. - w, self.g.h - self.osd_h() - h, w, h);
            if !self.popup_at(b) { self.hit(b, |_| {}); return; }
            self.hit(b, |_| {});
            self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
            return self.sources(b);
        }
        type Item = (String, String, bool, Option<String>, std::rc::Rc<dyn Fn(&mut App)>);
        let mut items: Vec<Item> = vec![];
        let p = self.pl.as_ref().unwrap();
        if menu == Menu::Audio {
            for t in p.tracks.iter().filter(|t| t.kind == "audio") {
                let id = t.id.to_string();
                items.push((lang_ar(&t.lang), t.title.clone(), t.on, Some(t.lang.clone()), std::rc::Rc::new(move |a| if let Some(m) = &a.mpv { m.set("aid", &id) })));
            }
        } else {
            for v in [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.] { items.push((if v == 1. { "عادية".into() } else { format!("{v}×") }, String::new(), (speed - v).abs() < 0.01, None, std::rc::Rc::new(move |a| a.set_speed(v)))); }
        }
        let bh = (items.len() as f32 * 44. + 70.).min(self.g.h - 230.);
        let b = r(self.g.w - 400., self.g.h - self.osd_h() - bh, 372., bh);
        if !self.popup_at(b) { self.hit(b, |_| {}); return; }
        self.hit(b, |_| {});
        self.g.mirror(crate::lang::en().then_some(b.x + b.right()));
        self.g.text(if menu == Menu::Audio { "الصوت" } else { "سرعة التشغيل" }, r(b.x + 20., b.y + 14., b.w - 40., 34.), t(21., W::Black, HI));
        let area = r(b.x + 10., b.y + 56., b.w - 20., b.h - 66.);
        let off = self.scroll("menu", area, items.len() as f32 * 44., false);
        self.clip(area);
        for (i, (l, s, on, lang, f)) in items.into_iter().enumerate() {
            let a = r(area.x, area.y + i as f32 * 44. - off, area.w, 42.);
            if a.bottom() < area.y || a.y > area.bottom() { continue }
            if self.hov(a) || on { self.g.fill(a, 10., C(0xffffff, if on { 0.14 } else { 0.07 })); }
            let mut x = 12.;
            if let Some(l) = lang { self.flag_at(&l, r(a.x + 10., a.y + 10., 32., 22.)); x = 52.; }
            let y = if on { self.g.icon(icons::CHECK, a.right() - 20., a.y + 21., 17., HI, false); 40. } else { 12. };
            self.g.text(&l, r(a.x + 180., a.y, a.w - 180. - y, a.h), t(16., W::Bold, HI).mid());
            self.g.text(&s, r(a.x + x, a.y, 150., a.h), t(13., W::Medium, DIM).body().left().mid());
            self.hit(a, move |a| f(a));
        }
        self.unclip();
    }
    /// Starts the torrent server early; with `swarm` it also begins finding peers for this source.
    pub fn warm_source(&mut self, s: &Src, swarm: bool) {
        if !needs_server(&s.stream) { return }
        let mut s = s.clone();
        add_trackers(&mut s.stream);
        let _ = self.server.ensure(self.cfg.torrent);
        let StreamSource::Torrent { info_hash, announce, .. } = &s.stream.source else { return };
        let hash: String = info_hash.iter().map(|b| format!("{b:02x}")).collect();
        if !swarm || self.warmed == hash { return }
        let Some(url) = self.server.url() else { return };
        let sources: Vec<String> = announce.iter().map(|a| if a.starts_with("tracker:") || a.starts_with("dht:") { a.clone() } else { format!("tracker:{a}") }).collect();
        let body = serde_json::json!({ "torrent": { "infoHash": hash }, "peerSearch": { "sources": sources, "min": 40, "max": 150 }, "guessFileIdx": false }).to_string();
        let to = format!("{}/{hash}/create", url.trim_end_matches('/'));
        self.warmed = hash;
        crate::env::RT.spawn(async move { let _ = crate::env::HTTP.post(to).header("content-type", "application/json").body(body).send().await; });
    }
}
