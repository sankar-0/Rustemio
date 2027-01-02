//! Puts an add-on's subtitle on the times of the film being watched. Any subtitle inside the file, in whatever language,
//! is spoken at the right moments; the index says when, so a file made for another release can be moved onto them.
use crate::{app::*, env::RT, player::*, subs::Cue};
use std::rc::Rc;
pub use crate::beat::*;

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
                for _ in 0..3 { if let Some(b) = crate::inside::beats(&film).await { v = b; break } tokio::time::sleep(std::time::Duration::from_secs(2)).await; }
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
