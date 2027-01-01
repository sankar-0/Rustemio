//! Custom CSS overrides (`data/custom.css`) for native Direct2D styling.
use crate::env::DATA;
use std::{path::PathBuf, time::SystemTime};

#[derive(Clone, Default, Debug)]
pub struct Overrides {
    pub bg: Option<u32>,
    pub panel: Option<u32>,
    pub raise: Option<u32>,
    pub accent: Option<u32>,
    pub text: Option<u32>,
    pub muted: Option<u32>,
    pub radius: Option<f32>,
    pub poster: Option<u32>,
    pub glass: Option<u8>,
    pub card_gap: Option<f32>,
    pub mtime: Option<SystemTime>,
}

pub const TEMPLATE: &str = r#"/* Rustemio Custom CSS — save this file to apply live changes!
   Supported variables inside :root { ... } :
   --bg: #050506;          (Main background color)
   --panel: #101012;       (Panels and cards color)
   --raise: #17171a;       (Elevated surface color)
   --accent: #60a5fa;      (Primary highlight / buttons color)
   --text: #ffffff;        (Primary text color)
   --muted: #a3a3ab;       (Secondary text color)
   --radius: 16px;         (Corner roundness, 0px to 32px)
   --poster-size: 100%;    (Poster scale, 60% to 160%)
   --card-gap: 16px;       (Gap between cards, 4px to 40px)
   --glass: clear;         (off | clear | frosted)
*/

:root {
    /* Uncomment any line below to customize: */
    /* --bg: #07080d; */
    /* --panel: #121420; */
    /* --accent: #38bdf8; */
    /* --radius: 18px; */
}
"#;

pub fn file_path() -> PathBuf {
    DATA.join("custom.css")
}

pub fn ensure_template() -> PathBuf {
    let p = file_path();
    if !p.exists() {
        let _ = std::fs::write(&p, TEMPLATE);
    }
    p
}

fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() == 6 {
        u32::from_str_radix(s, 16).ok()
    } else if s.len() == 3 {
        let b: Vec<u8> = s.bytes().collect();
        let hex = format!("{0}{0}{1}{1}{2}{2}", b[0] as char, b[1] as char, b[2] as char);
        u32::from_str_radix(&hex, 16).ok()
    } else {
        None
    }
}

fn parse_num(s: &str) -> Option<f32> {
    let s = s.trim().trim_end_matches("px").trim_end_matches('%').trim();
    s.parse::<f32>().ok()
}

pub fn parse(src: &str) -> Overrides {
    // Strip /* ... */ CSS comments.
    let mut clean = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find("/*") {
        clean.push_str(&rest[..i]);
        match rest[i + 2..].find("*/") {
            Some(j) => rest = &rest[i + 2 + j + 2..],
            None => { rest = ""; break; }
        }
    }
    clean.push_str(rest);

    let mut o = Overrides::default();
    for part in clean.split([';', '{', '}']) {
        let Some((k, v)) = part.split_once(':') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim();
        if v.is_empty() { continue; }
        match k.as_str() {
            "--bg" | "--background" | "background" | "background-color" => if let Some(c) = parse_hex(v) { o.bg = Some(c); },
            "--panel" | "--surface" => if let Some(c) = parse_hex(v) { o.panel = Some(c); },
            "--raise" | "--card" => if let Some(c) = parse_hex(v) { o.raise = Some(c); },
            "--accent" | "--primary" => if let Some(c) = parse_hex(v) { o.accent = Some(c); },
            "--text" | "--fg" | "color" => if let Some(c) = parse_hex(v) { o.text = Some(c); },
            "--muted" | "--dim" => if let Some(c) = parse_hex(v) { o.muted = Some(c); },
            "--radius" | "--border-radius" | "border-radius" => if let Some(n) = parse_num(v) { o.radius = Some((n / 14.).clamp(0.02, 2.4)); },
            "--poster-size" | "--poster" => if let Some(n) = parse_num(v) { o.poster = Some(n.round().clamp(60., 160.) as u32); },
            "--card-gap" | "--gap" => if let Some(n) = parse_num(v) { o.card_gap = Some(n.clamp(4., 40.)); },
            "--glass" => match v.to_ascii_lowercase().as_str() {
                "off" | "none" | "0" => o.glass = Some(0),
                "clear" | "1" => o.glass = Some(1),
                "frosted" | "blur" | "2" => o.glass = Some(2),
                _ => {}
            },
            _ => {}
        }
    }
    o
}

pub fn load() -> Overrides {
    let p = file_path();
    let mtime = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok());
    let Ok(src) = std::fs::read_to_string(&p) else { return Overrides { mtime, ..Default::default() } };
    let mut o = parse(&src);
    o.mtime = mtime;
    o
}

pub fn changed(prev: Option<SystemTime>) -> bool {
    let cur = std::fs::metadata(file_path()).ok().and_then(|m| m.modified().ok());
    cur != prev
}
