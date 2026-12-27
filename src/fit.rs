//! Puts an add-on's subtitle on the times of the film being watched. Any subtitle inside the file, in whatever language,
//! is spoken at the right moments; the index says when, so a file made for another release can be moved onto them.
use crate::{app::*, env::RT, player::*, subs::Cue};
use std::rc::Rc;

/// When the lines of one embedded subtitle start; `exact` when each time is a line and not also the end of one.
#[derive(Clone, Debug)]
pub struct Beat { pub at: Vec<f64>, pub exact: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit { pub k: f64, pub off: f64, share: f64 }

/// Speeds a film is sold at: as it is, 24 against 23.976, and the faster European one.
const SPEEDS: [f64; 7] = [1., 1.001, 1. / 1.001, 25. / 23.976, 23.976 / 25., 25. / 24., 24. / 25.];
const REACH: f64 = 90.;
const STEP: f64 = 0.1;

fn nearest(v: &[f64], t: f64) -> Option<f64> {
    let i = v.partition_point(|x| *x < t);
    [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|i| v.get(i)).copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
}
/// The speed and shift that bring most lines onto the beat, if they clearly belong together.
pub fn fit(sub: &[f64], beat: &[f64]) -> Option<Fit> {
    if sub.len() < 20 || beat.len() < 20 { return None }
    // A few lines can fall into place by chance, hundreds cannot.
    let least = if sub.len() < 60 { 0.8 } else { 0.55 };
    let bins = (2. * REACH / STEP) as usize;
    let mut best: Option<Fit> = None;
    for k in SPEEDS {
        let mut n = vec![0u32; bins];
        for s in sub {
            let t = s * k;
            for b in &beat[beat.partition_point(|b| *b < t - REACH)..] { let i = ((b - t + REACH) / STEP) as usize; if i >= bins { break } n[i] += 1; }
        }
        let near = |i: usize| n[i.saturating_sub(2)..(i + 3).min(bins)].iter().sum::<u32>();
        let top = (0..bins).max_by_key(|i| near(*i))?;
        let other = (0..bins).filter(|i| i.abs_diff(top) > 20).map(near).max().unwrap_or(0);
        let mut off = (top as f64 + 0.5) * STEP - REACH;
        // The middle one of what is left over, twice, gives the exact shift.
        let mut hits = 0;
        for _ in 0..2 {
            let mut d: Vec<f64> = sub.iter().filter_map(|s| Some(nearest(beat, s * k + off)? - s * k - off)).filter(|d| d.abs() < 0.35).collect();
            if d.is_empty() { break }
            hits = d.len();
            let m = d.len() / 2;
            off += *d.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1;
        }
        // Lines before the first or after the last beat cannot match anything.
        let (a, b) = (beat[0] - 1., beat[beat.len() - 1] + 1.);
        let may = sub.iter().filter(|s| { let t = **s * k + off; t > a && t < b }).count();
        let share = hits as f64 / may.max(1) as f64;
        if may * 2 < sub.len() || share < least || (near(top) as f64) < 1.5 * other as f64 { continue }
        // Another speed has to be clearly better than leaving it.
        if best.is_none_or(|x| share > x.share + 0.03) { best = Some(Fit { k, off, share }); }
    }
    best
}
/// The lines on their new times; each goes the last bit to its own beat.
pub fn place(cues: &[Cue], f: Fit, beat: &Beat) -> Vec<Cue> {
    let mut v: Vec<Cue> = cues.iter().map(|c| {
        let (at, end) = (c.at * f.k + f.off, c.end * f.k + f.off);
        let d = if beat.exact { nearest(&beat.at, at).map(|b| b - at).filter(|d| d.abs() < 0.35).unwrap_or(0.) } else { 0. };
        Cue { at: at + d, end: (end + d).max(at + d + 0.4), text: c.text.clone() }
    }).collect();
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    // Two lines that did not overlap before do not start to now.
    for i in 1..v.len() { let next = v[i].at; let c = &mut v[i - 1]; if c.end > next && c.end - next < 0.4 { c.end = next; } }
    v
}

/// State of the title being played: what the file gave, and the subtitle worked out from it.
#[derive(Default)]
pub struct Match { asked: bool, beats: Option<Rc<Vec<Beat>>>, busy: Option<String>, pub done: Option<(String, Option<Rc<Vec<Cue>>>, f64)> }

impl App {
    /// The lines of an add-on's subtitle on the film's own times, when those are known.
    pub fn matched(&self, url: &str) -> Option<Rc<Vec<Cue>>> { self.pl.as_ref()?.fit.done.as_ref().filter(|d| d.0 == url)?.1.clone() }
    pub fn tick_fit(&mut self) {
        if !self.cfg.auto_sync { return }
        let film = self.film();
        let Some(p) = &mut self.pl else { return };
        if p.phase != Phase::Playing || p.ai.is_some() || p.time < 1. { return }
        let Some((url, _)) = &p.own else { return };
        if p.fit.done.as_ref().is_some_and(|d| d.0 == *url) || p.fit.busy.as_ref() == Some(url) { return }
        if !p.tracks.iter().any(|t| t.kind == "sub" && t.ext.is_none()) { return }
        let (url, clicked) = (url.clone(), p.want.clone());
        let Some(beats) = p.fit.beats.clone() else {
            if std::mem::replace(&mut p.fit.asked, true) { return }
            let Some(film) = film else { return };
            let same = p.current();
            let tx = self.tx.clone();
            RT.spawn(async move {
                let mut v = vec![];
                for _ in 0..3 { if let Some(b) = crate::reader::beats(&film).await { v = b; break } tokio::time::sleep(std::time::Duration::from_secs(2)).await; }
                let _ = tx.send(Box::new(move |a: &mut App| if let Some(p) = a.pl.as_mut().filter(|p| p.want == clicked && p.current() == same) { eprintln!("times inside the file: {:?}", v.iter().map(|b| b.at.len()).collect::<Vec<_>>()); p.fit.beats = Some(Rc::new(v)); }) as Job);
                crate::env::wake();
            });
            return
        };
        let Some(cues) = self.cues.get(&url).and_then(|c| c.clone()).filter(|c| !c.is_empty()) else { return };
        p.fit.busy = Some(url.clone());
        let (cues, beats) = ((*cues).clone(), (*beats).clone());
        self.spawn(async move {
            let made = tokio::task::spawn_blocking(move || {
                let at: Vec<f64> = cues.iter().map(|c| c.at).collect();
                let (f, b) = beats.iter().filter_map(|b| Some((fit(&at, &b.at)?, b))).max_by(|x, y| (x.0.share + x.1.exact as u8 as f64 * 0.05).total_cmp(&(y.0.share + y.1.exact as u8 as f64 * 0.05)))?;
                Some((place(&cues, f, b), f))
            }).await.ok().flatten();
            Box::new(move |a: &mut App| a.fitted(url, made)) as Job
        });
    }
    fn fitted(&mut self, url: String, made: Option<(Vec<Cue>, Fit)>) {
        let Some(p) = self.pl.as_mut().filter(|p| p.fit.busy.as_ref() == Some(&url)) else { return };
        p.fit.busy = None;
        eprintln!("subtitle against the file: {:?}", made.as_ref().map(|m| m.1));
        // Whoever has already moved it by hand keeps what they set.
        let made = made.filter(|_| p.sub_delay == 0.);
        let off = made.as_ref().map_or(0., |m| if (m.1.k - 1.).abs() > 0.002 { 9. } else { m.1.off });
        p.fit.done = Some((url, made.map(|m| Rc::new(m.0)), off));
        if off.abs() >= 0.3 { self.say("ضبطنا توقيت الترجمة على الملف"); }
        self.own_cue();
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Starts of lines like those of a film, the same ones every time.
    fn talk(seed: u64, n: usize) -> Vec<f64> {
        let (mut x, mut t) = (seed, 40.);
        (0..n).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); t += 1.2 + (x >> 40) as f64 / (1u64 << 24) as f64 * 5.; t }).collect()
    }
    #[test]
    fn finds_shift_and_speed() {
        let beat = talk(7, 900);
        let wob = |i: usize| ((i * 37) % 21) as f64 / 100. - 0.1;
        for (k, off) in [(1., 0.), (1., 0.7), (1., -0.4), (1., 31.5), (25. / 23.976, -2.), (1. / 1.001, 0.3)] {
            // Every sixth line is one the other file does not have, and each is a little off.
            let sub: Vec<f64> = beat.iter().enumerate().map(|(i, b)| (b + wob(i) - off) / k + if i % 6 == 0 { 1.1 } else { 0. }).collect();
            let f = fit(&sub, &beat).unwrap();
            assert!((f.k - k).abs() < 1e-6 && (f.off - off).abs() < 0.06, "{f:?} for {k} {off}");
            let cues: Vec<Cue> = sub.iter().map(|s| Cue { at: *s, end: s + 1., text: "x".into() }).collect();
            let v = place(&cues, f, &Beat { at: beat.clone(), exact: true });
            assert!(v.iter().filter(|c| beat.iter().any(|b| (b - c.at).abs() < 0.001)).count() > 700);
        }
        // Those of another film are left alone.
        for i in 0..20 { assert_eq!(fit(&talk(99 + i, 900), &beat), None); assert_eq!(fit(&talk(200 + i, 30), &talk(300 + i, 30)), None); }
        assert_eq!(fit(&beat[..12], &beat), None);
    }
}
