//! Carries a party's messages between its members. There is no server of our own: the messages go through two public
//! relays (MQTT) at once, so one of them may be down. They are sealed with a key made from the room's code, which the
//! relays never see; neither do they learn a name, a title or the code from them.
use crate::{app::{App, Job}, env::{RT, wake}};
use std::{sync::{Arc, mpsc}, time::{Duration, Instant}};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream, sync::broadcast, time::{sleep, timeout}};
use windows::Win32::Security::Cryptography::*;

const RELAYS: [(&str, u16); 2] = [("broker.emqx.io", 8883), ("broker.hivemq.com", 8883)];
/// Without letters that are taken for one another.
const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const CODE: usize = 10;

pub fn random(b: &mut [u8]) { let e = unsafe { BCryptGenRandom(None, b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }; assert!(e.is_ok(), "no random numbers"); }
pub fn random_id() -> u64 { let mut b = [0; 8]; random(&mut b); u64::from_le_bytes(b) >> 11 | 1 }
pub fn new_code() -> String {
    let mut s = String::new();
    while s.len() < CODE {
        let mut b = [0];
        random(&mut b);
        // Values past the last full round would favour the first letters.
        if (b[0] as usize) < 256 / LETTERS.len() * LETTERS.len() { s.push(LETTERS[b[0] as usize % LETTERS.len()] as char); }
    }
    s
}
pub fn show_code(c: &str) -> String { if c.len() == CODE { format!("{}-{}", &c[..5], &c[5..]) } else { c.into() } }
/// The code in what was typed, or in a whole invitation.
pub fn find_code(s: &str) -> Option<String> {
    let tidy = |w: &str| Some(w.chars().filter(|c| *c != '-').collect::<String>().to_uppercase()).filter(|c| c.len() == CODE && c.bytes().all(|b| LETTERS.contains(&b)));
    s.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').filter(|w| w.contains('-')).find_map(tidy).or_else(|| tidy(&s.split_whitespace().collect::<String>()))
}

#[derive(Clone)]
pub struct Seal { key: [u8; 32], topic: String }
impl Seal {
    /// Slow on purpose: whoever listens in at a relay would have to do this for every code they try.
    pub fn new(code: &str) -> Option<Seal> {
        use sha2::{Digest, Sha256};
        let mut k = [0u8; 32];
        unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(code.as_bytes()), Some(b"rustemio party 1"), 300_000, &mut k, 0) }.ok().ok()?;
        let part = |n: &[u8]| Sha256::new().chain_update(k).chain_update(n).finalize();
        Some(Seal { key: part(b"key").into(), topic: format!("rustemio/party/{}", part(b"topic")[..16].iter().map(|b| format!("{b:02x}")).collect::<String>()) })
    }
    fn run(&self, nonce: &mut [u8; 12], tag: &mut [u8; 16], data: &[u8], seal: bool) -> Option<Vec<u8>> {
        unsafe {
            let mut k = BCRYPT_KEY_HANDLE::default();
            BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, &self.key, 0).ok().ok()?;
            let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO { cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32, dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, pbNonce: nonce.as_mut_ptr(), cbNonce: 12, pbTag: tag.as_mut_ptr(), cbTag: 16, ..Default::default() };
            let (mut out, mut n) = (vec![0u8; data.len()], 0);
            let info = Some(&info as *const _ as *const core::ffi::c_void);
            let e = if seal { BCryptEncrypt(k, Some(data), info, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) } else { BCryptDecrypt(k, Some(data), info, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) };
            let _ = BCryptDestroyKey(k);
            (e.is_ok() && n as usize == data.len()).then_some(out)
        }
    }
    pub fn close(&self, data: &[u8]) -> Option<Vec<u8>> {
        let (mut nonce, mut tag) = ([0; 12], [0; 16]);
        random(&mut nonce);
        let body = self.run(&mut nonce, &mut tag, data, true)?;
        Some([&nonce[..], &tag[..], &body].concat())
    }
    pub fn open(&self, d: &[u8]) -> Option<Vec<u8>> {
        if d.len() < 29 { return None }
        self.run(&mut d[..12].try_into().ok()?, &mut d[12..28].try_into().ok()?, &d[28..], false)
    }
}

/// Ends when dropped, once what was given to it has gone out.
pub struct Line { out: broadcast::Sender<Arc<Vec<u8>>> }
impl Line {
    pub fn send(&self, m: Vec<u8>) { let _ = self.out.send(Arc::new(m)); }
    /// `got` is called for every message that opens with the key, on the interface's thread, with the moment it came in;
    /// with nothing when a relay has just been reached.
    pub fn new(seal: Seal, tx: mpsc::Sender<Job>, got: fn(&mut App, Option<Vec<u8>>, Instant, u64), room: u64) -> Line {
        let (out, _) = broadcast::channel(64);
        for (host, port) in RELAYS {
            let (seal, tx, mut rx) = (seal.clone(), tx.clone(), out.subscribe());
            RT.spawn(async move {
                let mut wait = 1;
                loop {
                    let t = Instant::now();
                    match talk(host, port, &seal, &tx, &mut rx, got, room).await { Ok(()) => return, Err(e) => eprintln!("relay {host}: {e}") }
                    wait = if t.elapsed().as_secs() > 60 { 1 } else { (wait * 2).min(20) };
                    sleep(Duration::from_secs(wait)).await;
                    // What piled up meanwhile is old.
                    loop { match rx.try_recv() { Err(broadcast::error::TryRecvError::Closed) => return, Err(broadcast::error::TryRecvError::Empty) => break, _ => {} } }
                }
            });
        }
        Line { out }
    }
}

type Fail = Box<dyn std::error::Error + Send + Sync>;
fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let (mut v, mut n) = (vec![kind], body.len());
    loop { let b = (n % 128) as u8; n /= 128; v.push(if n > 0 { b | 128 } else { b }); if n == 0 { break } }
    v.extend_from_slice(body);
    v
}
fn text(s: &str) -> Vec<u8> { [&(s.len() as u16).to_be_bytes()[..], s.as_bytes()].concat() }
async fn read(s: &mut (impl AsyncReadExt + Unpin)) -> Result<(u8, Vec<u8>), Fail> {
    let kind = s.read_u8().await?;
    let mut n = 0usize;
    for i in 0..4 { let b = s.read_u8().await? as usize; n |= (b & 127) << (7 * i); if b < 128 { break } }
    if n > 65536 { return Err("too long".into()) }
    let mut b = vec![0; n];
    s.read_exact(&mut b).await?;
    Ok((kind, b))
}
async fn talk(host: &str, port: u16, seal: &Seal, tx: &mpsc::Sender<Job>, rx: &mut broadcast::Receiver<Arc<Vec<u8>>>, got: fn(&mut App, Option<Vec<u8>>, Instant, u64), room: u64) -> Result<(), Fail> {
    let limit = Duration::from_secs(10);
    let tcp = timeout(limit, TcpStream::connect((host, port))).await??;
    tcp.set_nodelay(true)?;
    let tls = tokio_native_tls::TlsConnector::from(tokio_native_tls::native_tls::TlsConnector::new()?);
    let mut s = timeout(limit, tls.connect(host, tcp)).await??;
    let hello = [&text("MQTT")[..], &[4, 2, 0, 40], &text(&format!("r{:x}", random_id()))].concat();
    s.write_all(&packet(0x10, &hello)).await?;
    s.write_all(&packet(0x82, &[&[0, 1][..], &text(&seal.topic), &[0]].concat())).await?;
    s.flush().await?;
    let (mut r, mut w) = tokio::io::split(s);
    let tell = |m: Option<Vec<u8>>| { let at = Instant::now(); let _ = tx.send(Box::new(move |a: &mut App| got(a, m, at, room))); wake(); };
    let listen = async {
        loop {
            let (kind, b) = timeout(Duration::from_secs(60), read(&mut r)).await??;
            match kind >> 4 {
                2 if b.get(1) != Some(&0) => return Err::<(), Fail>("turned away".into()),
                9 if b.get(2).is_some_and(|c| *c >= 128) => return Err("may not listen".into()),
                9 => tell(None),
                3 if b.len() > 2 => {
                    let n = 2 + u16::from_be_bytes([b[0], b[1]]) as usize;
                    if let Some(m) = b.get(n..).and_then(|m| seal.open(m)) { tell(Some(m)); }
                }
                _ => {}
            }
        }
    };
    let speak = async {
        loop {
            match timeout(Duration::from_secs(20), rx.recv()).await {
                Ok(Ok(m)) => w.write_all(&packet(0x30, &[&text(&seal.topic)[..], &m].concat())).await?,
                Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
                Ok(Err(_)) => { let _ = w.write_all(&packet(0xe0, &[])).await; let _ = w.flush().await; return Ok::<(), Fail>(()) }
                Err(_) => w.write_all(&packet(0xc0, &[])).await?,
            }
            w.flush().await?;
        }
    };
    futures::future::select(Box::pin(listen), Box::pin(speak)).await.factor_first().0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_code_opens_it() {
        let (a, b) = (Seal::new("ABCDEFGHJK").unwrap(), Seal::new("ABCDEFGHJM").unwrap());
        let m = a.close("مرحبا".as_bytes()).unwrap();
        assert_eq!(a.open(&m).unwrap(), "مرحبا".as_bytes());
        assert!(b.open(&m).is_none() && a.topic != b.topic);
        let mut bad = m.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(a.open(&bad).is_none() && a.open(&m[..20]).is_none());
        assert_ne!(a.close(b"x"), a.close(b"x"));
    }
    #[test]
    fn code_is_found() {
        let c = new_code();
        assert_eq!(find_code(&show_code(&c)), Some(c.clone()));
        assert_eq!(find_code(&c.to_lowercase()), Some(c.clone()));
        assert_eq!(find_code(&format!("Watch with me in Rustemio, party code: {}", show_code(&c))), Some(c));
        assert_eq!(find_code("hello-there"), None);
        assert_eq!(find_code(""), None);
    }
    #[test]
    fn lengths() {
        assert_eq!(packet(0x30, &[0; 200])[..3], [0x30, 0xc8, 1]);
        assert_eq!(packet(0xc0, &[]), [0xc0, 0]);
    }
}
