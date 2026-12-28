//! Finds the byte where a given second starts, from an MP4 or MKV file's own index.

pub fn be(b: &[u8]) -> u64 { b.iter().fold(0, |a, &x| a << 8 | x as u64) }
pub fn at(b: &[u8], i: usize, n: usize) -> Option<u64> { b.get(i..i + n).map(be) }

// ---- MP4
/// Child boxes as (type, contents); a box cut short by the buffer is left out.
pub fn boxes(b: &[u8]) -> Vec<(&[u8], &[u8])> {
    let (mut v, mut i) = (vec![], 0);
    while let (Some(n), Some(ty)) = (at(b, i, 4), b.get(i + 4..i + 8)) {
        let (h, n) = if n == 1 { (16, at(b, i + 8, 8).unwrap_or(0) as usize) } else { (8, n as usize) };
        let Some(end) = i.checked_add(n) else { break };
        let Some(d) = b.get(i + h..end) else { break };
        v.push((ty, d));
        i = end;
    }
    v
}
pub fn child<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> { path.iter().try_fold(b, |b, p| boxes(b).into_iter().find(|x| x.0 == &p[..]).map(|x| x.1)) }
fn mp4_seek(moov: &[u8], secs: f64) -> Option<u64> {
    let moov = child(moov, &[b"moov"])?;
    let mdia = boxes(moov).into_iter().filter(|b| b.0 == b"trak").filter_map(|b| child(b.1, &[b"mdia"])).find(|m| child(m, &[b"hdlr"]).is_some_and(|h| h.get(8..12) == Some(b"vide")))?;
    let mdhd = child(mdia, &[b"mdhd"])?;
    let scale = at(mdhd, if mdhd.first() == Some(&1) { 20 } else { 12 }, 4)?;
    let st = child(mdia, &[b"minf", b"stbl"])?;
    let (want, mut t, mut s) = ((secs * scale as f64) as u64, 0u64, 0u64);
    let stts = child(st, &[b"stts"])?;
    for i in 0..at(stts, 4, 4)? as usize {
        let (n, d) = (at(stts, 8 + i * 8, 4)?, at(stts, 12 + i * 8, 4)?);
        if t + n * d > want { s += (want - t) / d.max(1); break }
        t += n * d;
        s += n;
    }
    // Back to the picture that can be decoded on its own.
    if let Some(k) = child(st, &[b"stss"]) { s = (0..at(k, 4, 4)? as usize).map_while(|i| at(k, 8 + i * 4, 4)).take_while(|k| *k <= s + 1).last()? - 1; }
    let stsc = child(st, &[b"stsc"])?;
    let runs: Vec<(u64, u64)> = (0..at(stsc, 4, 4)? as usize).filter_map(|i| Some((at(stsc, 8 + i * 12, 4)?, at(stsc, 12 + i * 12, 4)?))).collect();
    let (mut chunk, mut first) = (0, 0);
    for (i, (c, per)) in runs.iter().enumerate() {
        let n = runs.get(i + 1).map_or(u64::MAX / 2 / (*per).max(1), |x| x.0 - c);
        let k = (s - first) / (*per).max(1);
        if k < n { chunk = c - 1 + k; first += k * per; break }
        first += n * per;
    }
    // A damaged table must not send this counting forever.
    if first > s || s - first > 100_000 { return None }
    let base = match (child(st, &[b"stco"]), child(st, &[b"co64"])) { (Some(o), _) => at(o, 8 + chunk as usize * 4, 4)?, (_, Some(o)) => at(o, 8 + chunk as usize * 8, 8)?, _ => return None };
    let stsz = child(st, &[b"stsz"])?;
    let fixed = at(stsz, 4, 4)?;
    Some(base + (first..s).map(|i| if fixed > 0 { fixed } else { at(stsz, 12 + i as usize * 4, 4).unwrap_or(0) }).sum::<u64>())
}

// ---- MKV
/// Element id, where its contents start, and their length (`None`: runs to the end of its parent).
pub fn element(b: &[u8], i: usize) -> Option<(u64, usize, Option<usize>)> {
    let n = b.get(i)?.leading_zeros() as usize + 1;
    let id = at(b, i, n)?;
    let j = i + n;
    let m = b.get(j)?.leading_zeros() as usize + 1;
    if m > 8 { return None }
    let (v, all) = (at(b, j, m)?, (1u64 << (7 * m)) - 1);
    Some((id, j + m, (v & all != all).then_some((v & all) as usize)))
}
/// Complete children inside `b`.
pub fn kids(b: &[u8]) -> Vec<(u64, &[u8])> {
    let (mut v, mut i) = (vec![], 0);
    while let Some((id, s, Some(n))) = element(b, i) { let Some(d) = s.checked_add(n).and_then(|e| b.get(s..e)) else { break }; v.push((id, d)); i = s + n; }
    v
}
pub fn get<'a>(b: &'a [u8], id: u64) -> Option<&'a [u8]> { kids(b).into_iter().find(|k| k.0 == id).map(|k| k.1) }
/// Start of the segment's contents; every position in the file counts from there.
pub fn segment(head: &[u8]) -> Option<usize> {
    let (id, s, n) = element(head, 0)?;
    if id != 0x1A45DFA3 { return None }
    let (id, s, _) = element(head, s + n?)?;
    (id == 0x18538067).then_some(s)
}
fn mkv_seek(head: &[u8], cues: &[u8], secs: f64) -> Option<u64> {
    let base = segment(head)?;
    let scale = get(&head[base..], 0x1549A966).and_then(|i| get(i, 0x2AD7B1)).map_or(1_000_000, be);
    let want = (secs * 1e9 / scale as f64) as u64;
    let (id, s, n) = element(cues, 0)?;
    if id != 0x1C53BB6B { return None }
    let d = cues.get(s..(s + n?).min(cues.len()))?;
    let p = kids(d).into_iter().filter(|k| k.0 == 0xBB).map(|k| k.1).take_while(|p| get(p, 0xB3).map_or(0, be) <= want).last()?;
    Some(base as u64 + be(get(get(p, 0xB7)?, 0xF1)?))
}

/// Where the index lives, judging by the first bytes of the file.
pub fn index_at(head: &[u8]) -> Option<u64> {
    if let Some(base) = segment(head) {
        let seek = get(&head[base..], 0x114D9B74)?;
        let p = kids(seek).into_iter().filter(|k| k.0 == 0x4DBB).find(|k| get(k.1, 0x53AB).map(be) == Some(0x1C53BB6B))?;
        return Some(base as u64 + be(get(p.1, 0x53AC)?));
    }
    if head.get(4..8)? != b"ftyp" { return None }
    let mut i = 0u64;
    loop {
        let n = at(head, i as usize, 4)?;
        if head.get(i as usize + 4..i as usize + 8)? == b"moov" { return Some(i) }
        let n = if n == 1 { at(head, i as usize + 8, 8)? } else { n };
        // The last box may lie far beyond the bytes at hand: whatever follows the film itself is the index.
        let media = head.get(i as usize + 4..i as usize + 8)? == b"mdat";
        if n < 8 { return None }
        i += n;
        if media && i as usize + 8 > head.len() { return Some(i) }
    }
}
/// What a player reads before the first picture, judging by the first bytes of the file: how far into the start, and which
/// other places. Players open the index of MP4 and AVI files at once, and every element an MKV lists besides its cues.
pub fn wanted(head: &[u8], total: u64) -> (u64, Vec<(u64, u64)>) {
    const MB: u64 = 1 << 20;
    let last = total.saturating_sub(1);
    let mut far = vec![];
    if let Some(base) = segment(head) {
        // Fonts and covers in front of the film are jumped over; what comes right behind them is not.
        if let Some(end) = files_end(head, base) && end > MB && end < total { far.push((end, (end + MB / 2).min(last))); }
        for k in get(&head[base..], 0x114D9B74).map(kids).unwrap_or_default().into_iter().filter(|k| k.0 == 0x4DBB) {
            let (Some(id), Some(p)) = (get(k.1, 0x53AB).map(be), get(k.1, 0x53AC).map(be)) else { continue };
            let p = base as u64 + p;
            if !matches!(id, 0x1C53BB6B | 0x1F43B675 | 0x1941A469) && p > MB && p < total { far.push((p, (p + MB / 4).min(last))); }
        }
    } else if head.get(..4) == Some(b"RIFF") && head.get(8..12) == Some(b"AVI ") {
        let (mut i, le) = (12usize, |i: usize| head.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as u64));
        while let Some(n) = le(i + 4) {
            let next = i as u64 + 8 + n + (n & 1);
            if head.get(i + 8..i + 12) == Some(b"movi") { if next > MB && next < total { far.push((next, last.min(next + 6 * MB))); } break }
            i = next as usize;
        }
    } else if let Some(i) = index_at(head) {
        if i as usize + 8 > head.len() { if i < total { far.push((i, last.min(i + 12 * MB))); } }
        else if let Some(n) = at(head, i as usize, 4) { return ((i + n + MB / 2).clamp(MB, 12 * MB).min(total), far) }
    }
    (MB.min(total), far)
}
/// Where the files packed into an MKV end, when they come before the film.
fn files_end(head: &[u8], base: usize) -> Option<u64> {
    let mut i = base;
    loop {
        let (id, s, n) = element(head, i)?;
        if id == 0x1F43B675 { return None }
        let end = s.checked_add(n?)?;
        if id == 0x1941A469 { return Some(end as u64) }
        i = end;
    }
}
/// Width and height of the picture, from the start of a file or of an MP4's index.
pub fn picture(b: &[u8]) -> Option<(u32, u32)> {
    let (w, h) = if let Some(base) = segment(b) {
        let tracks = get(&b[base..], 0x1654AE6B)?;
        let v = kids(tracks).into_iter().filter(|k| k.0 == 0xAE).find_map(|k| get(k.1, 0xE0))?;
        (be(get(v, 0xB0)?), be(get(v, 0xBA)?))
    } else {
        // Looked for by name, as the boxes around it are seldom complete here.
        let i = b.windows(4).enumerate().filter(|x| x.1 == b"stsd").map(|x| x.0)
            .find(|i| b.get(i + 16..i + 20).is_some_and(|t| [b"avc1", b"avc3", b"hvc1", b"hev1", b"dvh1", b"dvhe", b"av01", b"vp09", b"mp4v"].iter().any(|k| t == &k[..])))?;
        (at(b, i + 16 + 28, 2)?, at(b, i + 16 + 30, 2)?)
    };
    ((64..=16384).contains(&w) && (64..=16384).contains(&h)).then_some((w as u32, h as u32))
}
/// The quality a picture of this size counts as. Wide films lack the black bars: 3840x1600 is all there is of a 4K one.
pub fn class(w: u32, h: u32) -> &'static str {
    let at = |x, y| w >= x || h >= y;
    if at(3200, 1800) { "4K" } else if at(2240, 1300) { "1440p" } else if at(1700, 1000) { "1080p" } else if at(1100, 650) { "720p" } else { "480p" }
}
/// Full size of the index, told by its first bytes.
pub fn index_len(b: &[u8]) -> Option<usize> {
    if b.get(4..8)? == b"moov" { return at(b, 0, 4).map(|n| n as usize) }
    let (id, s, n) = element(b, 0)?;
    if id == 0x1C53BB6B { s.checked_add(n?) } else { None }
}
/// Byte offset at which playback from `secs` starts reading.
pub fn seek(head: &[u8], index: &[u8], secs: f64) -> Option<u64> { if segment(head).is_some() { mkv_seek(head, index, secs) } else { mp4_seek(index, secs) } }

#[cfg(test)]
mod tests {
    use super::*;
    fn bx(ty: &[u8], d: &[u8]) -> Vec<u8> { [&(d.len() as u32 + 8).to_be_bytes()[..], ty, d].concat() }
    fn w(v: &[u32]) -> Vec<u8> { v.iter().flat_map(|x| x.to_be_bytes()).collect() }
    fn el(id: &[u8], d: &[u8]) -> Vec<u8> { [id, &[0x40 | (d.len() >> 8) as u8, d.len() as u8], d].concat() }
    #[test]
    fn mp4() {
        // 10 pictures of 1 s, two per chunk, 100 bytes each, keyframes at 1, 4 and 8.
        let st = [bx(b"stts", &w(&[0, 1, 10, 1000])), bx(b"stss", &w(&[0, 3, 1, 4, 8])), bx(b"stsc", &w(&[0, 1, 1, 2, 1])), bx(b"stsz", &w(&[0, 100, 10])), bx(b"stco", &w(&[0, 5, 1000, 2000, 3000, 4000, 5000]))].concat();
        let mdia = [bx(b"mdhd", &w(&[0, 0, 0, 1000, 10000, 0])), bx(b"hdlr", &[&w(&[0, 0])[..], b"vide", &[0; 12]].concat()), bx(b"minf", &bx(b"stbl", &st))].concat();
        let moov = bx(b"moov", &bx(b"trak", &bx(b"mdia", &mdia)));
        let head = [bx(b"ftyp", b"isom"), w(&[5000]), b"mdat".to_vec(), vec![0; 100]].concat();
        assert_eq!(index_at(&head), Some(5012));
        // 6 s falls back to the keyframe at sample 4: second chunk, second picture.
        assert_eq!(seek(&head, &moov, 6.5), Some(2100));
        assert_eq!(seek(&head, &moov, 0.), Some(1000));
        assert_eq!(index_len(&moov), Some(moov.len()));
        assert_eq!(seek(&head, &moov, 9.), Some(4100));
    }
    #[test]
    fn picture_size() {
        let vid = el(&[0xE0], &[el(&[0xB0], &[0x0F, 0x00]), el(&[0xBA], &[0x06, 0x40])].concat());
        let tracks = el(&[0x16, 0x54, 0xAE, 0x6B], &[el(&[0xAE], &[0x83, 0x81, 2]), el(&[0xAE], &vid)].concat());
        let mkv = [el(&[0x1A, 0x45, 0xDF, 0xA3], &[]), vec![0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], tracks].concat();
        assert_eq!(picture(&mkv), Some((3840, 1600)));
        let entry = [vec![0; 24], vec![0x07, 0x80, 0x03, 0x20], vec![0; 50]].concat();
        let mp4 = [bx(b"ftyp", b"isom"), bx(b"stsd", &[w(&[0, 1]), bx(b"mp4a", &[0; 40])].concat()), bx(b"stsd", &[w(&[0, 1]), bx(b"hvc1", &entry)].concat())].concat();
        assert_eq!(picture(&mp4), Some((1920, 800)));
        assert_eq!(picture(b"whatever"), None);
        assert_eq!([class(3840, 1600), class(1920, 800), class(1440, 1080), class(1280, 536), class(720, 480)], ["4K", "1080p", "1080p", "720p", "480p"]);
    }
    #[test]
    fn before_the_first_picture() {
        let total = 100 << 20;
        // Film first, index behind it.
        let head = [bx(b"ftyp", b"isom"), w(&[5 << 20]), b"mdat".to_vec(), vec![0; 100]].concat();
        assert_eq!(wanted(&head, total), (1 << 20, vec![((5 << 20) + 12, (17 << 20) + 12)]));
        // A big index in front.
        let head = [bx(b"ftyp", b"isom"), w(&[3 << 20]), b"moov".to_vec(), vec![0; 100]].concat();
        assert_eq!(wanted(&head, total), (12 + (7 << 19), vec![]));
        let avi = [b"RIFF\0\0\0\0AVI LIST\x04\0\0\0hdrlLIST".to_vec(), (50u32 << 20).to_le_bytes().to_vec(), b"movi".to_vec()].concat();
        assert_eq!(wanted(&avi, 52 << 20), (1 << 20, vec![((50 << 20) + 32, (52 << 20) - 1)]));
        assert_eq!(wanted(b"whatever", 500), (500, vec![]));
    }
    #[test]
    fn mkv() {
        let sk = el(&[0x4D, 0xBB], &[el(&[0x53, 0xAB], &[0x1C, 0x53, 0xBB, 0x6B]), el(&[0x53, 0xAC], &[0x01, 0x00])].concat());
        let body = [el(&[0x11, 0x4D, 0x9B, 0x74], &sk), el(&[0x15, 0x49, 0xA9, 0x66], &el(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]))].concat();
        let head = [el(&[0x1A, 0x45, 0xDF, 0xA3], &[0; 4]), vec![0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff], body].concat();
        let base = segment(&head).unwrap() as u64;
        let cue = |t: u16, p: u16| el(&[0xBB], &[el(&[0xB3], &t.to_be_bytes()), el(&[0xB7], &el(&[0xF1], &p.to_be_bytes()))].concat());
        let cues = el(&[0x1C, 0x53, 0xBB, 0x6B], &[cue(0, 500), cue(4000, 9000), cue(8000, 20000)].concat());
        assert_eq!(index_at(&head), Some(base + 256));
        assert_eq!(index_len(&cues), Some(cues.len()));
        assert_eq!(seek(&head, &cues, 5.), Some(base + 9000));
        assert_eq!(seek(&head, &cues, 60.), Some(base + 20000));
        assert_eq!(index_at(b"RIFFxxxxAVI "), None);
        // Eight megabytes of fonts between the head and the film.
        let mut fonts = [&head[..], &[0x19, 0x41, 0xA4, 0x69, 0x10, 0x80, 0, 0]].concat();
        let end = fonts.len() as u64 + (8 << 20);
        fonts.extend([0; 100]);
        assert_eq!(wanted(&fonts, 100 << 20).1, vec![(end, end + (1 << 19))]);
    }
}
