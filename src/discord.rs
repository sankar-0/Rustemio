//! Discord Rich Presence over Windows named pipes (`\\.\pipe\discord-ipc-0..9`).
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    sync::mpsc,
    time::Duration,
};

pub const CLIENT_ID: &str = "1282847575636049942";
pub const APP_ICON: &str = "https://raw.githubusercontent.com/sankar-0/Rustemio/main/docs/logo-dark.png";
pub const WEBSITE: &str = "https://github.com/sankar-0/Rustemio";

#[derive(Clone, PartialEq, Debug)]
pub struct Presence {
    pub title: String,
    pub state: String,
    pub poster: Option<String>,
    pub paused: bool,
    pub started_unix: i64,
}

enum Cmd {
    Set(Presence),
    Clear,
    Quit,
}

pub struct Discord {
    tx: mpsc::Sender<Cmd>,
}

impl Discord {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::spawn(move || worker(rx));
        Discord { tx }
    }
    pub fn set(&self, p: Presence) {
        let _ = self.tx.send(Cmd::Set(p));
    }
    pub fn clear(&self) {
        let _ = self.tx.send(Cmd::Clear);
    }
}

impl Drop for Discord {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
    }
}

pub fn clamp_str(s: &str, max_chars: usize) -> String {
    let t = s.trim();
    if t.is_empty() { return String::new(); }
    let mut out: String = t.chars().take(max_chars).collect();
    if out.chars().count() == 1 { out.push(' '); }
    out
}

pub fn build_payload(p: Option<&Presence>, pid: u32, nonce: u64) -> serde_json::Value {
    let activity = match p {
        Some(p) => {
            let title = clamp_str(&p.title, 128);
            let state = clamp_str(&p.state, 128);
            let large = p.poster.as_deref()
                .filter(|u| u.len() <= 256 && (u.starts_with("https://") || u.starts_with("http://")))
                .unwrap_or(APP_ICON);
            let mut act = serde_json::json!({
                "type": 3,
                "details": if title.is_empty() { "Rustemio" } else { &title },
                "assets": {
                    "large_image": large,
                    "large_text": if title.is_empty() { "Rustemio" } else { &title },
                    "small_image": APP_ICON,
                    "small_text": "Rustemio"
                },
                "buttons": [
                    { "label": "Visit Website", "url": WEBSITE }
                ]
            });
            if !state.is_empty() {
                act["state"] = serde_json::Value::String(state);
            }
            if !p.paused && p.started_unix > 0 {
                act["timestamps"] = serde_json::json!({ "start": p.started_unix });
            }
            act
        }
        None => serde_json::Value::Null,
    };
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": nonce.to_string()
    })
}

fn write_frame(f: &mut File, op: u32, body: &[u8]) -> io::Result<()> {
    let mut head = [0u8; 8];
    head[..4].copy_from_slice(&op.to_le_bytes());
    head[4..].copy_from_slice(&(body.len() as u32).to_le_bytes());
    f.write_all(&head)?;
    f.write_all(body)?;
    f.flush()
}

fn read_frame(f: &mut File) -> io::Result<(u32, String)> {
    let mut head = [0u8; 8];
    f.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > (1 << 20) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf)?;
    Ok((op, String::from_utf8_lossy(&buf).into_owned()))
}

fn connect() -> Option<File> {
    let hs = serde_json::json!({ "v": 1, "client_id": CLIENT_ID }).to_string();
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
        if write_frame(&mut f, 0, hs.as_bytes()).is_ok()
            && let Ok((op, body)) = read_frame(&mut f)
            && op == 1
            && body.contains("READY")
        {
            return Some(f);
        }
    }
    None
}

fn send_activity(pipe: &mut Option<File>, p: Option<&Presence>, nonce: &mut u64) {
    if pipe.is_none() {
        if p.is_none() { return; }
        *pipe = connect();
    }
    let Some(f) = pipe.as_mut() else { return };
    *nonce += 1;
    let body = build_payload(p, std::process::id(), *nonce).to_string();
    if write_frame(f, 1, body.as_bytes()).is_err() {
        *pipe = None;
        return;
    }
    match read_frame(f) {
        Ok((_, resp)) => if resp.contains("\"evt\":\"ERROR\"") { eprintln!("discord rpc error: {resp}"); },
        Err(_) => *pipe = None,
    }
}

fn worker(rx: mpsc::Receiver<Cmd>) {
    let mut pipe: Option<File> = None;
    let mut wanted: Option<Presence> = None;
    let mut nonce: u64 = 0;
    loop {
        let msg = match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(m) => Some(m),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let Some(mut cur) = msg {
            // Coalesce bursty updates so only the latest state is sent.
            while let Ok(next) = rx.try_recv() {
                if matches!(cur, Cmd::Quit) { break; }
                cur = next;
            }
            match cur {
                Cmd::Quit => {
                    if pipe.is_some() { send_activity(&mut pipe, None, &mut nonce); }
                    break;
                }
                Cmd::Clear => {
                    wanted = None;
                    if pipe.is_some() { send_activity(&mut pipe, None, &mut nonce); }
                }
                Cmd::Set(p) => {
                    wanted = Some(p);
                    send_activity(&mut pipe, wanted.as_ref(), &mut nonce);
                }
            }
        } else if pipe.is_none() && wanted.is_some() {
            // Discord may have been opened while watching.
            send_activity(&mut pipe, wanted.as_ref(), &mut nonce);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_payload() {
        let p = Presence {
            title: "Harry Potter".into(),
            state: "S1 E2".into(),
            poster: Some("https://images.metahub.space/poster/medium/tt0241527/img".into()),
            paused: false,
            started_unix: 1735440000,
        };
        let v = build_payload(Some(&p), 42, 1);
        assert_eq!(v["cmd"], "SET_ACTIVITY");
        assert_eq!(v["args"]["pid"], 42);
        assert_eq!(v["args"]["activity"]["type"], 3);
        assert_eq!(v["args"]["activity"]["details"], "Harry Potter");
        assert_eq!(v["args"]["activity"]["state"], "S1 E2");
        assert_eq!(v["args"]["activity"]["timestamps"]["start"], 1735440000);
        assert_eq!(v["args"]["activity"]["assets"]["large_image"], "https://images.metahub.space/poster/medium/tt0241527/img");
        assert_eq!(v["args"]["activity"]["assets"]["small_image"], APP_ICON);
        assert_eq!(v["args"]["activity"]["buttons"][0]["label"], "Visit Website");
        assert_eq!(v["args"]["activity"]["buttons"][0]["url"], WEBSITE);

        let cleared = build_payload(None, 42, 2);
        assert!(cleared["args"]["activity"].is_null());

        assert_eq!(clamp_str("A", 128), "A ");
        assert_eq!(clamp_str("", 128), "");
        assert_eq!(clamp_str(&"م".repeat(200), 128).chars().count(), 128);
    }
}
