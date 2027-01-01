//! Embedded Watch Party Web Server + Cloudflare Quick Tunnel (`trycloudflare.com`).
//! Lets friends without Rustemio open a browser link and watch the same video, subtitles, and chat in sync.
use crate::{app::{App, Job}, env::{DATA, RT, wake}, subs::Cue};
use std::{
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, LazyLock, RwLock, mpsc},
};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener, task::JoinHandle};
use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};

const CLOUDFLARED: &str = "https://api.github.com/repos/cloudflare/cloudflared/releases/latest";

static STREAM_HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Rustemio/0.7")
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("stream http client")
});

#[derive(Clone, Default)]
pub struct Snap {
    pub title: String,
    pub sub: String,
    pub video_url: String,
    pub play: bool,
    pub pos: f64,
    pub speed: f64,
    pub updated_ms: i64,
    pub sub_vtt: String,
    pub video_revision: u64,
    pub sub_revision: u64,
    pub members: Vec<String>,
    pub chat: Vec<(String, String)>,
}

pub struct WebParty {
    pub token: String,
    pub port: u16,
    pub public_url: Option<String>,
    pub status: String,
    pub snap: Arc<RwLock<Snap>>,
    /// What the subtitles on the page were made from, and when.
    pub subs: (String, std::time::Instant),
    failed: bool,
    server_task: Option<JoinHandle<()>>,
    tunnel: Option<Child>,
}

impl WebParty {
    pub fn start(tx: mpsc::Sender<Job>) -> Option<Self> {
        let token = format!("{}{}", crate::relay::new_code().to_lowercase(), &crate::relay::new_code().to_lowercase()[..2]);
        let snap = Arc::new(RwLock::new(Snap::default()));
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
        std_listener.set_nonblocking(true).ok()?;
        let port = std_listener.local_addr().ok()?.port();

        let (tok_c, snap_c, tx_c) = (token.clone(), snap.clone(), tx.clone());
        let server_task = RT.spawn(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else { return };
            while let Ok((stream, _)) = listener.accept().await {
                let (tok, sn, tx2) = (tok_c.clone(), snap_c.clone(), tx_c.clone());
                RT.spawn(async move { let _ = handle_conn(stream, tok, sn, tx2).await; });
            }
        });

        let mut wp = WebParty {
            token: token.clone(),
            port,
            public_url: None,
            status: "جاري تجهيز رابط الويب…".into(),
            snap,
            subs: (String::new(), std::time::Instant::now()),
            failed: false,
            server_task: Some(server_task),
            tunnel: None,
        };
        wp.spawn_tunnel(tx);
        Some(wp)
    }

    pub fn link(&self) -> String {
        match &self.public_url {
            Some(base) => format!("{base}/p/{}", self.token),
            None => format!("http://127.0.0.1:{}/p/{}", self.port, self.token),
        }
    }

    pub fn failed(&self) -> bool { self.failed }

    fn spawn_tunnel(&mut self, tx: mpsc::Sender<Job>) {
        let port = self.port;
        let tok = self.token.clone();
        RT.spawn(async move {
            let bin = ensure_cloudflared().await;
            let Some(exe) = bin else {
                let _ = tx.send(Box::new(move |a: &mut App| {
                    if let Some(w) = a.web_party.as_mut().filter(|w| w.token == tok) {
                        w.failed = true;
                        w.status = "تعذّر تجهيز رابط الإنترنت".into();
                    }
                }) as Job);
                wake();
                return;
            };
            let child = Command::new(&exe)
                .args(["tunnel", "--url", &format!("http://127.0.0.1:{port}"), "--protocol", "http2", "--no-autoupdate"])
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
                .creation_flags(0x0800_0000)
                .spawn();
            let Ok(mut child) = child else {
                let _ = tx.send(Box::new(move |a: &mut App| {
                    if let Some(w) = a.web_party.as_mut().filter(|w| w.token == tok) {
                        w.failed = true;
                        w.status = "تعذّر تشغيل النفق".into();
                    }
                }) as Job);
                wake();
                return;
            };
            unsafe {
                if let Ok(job) = CreateJobObjectW(None, None) {
                    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                    let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size_of_val(&info) as u32);
                    let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
                }
            }
            let err = child.stderr.take();
            let child_token = tok.clone();
            let _ = tx.send(Box::new(move |a: &mut App| {
                if let Some(w) = a.web_party.as_mut().filter(|w| w.token == child_token) { w.tunnel = Some(child); }
                else { let mut c = child; let _ = c.kill(); let _ = c.wait(); }
            }) as Job);
            wake();

            if let Some(err) = err {
                use std::io::{BufRead, BufReader};
                std::thread::spawn(move || {
                    let mut sent = false;
                    // Keep draining stderr for the lifetime of cloudflared so the pipe never closes/breaks.
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        if !sent
                            && let Some(idx) = line.find("https://")
                            && let Some(end) = line[idx..].find(".trycloudflare.com")
                        {
                            sent = true;
                            let base = line[idx..idx + end + ".trycloudflare.com".len()].to_string();
                            let full = format!("{base}/p/{tok}");
                            let ready_token = tok.clone();
                            let _ = tx.send(Box::new(move |a: &mut App| {
                                if let Some(w) = a.web_party.as_mut().filter(|w| w.token == ready_token) {
                                    w.public_url = Some(base);
                                    w.status = "رابط الويب جاهز".into();
                                    if crate::copy_text(&full) { a.say("تم نسخ رابط الويب لأخوياك"); }
                                }
                            }) as Job);
                            wake();
                        }
                    }
                });
            }
        });
    }

    pub fn stop(&mut self) {
        if let Some(t) = self.server_task.take() { t.abort(); }
        if let Some(mut c) = self.tunnel.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for WebParty {
    fn drop(&mut self) { self.stop(); }
}

/// Cloudflare's own program for the link, fetched once. It is run, so it must be the very file they published: whole, and with
/// the checksum GitHub gives for it.
async fn ensure_cloudflared() -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let dir = DATA.join("bin");
    std::fs::create_dir_all(&dir).ok()?;
    let (local, seal) = (dir.join("cloudflared.exe"), dir.join("cloudflared.ok"));
    if local.exists() && seal.exists() { return Some(local); }
    let about = STREAM_HTTP.get(CLOUDFLARED).timeout(std::time::Duration::from_secs(20)).send().await.ok()?.text().await.ok()?;
    let about: serde_json::Value = serde_json::from_str(&about).ok()?;
    let file = about["assets"].as_array()?.iter().find(|a| a["name"] == "cloudflared-windows-amd64.exe")?;
    let (from, sum) = (file["browser_download_url"].as_str()?, file["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase());
    if !from.starts_with("https://github.com/cloudflare/cloudflared/") { return None }
    // Another may be on its way already, from a room that was left again.
    let tmp = dir.join(format!("cloudflared.{:x}.part", crate::relay::random_id()));
    let got = async {
        use std::io::Write;
        let mut r = STREAM_HTTP.get(from).send().await.ok()?.error_for_status().ok()?;
        let (mut f, mut h) = (std::fs::File::create(&tmp).ok()?, Sha256::new());
        while let Some(c) = r.chunk().await.ok()? { f.write_all(&c).ok()?; h.update(&c); }
        Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>())
    }.await;
    let done = got == Some(sum) && std::fs::rename(&tmp, &local).is_ok() && std::fs::write(&seal, "").is_ok();
    if !done { let _ = std::fs::remove_file(&tmp); }
    done.then_some(local)
}

/// `late`: seconds the lines are shown after their own time here.
pub fn cues_to_vtt(cues: &[Cue], late: f64) -> String {
    let mut out = String::from("WEBVTT\n\n");
    let fmt = |t: f64| {
        let ms = (t.max(0.) * 1000.).round() as u64;
        let h = ms / 3_600_000;
        let m = (ms % 3_600_000) / 60_000;
        let s = (ms % 60_000) / 1000;
        let r = ms % 1000;
        format!("{h:02}:{m:02}:{s:02}.{r:03}")
    };
    for c in cues {
        out.push_str(&format!("{} --> {}\n{}\n\n", fmt(c.at + late), fmt(c.end + late), c.text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n").replace("-->", "→")));
    }
    out
}

/// Head and body: they often come one after the other, and the head alone may come in pieces.
async fn read_request(sock: &mut (impl AsyncReadExt + Unpin)) -> std::io::Result<String> {
    let mut all = vec![];
    let mut b = [0u8; 4096];
    loop {
        let n = sock.read(&mut b).await?;
        all.extend_from_slice(&b[..n]);
        if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            let body = String::from_utf8_lossy(&all[..i]).lines().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.trim().parse::<usize>().ok())).unwrap_or(0);
            if all.len() >= i + 4 + body.min(16384) { break }
        }
        if n == 0 || all.len() > 32768 { break }
    }
    Ok(String::from_utf8_lossy(&all).into_owned())
}

async fn handle_conn(mut sock: tokio::net::TcpStream, token: String, snap: Arc<RwLock<Snap>>, tx: mpsc::Sender<Job>) -> std::io::Result<()> {
    let wait = std::time::Duration::from_secs(20);
    let Ok(got) = tokio::time::timeout(wait, read_request(&mut sock)).await else { return Ok(()) };
    let req = got?;
    if req.is_empty() { return Ok(()); }
    let mut lines = req.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    let mut range_hdr: Option<String> = None;
    for l in lines {
        if l.is_empty() { break; }
        if let Some((k, v)) = l.split_once(':') && k.eq_ignore_ascii_case("range") {
            range_hdr = Some(v.trim().to_string());
        }
    }

    let prefix = format!("/p/{token}");
    if path == prefix || path == format!("{prefix}/") {
        let html = WEB_HTML.replace("__PREFIX__", &prefix);
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", html.len());
        sock.write_all(resp.as_bytes()).await?;
        sock.write_all(html.as_bytes()).await?;
        return Ok(());
    }
    if path == format!("{prefix}/state") {
        let body = {
            let s = snap.read().unwrap();
            serde_json::json!({
                "title": s.title, "sub": s.sub, "play": s.play, "pos": s.pos, "speed": s.speed,
                "updated_ms": s.updated_ms, "server_ms": chrono::Utc::now().timestamp_millis(),
                "has_video": !s.video_url.is_empty(), "has_sub": !s.sub_vtt.is_empty(),
                "video_revision": s.video_revision, "sub_revision": s.sub_revision,
                "members": s.members, "chat": s.chat,
            }).to_string()
        };
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        sock.write_all(resp.as_bytes()).await?;
        sock.write_all(body.as_bytes()).await?;
        return Ok(());
    }
    if path == format!("{prefix}/sub.vtt") {
        let vtt = snap.read().unwrap().sub_vtt.clone();
        let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/vtt; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", vtt.len());
        sock.write_all(resp.as_bytes()).await?;
        sock.write_all(vtt.as_bytes()).await?;
        return Ok(());
    }
    if method == "POST" && path == format!("{prefix}/chat") {
        if let Some((_, body)) = req.split_once("\r\n\r\n")
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(body.trim())
        {
            let name = v["name"].as_str().unwrap_or("Web").chars().take(24).collect::<String>();
            let text = v["text"].as_str().unwrap_or("").trim().chars().take(240).collect::<String>();
            if !text.is_empty() {
                let _ = tx.send(Box::new(move |a: &mut App| a.party_web_say(name, text)) as Job);
                wake();
            }
        }
        sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await?;
        return Ok(());
    }
    if path == format!("{prefix}/stream") {
        let url = snap.read().unwrap().video_url.clone();
        if url.is_empty() {
            sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?;
            return Ok(());
        }
        let mut req_b = STREAM_HTTP.get(&url);
        if let Some(rg) = range_hdr { req_b = req_b.header("Range", rg); }
        let Ok(res) = req_b.send().await else {
            sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?;
            return Ok(());
        };
        let status = res.status().as_u16();
        let reason = res.status().canonical_reason().unwrap_or("OK");
        let ctype = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("video/mp4");
        let mut head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n");
        if let Some(cl) = res.headers().get("content-length").and_then(|v| v.to_str().ok()) {
            head.push_str(&format!("Content-Length: {cl}\r\n"));
        }
        if let Some(cr) = res.headers().get("content-range").and_then(|v| v.to_str().ok()) {
            head.push_str(&format!("Content-Range: {cr}\r\n"));
        }
        head.push_str("\r\n");
        sock.write_all(head.as_bytes()).await?;
        if method == "HEAD" { return Ok(()); }
        let mut res = res;
        while let Ok(Some(chunk)) = res.chunk().await {
            if sock.write_all(&chunk).await.is_err() { break; }
        }
        return Ok(());
    }
    sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found").await?;
    Ok(())
}

const WEB_HTML: &str = r#"<!doctype html>
<html lang="ar" dir="rtl">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Rustemio Watch Party</title>
<style>
  *{box-sizing:border-box;margin:0;padding:0;font-family:system-ui,-apple-system,"Segoe UI",sans-serif}
  body{background:#07080c;color:#f3f4f6;height:100vh;display:flex;flex-direction:column;overflow:hidden}
  header{display:flex;align-items:center;justify-content:space-between;padding:12px 20px;background:#10121a;border-bottom:1px solid rgba(255,255,255,.08)}
  .brand{font-weight:800;font-size:18px;letter-spacing:.3px;display:flex;align-items:center;gap:10px}
  .dot{width:9px;height:9px;border-radius:50%;background:#22c55e;box-shadow:0 0 8px #22c55e}
  .title{font-size:15px;color:#d1d5db}
  main{flex:1;display:flex;min-height:0}
  .stage{flex:1;background:#000;position:relative;display:flex;align-items:center;justify-content:center}
  video{width:100%;height:100%;max-height:100%;outline:none}
  .wait{position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:rgba(7,8,12,.82);text-align:center;padding:24px}
  .btn{background:#60a5fa;color:#050506;border:none;border-radius:999px;padding:12px 28px;font-size:15px;font-weight:700;cursor:pointer}
  aside{width:320px;background:#0d0f16;border-right:1px solid rgba(255,255,255,.08);display:flex;flex-direction:column}
  .members{padding:12px 14px;font-size:13px;color:#9ca3af;border-bottom:1px solid rgba(255,255,255,.06)}
  .chat{flex:1;overflow-y:auto;padding:12px;display:flex;flex-direction:column;gap:8px}
  .msg{background:rgba(255,255,255,.06);padding:8px 11px;border-radius:12px;font-size:14px;line-height:1.45}
  .msg b{display:block;font-size:12px;color:#93c5fd;margin-bottom:2px}
  form{display:flex;gap:6px;padding:10px;border-top:1px solid rgba(255,255,255,.08)}
  input{flex:1;background:rgba(255,255,255,.08);border:1px solid rgba(255,255,255,.12);color:#fff;border-radius:10px;padding:8px 10px;font-size:14px;outline:none}
  @media(max-width:840px){main{flex-direction:column}aside{width:100%;height:38vh;border-right:none;border-top:1px solid rgba(255,255,255,.08)}}
</style>
</head>
<body>
<header>
  <div class="brand"><span class="dot"></span> Rustemio · نتابع سوا</div>
  <div class="title" id="now">بانتظار تشغيل الفلم…</div>
</header>
<main>
  <div class="stage">
    <video id="v" controls playsinline crossorigin="anonymous"></video>
    <div class="wait" id="wait">
      <div id="wtxt">اضغط للانضمام للمشاهدة المتزامنة</div>
      <button class="btn" id="join">انضم للمشاهدة</button>
    </div>
  </div>
  <aside>
    <div class="members" id="who">الأعضاء: …</div>
    <div class="chat" id="chat"></div>
    <form id="f"><input id="msg" placeholder="اكتب رسالة…" autocomplete="off"><button class="btn" style="padding:8px 14px;border-radius:10px">إرسال</button></form>
  </aside>
</main>
<script>
const P="__PREFIX__", v=document.getElementById("v"), wait=document.getElementById("wait"), wtxt=document.getElementById("wtxt");
const nowEl=document.getElementById("now"), whoEl=document.getElementById("who"), chatEl=document.getElementById("chat");
let joined=false, loaded=false, videoRevision, subRevision, track, lastChat;
let myName=localStorage.getItem("r_name")||"ضيف";
document.getElementById("join").onclick=()=>{
  const n=prompt("اسمك في الدردشة:", myName);
  if(n&&n.trim()){myName=n.trim();localStorage.setItem("r_name",myName);}
  joined=true; wait.style.display="none";
  if(loaded) v.play().catch(()=>{});
};
document.getElementById("f").onsubmit=async e=>{
  e.preventDefault();
  const inp=document.getElementById("msg"), text=inp.value.trim();
  if(!text)return; inp.value="";
  await fetch(P+"/chat",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({name:myName,text})}).catch(()=>{});
};
async function sync(){
  try{
    const r=await fetch(P+"/state",{cache:"no-store"});
    if(!r.ok)return;
    const s=await r.json();
    nowEl.textContent=s.title?(s.sub?s.title+" · "+s.sub:s.title):"بانتظار تشغيل الفلم…";
    whoEl.textContent="الأعضاء ("+(s.members||[]).length+"): "+(s.members||[]).join("، ");
    const chat=JSON.stringify(s.chat||[]);
    if(chat!==lastChat){
      lastChat=chat;
      chatEl.replaceChildren(...(s.chat||[]).map(([name, text])=>{
        const row=document.createElement("div"), author=document.createElement("b");
        row.className="msg"; author.textContent=name;
        row.append(author, document.createTextNode(text));
        return row;
      }));
      chatEl.scrollTop=chatEl.scrollHeight;
    }
    if(videoRevision!==s.video_revision){
      videoRevision=s.video_revision;
      loaded=s.has_video;
      if(loaded) v.src=P+"/stream?v="+videoRevision;
      else if(v.hasAttribute("src")){ v.removeAttribute("src"); v.load(); }
    }
    if(subRevision!==s.sub_revision){
      subRevision=s.sub_revision;
      if(track){ track.remove(); track=null; }
      if(s.has_sub){
        track=document.createElement("track");
        track.kind="subtitles"; track.label="Subtitles"; track.src=P+"/sub.vtt?v="+subRevision; track.default=true;
        v.appendChild(track);
      }
    }
    if(joined && loaded){
      const elapsed=s.play?Math.max(0,(s.server_ms-s.updated_ms)/1000)*(s.speed||1):0;
      const target=Math.max(0,(s.pos||0)+elapsed);
      if(v.readyState>=1 && Math.abs(v.currentTime-target)>1.8) v.currentTime=target;
      if(v.playbackRate!==(s.speed||1)) v.playbackRate=s.speed||1;
      if(s.play && v.paused) v.play().catch(()=>{});
      if(!s.play && !v.paused) v.pause();
    } else if(!s.has_video){
      wtxt.textContent="الغرفة مفتوحة — بانتظار صاحب الغرفة يشغّل الفلم أو الحلقة";
    }
  }catch{}finally{ setTimeout(sync,1200); }
}
sync();
</script>
</body>
</html>"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_in_pieces() {
        RT.block_on(async {
            let (mut a, mut b) = tokio::io::duplex(64);
            let t = tokio::spawn(async move { read_request(&mut b).await.unwrap() });
            for p in ["POST /p/x/chat HTTP/1.1\r\nContent-Le", "ngth: 15\r\n\r\n", "{\"text\":", "\"hey\"}"] { a.write_all(p.as_bytes()).await.unwrap(); tokio::time::sleep(std::time::Duration::from_millis(5)).await; }
            drop(a);
            assert!(t.await.unwrap().ends_with("\r\n\r\n{\"text\":\"hey\"}"));
        });
    }
    #[test]
    fn subtitles_for_the_page() {
        let v = cues_to_vtt(&[Cue { at: 1., end: 2.5, text: "a\n\nb --> c".into() }], 0.5);
        assert_eq!(v, "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\na\nb → c\n\n");
    }
}
