//! libmpv, loaded on demand.
use crate::{env::wake, server::engine_file};
use libloading::Library;
use std::{ffi::{CStr, CString, c_char, c_int, c_void}, sync::{Arc, mpsc}};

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

pub struct Mpv { api: Arc<Api>, h: Handle, pub rx: mpsc::Receiver<Ev> }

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
                err: f!("mpv_error_string"), destroy: f!("mpv_terminate_destroy"), _lib: lib,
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
                (a.destroy)(hh.0);
            });
            Ok(Mpv { api, h: Handle(h), rx })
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
impl Drop for Mpv {
    fn drop(&mut self) { self.cmd(&["quit"]) }
}
