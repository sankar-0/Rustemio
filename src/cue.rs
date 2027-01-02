//! Lines of a subtitle: reading the files, mending the text, and what is said when. The iPhone app uses this file too.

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
    if !is_arabic(s) { return s.into() }
    let mut c: Vec<char> = s.chars().collect();
    for (o, e) in [('(', ')'), ('[', ']'), ('«', '»')] { pairs(&mut c, o, e); }
    // A lone quote may go on in the next line of a film, so only one stuck in the middle is a mistake.
    let quotes: Vec<usize> = (0..c.len()).filter(|i| c[*i] == '"').collect();
    if let [i] = quotes[..] && c[..i].iter().any(|c| c.is_alphanumeric()) && c[i + 1..].iter().any(|c| c.is_alphanumeric()) && !c[i - 1].is_ascii_digit() { c.remove(i); }
    let mut out: Vec<char> = Vec::with_capacity(c.len());
    let mut arabic = false;
    for i in 0..c.len() {
        if c[i].is_alphabetic() { arabic = is_arabic(c[i].encode_utf8(&mut [0; 4])); }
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
            Some(m) if mark(m) && is_arabic(l) && !it.as_str().starts_with(mark) && !it.as_str().starts_with(|c: char| c.is_ascii_digit()) && !l.ends_with(mark) => format!("{}{m}", it.as_str().trim_start()),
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
pub fn line_at(v: &[Cue], t: f64) -> String {
    let upto = v.partition_point(|c| c.at <= t);
    let on: Vec<&str> = v[upto.saturating_sub(12)..upto].iter().filter(|c| t < c.end).map(|c| c.text.as_str()).collect();
    on.join("\n")
}
/// Spelling differences that should not hide a match: hamza forms, ta marbuta, vowel marks, case.
pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !matches!(c, '\u{64b}'..='\u{652}' | '\u{640}' | '\u{200e}' | '\u{200f}')).map(|c| match c { 'أ' | 'إ' | 'آ' => 'ا', 'ة' => 'ه', 'ى' => 'ي', c => c }).collect()
}

/// Drops notes for the hard of hearing: [music], (laughs), ♪.
pub fn spoken(s: &str) -> String {
    let line = |l: &str| {
        let (mut out, mut deep) = (String::new(), 0);
        for c in l.chars() { match c { '[' | '(' | '（' | '【' => deep += 1, ']' | ')' | '）' | '】' => deep = (deep - 1).max(0), '♪' | '♫' => {} c if deep == 0 => out.push(c), _ => {} } }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    s.lines().map(line).filter(|l| l.chars().any(|c| c.is_alphanumeric())).collect::<Vec<_>>().join("\n")
}

pub fn is_arabic(s: &str) -> bool { s.chars().any(|c| matches!(c, '\u{600}'..='\u{6ff}' | '\u{750}'..='\u{77f}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')) }
