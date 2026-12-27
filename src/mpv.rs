//! libmpv, loaded on demand.
use crate::{env::wake, server::engine_file, subs::{Cue, tidy_cue}};
use libloading::Library;
use std::{ffi::{CStr, CString, c_char, c_int, c_void}, sync::{Arc, Mutex, mpsc}, time::{Duration, Instant}};

#[repr(C)]
struct RawEvent { id: c_int, error: c_int, userdata: u64, data: *mut c_void }
#[repr(C)]
struct RawProp { name: *const c_char, format: c_int, data: *mut c_void }
#[repr(C)]
struct RawEnd { reason: c_int, error: c_int }

type H = *mut c_void;
struct Api {
    set_option: unsafe extern "C" fn(H, *const c_char, *const c_char) -> c_int,
    set_prop: unsafe extern "C" fn(H, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(H, u64, *const *const c_char) -> c_int,
    observe: unsafe extern "C" fn(H, u64, *const c_char, c_int) -> c_int,
    wait: unsafe extern "C" fn(H, f64) -> *mut RawEvent,
    err: unsafe extern "C" fn(c_int) -> *const c_char,
    destroy: unsafe extern "C" fn(H),
    get: unsafe extern "C" fn(H, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    now: unsafe extern "C" fn(H, *const *const c_char) -> c_int,
    _lib: Library,
}
#[derive(Clone, Copy)]
struct Handle(H);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

#[derive(Debug)]
pub enum Ev {
    Num(String, f64),
    Text(String, String),
    /// First frame is on screen (also after every seek).
    Restart,
    End { eof: bool, error: Option<String> },
}

pub struct Mpv { api: Arc<Api>, h: Handle,
    /// Set once the engine is being torn down; whoever talks to it from another thread holds this meanwhile.
    gone: Arc<Mutex<bool>>, pub rx: mpsc::Receiver<Ev> }

impl Mpv {
    pub fn new(wid: isize, options: &[(&str, String)]) -> Result<Self, String> {
        let path = engine_file("libmpv-2.dll").ok_or("ملف libmpv-2.dll غير موجود")?;
        unsafe {
            let lib = Library::new(path).map_err(|e| e.to_string())?;
            macro_rules! f { ($n:literal) => { *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| e.to_string())? } }
            let create: unsafe extern "C" fn() -> H = f!("mpv_create");
            let init: unsafe extern "C" fn(H) -> c_int = f!("mpv_initialize");
            let api = Arc::new(Api {
                set_option: f!("mpv_set_option_string"), set_prop: f!("mpv_set_property_string"),
                command: f!("mpv_command_async"), observe: f!("mpv_observe_property"), wait: f!("mpv_wait_event"),
                err: f!("mpv_error_string"), destroy: f!("mpv_terminate_destroy"), get: f!("mpv_get_property_string"), free: f!("mpv_free"), now: f!("mpv_command"), _lib: lib,
            });
            let h = create();
            if h.is_null() { return Err("mpv_create".into()); }
            let opt = |k: &str, v: &str| {
                let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap_or_default());
                let r = (api.set_option)(h, k.as_ptr(), v.as_ptr());
                if r < 0 { eprintln!("mpv option {k:?}={v:?}: {r}"); }
            };
            opt("wid", &wid.to_string());
            for (k, v) in options { opt(k, v); }
            if init(h) < 0 { (api.destroy)(h); return Err("mpv_initialize".into()); }
            for p in ["time-pos", "duration", "demuxer-cache-time", "cache-buffering-state", "volume"] {
                (api.observe)(h, 0, CString::new(p).unwrap().as_ptr(), 5);
            }
            for p in ["pause", "paused-for-cache", "track-list", "sid", "aid", "mute", "hwdec-current", "video-params/h", "sub-text", "chapter-list"] {
                (api.observe)(h, 0, CString::new(p).unwrap().as_ptr(), 1);
            }
            let (tx, rx) = mpsc::channel();
            let (a, hh) = (api.clone(), Handle(h));
            let gone = Arc::new(Mutex::new(false));
            let end = gone.clone();
            std::thread::spawn(move || {
                let hh = hh;
                let s = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
                loop {
                    let e = &*(a.wait)(hh.0, -1.0);
                    let ev = match e.id {
                        1 => break, // shutdown
                        7 if !e.data.is_null() => {
                            let d = &*(e.data as *const RawEnd);
                            // 2 = stopped by a new load, 0 = eof, 4 = error
                            if d.reason == 2 { continue }
                            Ev::End { eof: d.reason == 0, error: (d.reason == 4).then(|| s((a.err)(d.error))) }
                        }
                        21 => Ev::Restart,
                        22 if !e.data.is_null() => {
                            let p = &*(e.data as *const RawProp);
                            match p.format {
                                5 => Ev::Num(s(p.name), *(p.data as *const f64)),
                                1 => Ev::Text(s(p.name), s(*(p.data as *const *const c_char))),
                                _ => continue,
                            }
                        }
                        _ => continue,
                    };
                    if tx.send(ev).is_err() { break }
                    wake();
                }
                // Tearing down can block on the network, so it happens off the UI thread.
                *end.lock().unwrap_or_else(|e| e.into_inner()) = true;
                (a.destroy)(hh.0);
            });
            Ok(Mpv { api, h: Handle(h), gone, rx })
        }
    }
    pub fn set(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v.replace('\0', "")).unwrap());
        let t = Instant::now();
        unsafe { (self.api.set_prop)(self.h.0, k.as_ptr(), v.as_ptr()); }
        if t.elapsed().as_millis() > 60 { eprintln!("SET {k:?}={v:?} took {} ms", t.elapsed().as_millis()); }
    }
    /// Waits for the engine's answer, so not for things asked often.
    pub fn ask(&self, k: &str) -> Option<String> {
        let k = CString::new(k).unwrap();
        unsafe {
            let p = (self.api.get)(self.h.0, k.as_ptr());
            if p.is_null() { return None }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.api.free)(p as _);
            Some(s)
        }
    }
    pub fn cmd(&self, args: &[&str]) {
        let c: Vec<CString> = args.iter().map(|a| CString::new(a.replace('\0', "")).unwrap()).collect();
        let mut p: Vec<*const c_char> = c.iter().map(|c| c.as_ptr()).collect();
        p.push(std::ptr::null());
        unsafe { (self.api.command)(self.h.0, 0, p.as_ptr()); }
    }
}
impl Mpv {
    /// Goes through the chosen embedded subtitle ahead of the picture, as far as the file has come in, and hands over each
    /// line with its time in the file. Works by shifting the hidden subtitle, so `sub-delay` belongs to it until `on` turns false.
    pub fn read_ahead(&self, on: Arc<Mutex<bool>>, send: impl Fn(Cue) + Send + 'static) {
        let (api, h, gone) = (self.api.clone(), self.h, self.gone.clone());
        std::thread::spawn(move || {
            let h = h;
            let get = |k: &str| unsafe {
                let k = CString::new(k).unwrap();
                let p = (api.get)(h.0, k.as_ptr());
                if p.is_null() { return None }
                let s = CStr::from_ptr(p).to_string_lossy().into_owned();
                (api.free)(p as _);
                Some(s)
            };
            let num = |k: &str| get(k).and_then(|s| s.parse::<f64>().ok());
            let shift = |d: f64| unsafe { let (k, v) = (CString::new("sub-delay").unwrap(), CString::new(format!("{d:.3}")).unwrap()); (api.set_prop)(h.0, k.as_ptr(), v.as_ptr()); };
            let step = || unsafe { let (a, b) = (CString::new("sub-step").unwrap(), CString::new("1").unwrap()); (api.now)(h.0, [a.as_ptr(), b.as_ptr(), std::ptr::null()].as_ptr()); };
            // The last line walked over, and how far the subtitle has been decoded without a gap. Only what lies between is certain:
            // the engine keeps lines of places visited before, and a step would land on those and leave out what is not read yet.
            let (mut base, mut reach) = (0., f64::NAN);
            let mut known: Vec<Cue> = vec![];
            let (mut seen, mut looked, mut rounds, mut back) = ((0., Instant::now()), Instant::now(), 0, f64::NAN);
            loop {
                let mut nap = 3;
                {
                    let on = on.lock().unwrap_or_else(|e| e.into_inner());
                    let gone = gone.lock().unwrap_or_else(|e| e.into_inner());
                    if !*on || *gone { break }
                    let t = num("time-pos").filter(|_| get("seeking").as_deref() != Some("yes"));
                    match t {
                        // While it is on its way, neither the place nor the amount of data can be trusted.
                        // A subtitle left shifted would hold the picture back until all of that is read.
                        None => { if !reach.is_nan() { shift(0.); } reach = f64::NAN; nap = 25 }
                        Some(t) => {
                            let passed = seen.1.elapsed().as_secs_f64();
                            if t < seen.0 - 0.3 || t > seen.0 + passed * 4. + 1. { reach = f64::NAN; }
                            seen = (t, Instant::now());
                            if reach.is_nan() { reach = (t - 10.).max(-1.); base = reach; rounds = 0; looked = Instant::now(); }
                            let end = (t + 120.).min(num("demuxer-cache-time").unwrap_or(t) - 1.);
                            shift(t - base);
                            step();
                            let now = num("time-pos").unwrap_or(-99.);
                            let at = now - num("sub-delay").unwrap_or(0.);
                            let (from, to) = (num("sub-start"), num("sub-end"));
                            let text = get("sub-text").map(|s| tidy_cue(&s)).unwrap_or_default();
                            if (now - t).abs() > 1. { reach = f64::NAN; }
                            else if at > base + 0.02 && at <= reach + 0.05 {
                                if let (Some(from), Some(to)) = (from, to) && !text.trim().is_empty() && from <= at + 0.3 && to >= at - 0.3 {
                                    // Lines that overlap come together; only the new one counts.
                                    let (mut s, mut start) = (text.as_str(), from);
                                    for c in known.iter().filter(|c| c.at < at + 0.1 && c.end > at - 0.1) { if let Some(r) = s.strip_prefix(c.text.as_str()) { s = r.trim_start_matches('\n'); start = at; } }
                                    // Came in between two of them: the earlier one first.
                                    if start < at - 0.1 && back != from { back = from; base = from - 0.1; continue }
                                    if !s.is_empty() {
                                        let c = Cue { at: start, end: to.max(start + 0.3), text: s.to_string() };
                                        let i = known.partition_point(|x| x.at <= c.at);
                                        known.insert(i, c.clone());
                                        send(c);
                                    }
                                }
                                base = at;
                            } else if reach < end {
                                reach = (reach + 10.).min(end);
                                shift(t - reach);
                                nap = 60;
                            } else {
                                // Now and then once more, for a line that was decoded late.
                                if looked.elapsed().as_millis() >= if rounds < 4 { 400 } else { 4000 } { looked = Instant::now(); rounds += 1; base = t - 2.; } else { shift(0.); nap = 150; }
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(nap));
            }
        });
    }
}
impl Drop for Mpv {
    fn drop(&mut self) { self.cmd(&["quit"]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Jumps about in a film whose lines are known, over a slow connection. RUSTEMIO_SUBTEST=<address>; made by hand, so not part of the usual run.
    #[test]
    #[ignore]
    fn lines_after_jumps() {
        let url = std::env::var("RUSTEMIO_SUBTEST").unwrap();
        let o: Vec<(&str, String)> = [("vo", "null"), ("ao", "null"), ("cache", "yes"), ("sub-visibility", "no"), ("sid", "no"), ("demuxer-max-bytes", "80MiB")].map(|(a, b)| (a, b.to_string())).to_vec();
        let m = Mpv::new(0, &o).unwrap();
        m.cmd(&["loadfile", &url]);
        std::thread::sleep(Duration::from_millis(2500));
        m.set("sid", "1");
        let got = Arc::new(Mutex::new(vec![]));
        let (on, g) = (Arc::new(Mutex::new(true)), got.clone());
        m.read_ahead(on.clone(), move |c| g.lock().unwrap().push(c));
        let mut bad = 0;
        let mut look = |what: &str, secs: u64| {
            std::thread::sleep(Duration::from_secs(secs));
            let (mut now, mut cache) = (-1., -1.);
            for e in m.rx.try_iter() { if let Ev::Num(k, v) = e { match k.as_str() { "time-pos" => now = v, "demuxer-cache-time" => cache = v, _ => {} } } }
            let have = got.lock().unwrap();
            let due: Vec<(f64, usize)> = (0..50).map(|n| (n as f64 * 6. + 2.25, n)).filter(|x| x.0 > now - 1. && x.0 < (now + 20.).min(cache - 2.)).collect();
            let miss: Vec<_> = due.iter().filter(|(at, n)| !have.iter().any(|c| (c.at - at).abs() < 0.06 && c.text.starts_with(&format!("#{n} ")))).collect();
            let wrong: Vec<_> = have.iter().filter(|c| { let n: f64 = c.text[1..].split([' ', 'b']).next().unwrap().parse().unwrap(); let at = n * 6. + if c.text.contains("b Short") { 3.9 } else { 2.25 }; (c.at - at).abs() > 0.06 }).map(|c| (c.at, c.text.clone())).collect();
            println!("{what}: at {now:.1}, in {cache:.1}, {} lines known, missing {miss:?}, wrong {wrong:?}", have.len());
            // What the engine itself shows for this moment, with the shift taken away.
            if !miss.is_empty() { let _w = on.lock().unwrap(); m.set("sub-delay", "0"); std::thread::sleep(Duration::from_millis(300)); let k = CString::new("sub-text").unwrap(); let p = unsafe { (m.api.get)(m.h.0, k.as_ptr()) }; println!("  the engine shows {:?}; from here on {:?}", if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }, have.iter().filter(|c| c.at > now - 8. && c.at < now + 60.).map(|c| c.at).collect::<Vec<_>>()); }
            bad += miss.len() + wrong.len();
        };
        look("start", 2);
        for (what, to, how) in [("skip intro", "87", "absolute+exact"), ("far", "220", "absolute+keyframes"), ("back between", "150", "absolute+keyframes"), ("ten back", "-10", "relative"), ("near the start", "30", "absolute+keyframes"), ("ten on", "10", "relative"), ("over a gap", "180", "absolute+exact")] {
            m.cmd(&["seek", to, how]);
            look(what, 3);
        }
        for _ in 0..6 { m.cmd(&["seek", "10", "relative"]); std::thread::sleep(Duration::from_millis(120)); }
        look("six quick steps", 3);
        *on.lock().unwrap() = false;
        // The engine loses one line itself where two loaded stretches meet.
        assert!(bad <= 1);
    }
}
