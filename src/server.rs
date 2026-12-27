//! Stremio's own streaming server, started only when a stream needs it.
use crate::env::{DATA, HTTP, RT, exe_dir, wake};
use std::{
    io::{BufRead, BufReader},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}},
    time::Instant,
};
use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};

pub fn engine_file(name: &str) -> Option<PathBuf> {
    let stremio = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs").join("Stremio"));
    [Some(exe_dir().join("engine")), Some(exe_dir()), stremio].into_iter().flatten().map(|d| d.join(name)).find(|p| p.exists())
}

#[derive(Default)]
pub struct Server {
    pub cache_gb: u32,
    child: Option<Child>,
    url: Arc<Mutex<Option<String>>>,
    pub last_used: Option<Instant>,
    /// Set once the running one ends on its own.
    ended: Arc<AtomicBool>,
}

impl Server {
    pub fn url(&self) -> Option<String> {
        self.url.lock().unwrap().clone()
    }
    pub fn running(&self) -> bool {
        self.child.is_some()
    }
    /// `speed`: 0 balanced, 1 fast, 2 fastest (Stremio's own torrent profiles).
    pub fn ensure(&mut self, speed: u8) -> Result<(), String> {
        self.last_used = Some(Instant::now());
        if let Some(c) = &mut self.child {
            if matches!(c.try_wait(), Ok(None)) { return Ok(()); }
            self.stop();
        }
        let (Some(rt), Some(js)) = (engine_file("stremio-runtime.exe"), engine_file("server.js")) else {
            return Err("ملفات محرك التشغيل ناقصة. أعد تثبيت التطبيق".into());
        };
        // Own profile folder: never touches the settings or cache of an installed Stremio.
        let home = DATA.join("server");
        let _ = std::fs::create_dir_all(&home);
        let mut child = Command::new(rt)
            .arg(js)
            .env("APPDATA", &home).env("LOCALAPPDATA", &home)
            .env("CASTING_DISABLED", "1").env("NO_HTTPS_SERVER", "1")
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .creation_flags(0x0800_0000)
            .spawn().map_err(|e| e.to_string())?;
        unsafe { // The child dies with us, even after a crash.
            if let Ok(job) = CreateJobObjectW(None, None) {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size_of_val(&info) as u32);
                let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
            }
        }
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        // A new flag for each, so that one stopped on purpose is not taken for a crash of the next.
        self.ended = Default::default();
        let ended = self.ended.clone();
        // Its last words are kept: they are all there is to tell why it ended.
        std::thread::spawn(move || {
            let mut last = std::collections::VecDeque::new();
            for line in BufReader::new(err).lines().map_while(Result::ok) { if last.len() > 30 { last.pop_front(); } last.push_back(line.chars().take(300).collect::<String>()); }
            if ended.swap(true, Relaxed) { return }
            eprintln!("the server ended by itself");
            let text = format!("{}\n{}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), Vec::from(last).join("\n"));
            let _ = std::fs::write(DATA.join("engine.log"), text);
            wake();
        });
        let url = self.url.clone();
        let cache = self.cache_gb as u64 * (1 << 30);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Some(base) = line.split("EngineFS server started at ").nth(1) else { continue };
                let base = base.trim().trim_end_matches('/').to_string();
                // Above `soft` the server looks for no more peers: a 4K film needs more than 4 MB a second.
                let (soft, hard, conns, shake, req) = [
                    (2_621_440, 3_670_016, 55, 20_000, 4_000),
                    (20_971_520, 78_643_200, 200, 20_000, 4_000),
                    (62_914_560, 157_286_400, 400, 25_000, 6_000),
                ][speed.min(2) as usize];
                let body = serde_json::json!({ "cacheSize": cache, "btDownloadSpeedSoftLimit": soft, "btDownloadSpeedHardLimit": hard,
                    "btMaxConnections": conns, "btHandshakeTimeout": shake, "btRequestTimeout": req, "btMinPeersForStable": 10 });
                let url = url.clone();
                RT.spawn(async move {
                    let _ = HTTP.post(format!("{base}/settings")).header("content-type", "application/json").body(body.to_string()).send().await;
                    *url.lock().unwrap() = Some(format!("{base}/"));
                    wake();
                });
            }
        });
        self.child = Some(child);
        Ok(())
    }
    /// It ended without being told to.
    pub fn crashed(&self) -> bool { self.child.is_some() && self.ended.load(Relaxed) }
    pub fn stop(&mut self) {
        self.ended.store(true, Relaxed);
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        *self.url.lock().unwrap() = None;
    }
}
impl Drop for Server {
    fn drop(&mut self) { self.stop() }
}
