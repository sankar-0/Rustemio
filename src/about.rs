//! What a source says about itself, sorted out. Add-ons put everything in one free text, each in its own order.
use crate::{app::*, gfx::*, icons};
use stremio_core::types::resource::{Stream, StreamSource};

#[derive(Default, Debug, PartialEq)]
pub struct About { pub res: &'static str, pub tags: Vec<&'static str>, pub sound: Vec<&'static str>, pub seeds: Option<u32>, pub size: Option<f32>, pub site: String, pub langs: Vec<&'static str>, pub file: String }

/// The words of a release name: "WEB-DL" and "web.dl" are both "web dl", with a space at each end.
fn words(s: &str) -> String { format!(" {} ", s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '+').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")) }
/// Size in GB: the number standing before its unit.
fn size_in(s: &str) -> Option<f32> {
    let s = s.replace('\u{a0}', " ").to_uppercase();
    let one = |s: &str| {
        for (unit, k) in [("TB", 1024.), ("TIB", 1024.), ("GB", 1.), ("GIB", 1.), ("MB", 1. / 1024.), ("MIB", 1. / 1024.)] {
            for (i, _) in s.match_indices(unit) {
                if s[i + unit.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '/') { continue }
                let head = s[..i].trim_end();
                let n: String = head.chars().rev().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect::<Vec<_>>().into_iter().rev().collect();
                if let Ok(n) = n.replace(',', ".").parse::<f32>() && n > 0. { return Some(n * k) }
            }
        }
        None
    };
    s.split('💾').nth(1).and_then(|x| one(x.lines().next()?)).or_else(|| one(&s))
}
fn lang_of(country: &str) -> Option<&'static str> {
    Some(match country {
        "GB" | "US" | "AU" | "CA" => "eng", "SA" | "EG" | "AE" | "KW" | "QA" | "IQ" | "MA" => "ara", "FR" => "fre", "ES" => "spa", "MX" => "spl", "DE" => "ger", "TR" => "tur", "IT" => "ita", "JP" => "jpn", "KR" => "kor",
        "RU" => "rus", "IN" => "hin", "PT" => "por", "BR" => "pob", "CN" => "chi", "TW" => "zht", "IR" => "per", "NL" => "dut", "PL" => "pol", "SE" => "swe", "NO" => "nor", "DK" => "dan", "FI" => "fin", "GR" => "gre", "IL" => "heb",
        "ID" => "ind", "MY" => "may", "TH" => "tha", "VN" => "vie", "RO" => "rum", "CZ" => "cze", "HU" => "hun", "BG" => "bul", "UA" => "ukr", "HR" => "hrv", "RS" => "srp", "SI" => "slv", "SK" => "slo", "LV" => "lav", "LT" => "lit", "EE" => "est", _ => return None,
    })
}
/// Flags are two letters of a country, each in its own sign.
fn langs_in(s: &str) -> Vec<&'static str> {
    let mut out = vec![];
    let mut first: Option<char> = None;
    for c in s.chars() {
        let Some(l) = (c as u32).checked_sub(0x1f1e6).filter(|n| *n < 26).map(|n| (b'A' + n as u8) as char) else { first = None; continue };
        match first.take() { Some(a) => if let Some(l) = lang_of(&format!("{a}{l}")) && !out.contains(&l) { out.push(l) }, None => first = Some(l) }
    }
    out
}

pub fn about(s: &Stream) -> About {
    let (name, desc, file) = (s.name.as_deref().unwrap_or(""), s.description.as_deref().unwrap_or(""), s.behavior_hints.filename.as_deref().unwrap_or(""));
    let all = format!("{name}\n{desc}\n{file}");
    let w = words(&all);
    let has = |k: &[&str]| k.iter().any(|k| w.contains(&format!(" {k} ")));
    let mut a = About { res: match lines_of(s) { 2160 => "4K", 1440 => "1440p", 1080 => "1080p", 720 => "720p", 480 => "480p", _ => "" }, ..Default::default() };
    let mut tag = |on: bool, t| if on { a.tags.push(t) };
    tag(["⚡", "[RD+]", "[TB+]", "[PM+]", "[AD+]"].iter().any(|k| all.contains(k)), "⚡");
    tag(has(&["dv", "dovi", "dolby vision"]), "DV");
    if has(&["hdr10+", "hdr10plus"]) { tag(true, "HDR10+") } else { tag(has(&["hdr", "hdr10"]), "HDR") }
    let rip = if has(&["cam", "hdcam", "camrip", "telesync", "hdts", "telecine"]) { "CAM" } else if has(&["remux", "bdremux"]) { "REMUX" } else if has(&["bluray", "blu ray", "bdrip", "brrip", "bdrips"]) { "BluRay" }
        else if has(&["web dl", "webdl"]) { "WEB-DL" } else if has(&["webrip", "web rip"]) { "WEBRip" } else if has(&["web"]) { "WEB" } else if has(&["hdtv", "tvrip"]) { "HDTV" } else if has(&["dvdrip", "dvd"]) { "DVD" } else { "" };
    tag(!rip.is_empty(), rip);
    let codec = if has(&["av1"]) { "AV1" } else if has(&["x265", "h265", "h 265", "hevc"]) { "HEVC" } else if has(&["x264", "h264", "h 264", "avc"]) { "H.264" } else { "" };
    tag(!codec.is_empty(), codec);
    tag(has(&["3d"]), "3D");
    let mut say = |on: bool, t| if on { a.sound.push(t) };
    say(has(&["atmos"]), "Atmos");
    let kind = if has(&["truehd"]) { "TrueHD" } else if has(&["dts hd", "dts x"]) { "DTS-HD" } else if has(&["dts"]) { "DTS" } else if ["ddp", "eac3", "dd+", "e ac3", "e ac 3"].iter().any(|k| w.contains(&format!(" {k}"))) { "DD+" }
        else if has(&["ac3", "dd5 1", "dd 5 1", "dd2 0"]) { "DD" } else if has(&["flac"]) { "FLAC" } else if has(&["opus"]) { "Opus" } else if w.contains(" aac") { "AAC" } else { "" };
    say(!kind.is_empty(), kind);
    if w.contains("7 1 ") { say(true, "7.1") } else if w.contains("5 1 ") { say(true, "5.1") }
    a.seeds = num_after(&all.to_lowercase(), &["👤", "👥", "🌱", "seeders", "seeds"]).map(|n| n as u32);
    a.size = s.behavior_hints.video_size.filter(|n| *n > 1 << 20).map(|n| n as f32 / (1u64 << 30) as f32).or_else(|| size_in(&all));
    a.site = ["⚙️", "⚙", "🔎", "🌐", "🔗"].iter().find_map(|m| desc.split(m).nth(1)).map(|x| x.trim_start_matches('\u{fe0f}').lines().next().unwrap_or("").trim().chars().take(22).collect()).unwrap_or_default();
    a.langs = langs_in(&all);
    if (has(&["arabic"]) || all.contains("مدبلج") || all.contains("مترجم")) && !a.langs.contains(&"ara") { a.langs.push("ara"); }
    // His language is what he looks for among twenty flags.
    a.langs.sort_by_key(|l| match *l { "ara" => 0, "eng" => 1, _ => 2 });
    let line = desc.lines().map(str::trim).find(|l| !l.is_empty() && !l.contains(['👤', '💾', '⚙']));
    a.file = if file.is_empty() { line.unwrap_or("").into() } else { file.into() };
    a
}
/// How far a file is squeezed below what its picture needs: 0 not at all, 1 half of it, 2 a quarter. Unknown sizes count as fine.
pub fn squeezed(s: &Stream, minutes: f32) -> f32 {
    let a = about(s);
    let Some(gb) = a.size.filter(|_| minutes > 1.) else { return 0. };
    // The newer ways of packing get by with less.
    let gain = if a.tags.contains(&"AV1") { 2. } else if a.tags.contains(&"HEVC") { 1.7 } else { 1. };
    let need = match lines_of(s) { 2160 => 16., 1440 => 9., 1080 => 6., 720 => 3., _ => return 0. };
    (need / (gb * 8192. / (minutes * 60.) * gain)).log2().max(0.)
}
/// Whether the wanted sound is in a source, as far as its text tells: 1 yes, 0 unknown, -1 most likely another one.
/// Releases that say nothing carry the sound the title was made with.
pub fn tongue(s: &Stream, want: &str, origin: &str) -> i8 {
    if want.is_empty() { return 0 }
    let all = format!("{}\n{}\n{}", s.name.as_deref().unwrap_or(""), s.description.as_deref().unwrap_or(""), s.behavior_hints.filename.as_deref().unwrap_or(""));
    let flags = langs_in(&all);
    let (mut said, mut two, mut dub) = (vec![], false, false);
    for line in all.lines() {
        let w = words(line);
        let w: Vec<&str> = w.split_whitespace().collect();
        // "The Italian Job": what stands before the year, the episode or the quality is the title.
        let year = |t: &str| t.len() == 4 && (t.starts_with("19") || t.starts_with("20")) && t.bytes().all(|b| b.is_ascii_digit());
        let ep = |t: &str| t.starts_with('s') && t[1..].starts_with(|c: char| c.is_ascii_digit());
        let from = w.iter().position(|t| year(t) || ep(t) || ["2160p", "1080p", "720p", "480p", "4k"].contains(t)).unwrap_or(w.len());
        let sub = |i: usize| w.get(i).is_some_and(|t| t.starts_with("sub") || t.ends_with("sub") || t.ends_with("subs"));
        for (i, t) in w.iter().enumerate() {
            match *t {
                "dual" => two = true,
                "multi" if !sub(i + 1) => two = true,
                "dubbed" | "dub" => dub = true,
                _ => {}
            }
            if i < from || sub(i + 1) || (1..4).any(|n| i >= n && sub(i - n)) { continue }
            said.push(match *t {
                "english" | "eng" => "eng", "arabic" | "ara" => "ara", "japanese" | "jpn" | "jap" => "jpn", "korean" | "kor" => "kor", "french" | "truefrench" | "vff" => "fre", "italian" | "ita" => "ita", "spanish" | "castellano" | "esp" => "spa", "latino" => "spl",
                "german" | "ger" => "ger", "hindi" | "hin" => "hin", "turkish" | "tur" => "tur", "russian" | "rus" => "rus", "dublado" => "pob", "tamil" => "tam", "telugu" => "tel", "polish" => "pol", "chinese" | "mandarin" => "chi", _ => continue,
            });
        }
    }
    if all.contains("مدبلج") { said.push("ara"); }
    if said.contains(&want) || flags.contains(&want) { return 1 }
    if want == origin {
        if two { 1 } else if !said.is_empty() || dub && want != "eng" { -1 }
        // A lone English flag beside a Japanese title often means its subtitles.
        else if flags.is_empty() { 1 } else if flags == ["eng"] { 0 } else { -1 }
    } else if want == "eng" && (two || dub && said.is_empty() && flags.is_empty()) { 1 } else { 0 }
}
pub fn size_text(gb: f32) -> String { if gb >= 100. { format!("{gb:.0} GB") } else if gb >= 1. { format!("{gb:.1} GB") } else { format!("{:.0} MB", gb * 1024.) } }

pub const ROW: f32 = 108.;
impl App {
    /// One source: quality and kind, then people, size, place and sound with their signs, then languages and the file's name.
    pub fn about_row(&mut self, s: &Src, a: R, hot: bool) {
        let i = about(&s.stream);
        let (right, end) = (a.right() - 16., a.x + 104.);
        let mut x = right;
        // Without a quality its own name says the most.
        let name = s.title.lines().next().unwrap_or("").to_string();
        // What the file itself says goes before what its name claims.
        let real = self.race_size(s);
        let res = real.map_or(i.res, |(w, h)| crate::index::class(w, h));
        let big: &str = if res.is_empty() { &name } else { res };
        let st = t(if res.is_empty() { 15. } else { 21. }, W::Black, HI).mid();
        let w = self.g.measure(big, 260., st).0 + 2.;
        self.g.text(big, r(x - w, a.y + 8., w, 30.), st);
        x -= w + 10.;
        if let Some((w, h)) = real {
            let (text, st) = (format!("{w}×{h}"), t(12.5, W::Bold, ONA).center().mid().verbatim());
            let w = self.g.measure(&text, 140., st).0 + 16.;
            let b = r(x - w, a.y + 12., w, 23.);
            self.g.fill(b, 7., ACC);
            self.g.text(&text, b, st);
            x -= w + 6.;
        }
        for tag in &i.tags {
            let st = t(12.5, W::Bold, if *tag == "CAM" { raw(0xff8a80) } else { HI }).center().mid().verbatim();
            let w = self.g.measure(tag, 120., st).0 + 16.;
            if x - w < end { break }
            let b = r(x - w, a.y + 12., w, 23.);
            self.g.fill(b, 7., C(0xffffff, 0.11));
            self.g.text(tag, b, st);
            x -= w + 6.;
        }
        // People come first: they decide how soon it starts.
        let mut x = right;
        let torrent = matches!(s.stream.source, StreamSource::Torrent { .. });
        let mut facts: Vec<(&'static str, String, C)> = vec![];
        if let Some(n) = i.seeds { facts.push((icons::USER, n.to_string(), if n >= 20 { raw(0x8fe0a0) } else if n >= 5 { raw(0xf2d479) } else { raw(0xff8a80) })); }
        if let Some(n) = self.race_speed(s) { facts.push((icons::SPEED, format!("{:.1} MB/s", n as f64 / 1e6), if n > 2_000_000 { raw(0x8fe0a0) } else if n > 700_000 { raw(0xf2d479) } else { raw(0xff8a80) })); }
        if let Some(n) = i.size { facts.push((icons::DISK, size_text(n), HI)); }
        if !i.sound.is_empty() { facts.push((icons::AUDIO, i.sound.join(" "), MUTED)); }
        let site = if i.site.is_empty() { s.addon.clone() } else { i.site.clone() };
        if !site.is_empty() { facts.push((if torrent { icons::GLOBE } else { icons::LINK }, site, MUTED)); }
        for (icon, text, c) in facts {
            let st = t(14., W::Bold, c).mid().verbatim();
            let w = self.g.measure(&text, 220., st).0 + 2.;
            if x - w - 22. < a.x + 52. { continue }
            self.g.icon(icon, x - 8., a.y + 56., 16., c, false);
            self.g.text(&text, r(x - 22. - w, a.y + 44., w, 24.), st);
            x -= w + 38.;
        }
        let mut x = right;
        for l in i.langs.iter().take(4) { self.flag_at(l, r(x - 22., a.y + 77., 22., 15.)); x -= 28.; }
        if i.langs.len() > 4 { let n = format!("+{}", i.langs.len() - 4); self.g.text(&n, r(x - 30., a.y + 73., 28., 22.), t(12.5, W::Bold, MUTED).mid().verbatim()); x -= 34.; }
        if !i.langs.is_empty() { x -= 4.; }
        self.g.text(&i.file, r(a.x + 52., a.y + 73., x - a.x - 52., 22.), t(12.5, W::Medium, if hot { MUTED } else { DIM }).body().mid().verbatim());
        self.g.icon(icons::PLAY, a.x + 28., a.bottom() - 26., 20., C(0xffffff, if hot { 1. } else { 0.4 }), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(name: &str, desc: &str) -> Stream { serde_json::from_value(serde_json::json!({ "infoHash": "ec13e3962229a9418eb50d395380ac0e2b7aac5b", "name": name, "description": desc })).unwrap() }
    #[test]
    fn knows_squeezed_files() {
        let of = |d: &str, min| squeezed(&s("Torrentio\n1080p", d), min);
        assert!(of("Show S01E01 1080p HEVC x265\n👤 285 💾 208 MB", 24.) > 1.);
        assert!(of("Show S01E01 1080p HEVC x265\n👤 88 💾 860 MB", 24.) == 0.);
        assert!(of("Show S01E01 1080p AV1\n👤 199 💾 415 MB", 24.) < 0.6);
        assert!(of("Show S01E01 1080p", 24.) == 0. && of("Show 1080p\n💾 200 MB", 0.) == 0.);
    }
    #[test]
    fn hears_the_language() {
        let of = |d: &str, want, origin| tongue(&s("Torrentio\n1080p", d), want, origin);
        assert_eq!(of("[SubsPlease] Black Clover - 02 (1080p)", "jpn", "jpn"), 1);
        assert_eq!(of("Black Clover S01E02 1080p Dual Audio x264", "jpn", "jpn"), 1);
        assert_eq!(of("Black Clover S01E02 1080p English Dubbed", "jpn", "jpn"), -1);
        assert_eq!(of("Black Clover S01E02 1080p English Dubbed", "eng", "jpn"), 1);
        assert_eq!(of("Black Clover S01E02 1080p Eng Sub", "jpn", "jpn"), 1);
        assert_eq!(of("The Italian Job 2003 1080p BluRay", "eng", "eng"), 1);
        assert_eq!(of("The Matrix 1999 1080p iTA\n🇮🇹", "eng", "eng"), -1);
        assert_eq!(of("The Matrix 1999 1080p ita eng sub ita\n🇬🇧 / 🇮🇹", "eng", "eng"), 1);
        assert_eq!((of("The Matrix 1999 1080p Arabic", "ara", "eng"), of("The Matrix 1999 1080p", "ara", "eng"), of("x", "", "")), (1, 0, 0));
        assert_eq!(of("The Matrix 1999 1080p Arabic Sub", "ara", "eng"), 0);
    }
    #[test]
    fn reads_sources() {
        let a = about(&s("Torrentio\n4k DV | HDR10+", "The Matrix (1999) 2160p H265 BluRay Rip 10 bit DV HDR10+ ita eng AC3 5.1 sub ita eng Licdom\n👤 42 💾 4 GB ⚙️ TorrentGalaxy\n🇬🇧 / 🇮🇹"));
        assert_eq!((a.res, a.tags.clone(), a.sound.clone()), ("4K", vec!["DV", "HDR10+", "BluRay", "HEVC"], vec!["DD", "5.1"]));
        assert_eq!((a.seeds, a.size, a.site.as_str(), a.langs.clone()), (Some(42), Some(4.), "TorrentGalaxy", vec!["eng", "ita"]));
        assert!(a.file.starts_with("The Matrix (1999)"));
        let a = about(&s("X 1080p", "Show.S01E01.1080p.WEB-DL.DDP5.1.Atmos.x264-A.mkv\n👤 3 💾 710.3 MB ⚙️ EXT"));
        assert_eq!((a.tags.clone(), a.sound.clone(), size_text(a.size.unwrap())), (vec!["WEB-DL", "H.264"], vec!["Atmos", "DD+", "5.1"], "710 MB".into()));
        let a = about(&s("Something", "no details"));
        assert_eq!((a.res, a.seeds, a.size, a.file.as_str()), ("", None, None, "no details"));
    }
}
