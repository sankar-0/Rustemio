//! libmpv, loaded on demand.
use crate::{env::wake, server::engine_file, subs::{Cue, tidy_cue}};
use libloading::Library;
use std::{ffi::{CStr, CString, c_char, c_int, c_void}, sync::{Arc, Mutex, mpsc}, time::Duration};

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
        unsafe { (self.api.set_prop)(self.h.0, k.as_ptr(), v.as_ptr()); }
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
            // How far the lines are known, where this stretch began, and the last few of them.
            let (mut far, mut low) = (f64::NAN, 0.);
            let mut last: Vec<Cue> = vec![];
            // Something new to read at this place; a line needs a moment to be decoded.
            let mut tries = 0;
            loop {
                let mut nap = 4;
                {
                    let on = on.lock().unwrap_or_else(|e| e.into_inner());
                    let gone = gone.lock().unwrap_or_else(|e| e.into_inner());
                    if !*on || *gone { break }
                    match num("time-pos") {
                        None => nap = 120,
                        Some(t) => {
                            // Moved elsewhere in the film.
                            if far.is_nan() || t > far + 1.5 || t < low - 1. { far = (t - 7.).max(-1.); low = t; last.clear(); tries = 0; }
                            let end = (t + 120.).min(num("demuxer-cache-time").unwrap_or(t) - 1.);
                            if far >= end { nap = 200 } else {
                                shift(t - far);
                                step();
                                let at = num("time-pos").unwrap_or(t) - num("sub-delay").unwrap_or(t - far);
                                let (from, to) = (num("sub-start"), num("sub-end"));
                                let text = get("sub-text").map(|s| tidy_cue(&s)).unwrap_or_default();
                                if at > far + 0.02 && !text.trim().is_empty() && let (Some(from), Some(to)) = (from, to) && from <= at + 0.3 && to >= at - 0.3 {
                                    far = at;
                                    tries = 0;
                                    // Lines that overlap come together; only the new one counts.
                                    let mut s = text.as_str();
                                    let mut from = from;
                                    for c in last.iter().filter(|c| c.end > at - 0.1) { if let Some(r) = s.strip_prefix(c.text.as_str()) { s = r.trim_start_matches('\n'); from = at; } }
                                    if !s.is_empty() {
                                        let c = Cue { at: from, end: to.max(from + 0.3), text: s.to_string() };
                                        last.push(c.clone());
                                        if last.len() > 6 { last.remove(0); }
                                        send(c);
                                    }
                                } else {
                                    // Nothing decoded past this point yet: go on a little, then look again.
                                    tries += 1;
                                    nap = 15;
                                    if tries > 3 { tries = 0; far = (far + 2.).min(end); }
                                }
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
