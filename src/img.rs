//! Posters and backdrops: async download, disk cache, WIC decode off-thread, LRU of GPU bitmaps.
use crate::{env::{DATA, HTTP, RT, hash, wake}, gfx::{Bmp, Gfx}};
use std::{collections::HashMap, fs, sync::{Arc, mpsc}, time::{Duration, Instant}};
use tokio::sync::Semaphore;
use windows::{Win32::{Graphics::Imaging::*, System::Com::*}, core::Interface};

pub struct Pixels { w: u32, h: u32, data: Vec<u8>, light: f32, tint: u32 }
enum St { Loading(Instant), Ready(Bmp, Instant), Failed(Instant) }
pub struct Images {
    map: HashMap<(String, u32), (St, u64)>,
    frame: u64,
    tx: mpsc::Sender<((String, u32), Option<Pixels>)>,
    rx: mpsc::Receiver<((String, u32), Option<Pixels>)>,
    net: Arc<Semaphore>,
    /// Pictures that must not queue behind a page full of posters.
    near: Arc<Semaphore>,
    cpu: Arc<Semaphore>,
}

fn decode(bytes: &[u8], want: u32) -> windows::core::Result<Pixels> {
    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) { if self.0 { unsafe { CoUninitialize(); } } }
    }
    unsafe {
        let _com = Com(CoInitializeEx(None, COINIT_MULTITHREADED).is_ok());
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let mut src: IWICBitmapSource = d.GetFrame(0)?.cast()?;
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        if w > want {
            h = (h as u64 * want as u64 / w as u64).max(1) as u32;
            w = want;
            let sc = f.CreateBitmapScaler()?;
            sc.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            src = sc.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let mut data = vec![0u8; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut data)?;
        let (mut sum, mut solid, mut n) = (0f32, 0f32, 0f32);
        for p in data.chunks_exact(4).step_by(7) { sum += 0.11 * p[0] as f32 + 0.59 * p[1] as f32 + 0.3 * p[2] as f32; solid += p[3] as f32 / 255.; n += 1.; }
        // The colour of the picture: lively points count for more than grey ones.
        let mut c = [1f32; 4];
        for p in data.chunks_exact(4).step_by(11) { let (hi, lo) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32); let k = (hi - lo) * (hi - lo) + 30.; for i in 0..3 { c[i] += p[i] as f32 * k; } c[3] += k; }
        let tint = (0..3).fold(0, |a, i| a | ((c[i] / c[3]).min(255.) as u32) << (8 * i));
        Ok(Pixels { w, h, data, tint, light: if solid > n * 0.97 { -1. } else { sum / solid.max(1.) } })
    }
}

pub fn valid_avatar(bytes: &[u8]) -> bool { !bytes.is_empty() && decode(bytes, 256).is_ok() }

/// A width to ask for when the picture is wanted out of focus.
pub const SOFT: u32 = 97;
/// Runs the picture together, so that it can be drawn as large as the window without any detail.
fn soften(p: &mut Pixels) {
    let (w, h, n) = (p.w as usize, p.h as usize, 3isize);
    for _ in 0..3 {
        for (len, lines, step, next) in [(w, h, 4, w * 4), (h, w, w * 4, 4)] {
            let mut line = vec![0u32; len];
            for l in 0..lines { for c in 0..4 {
                let at = |i: usize| l * next + i * step + c;
                for (i, v) in line.iter_mut().enumerate() { *v = (-n..=n).map(|d| p.data[at((i as isize + d).clamp(0, len as isize - 1) as usize)] as u32).sum(); }
                for (i, v) in line.iter().enumerate() { p.data[at(i)] = ((v + n as u32) / (2 * n as u32 + 1)) as u8; }
            } }
        }
    }
}

impl Images {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        // Keep the disk cache under ~250 MB, oldest first.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            let mut files: Vec<_> = fs::read_dir(DATA.join("img")).into_iter().flatten().flatten()
                .filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
            files.sort();
            let mut total: u64 = files.iter().map(|f| f.1).sum();
            for (_, len, path) in files {
                if total < 250 << 20 { break }
                if fs::remove_file(path).is_ok() { total -= len; }
            }
        });
        Images { map: HashMap::new(), frame: 0, tx, rx, net: Arc::new(Semaphore::new(10)), near: Arc::new(Semaphore::new(6)), cpu: Arc::new(Semaphore::new(4)) }
    }
    /// Uploads what finished decoding; true when something changed.
    pub fn pump(&mut self, g: &Gfx) -> bool {
        self.frame += 1;
        let mut any = false;
        while let Ok((key, px)) = self.rx.try_recv() {
            any = true;
            let (light, tint) = px.as_ref().map_or((0., 0), |p| (p.light, p.tint));
            let st = px.and_then(|p| g.upload(&p.data, p.w, p.h)).map(|mut b| { b.light = light; b.tint = tint; St::Ready(b, Instant::now()) }).unwrap_or(St::Failed(Instant::now()));
            self.map.insert(key, (st, self.frame));
        }
        if self.map.len() > 170 {
            let old = self.frame.saturating_sub(120);
            self.map.retain(|_, (s, used)| *used >= old || matches!(s, St::Loading(_)));
        }
        any
    }
    pub fn clear(&mut self) { self.map.retain(|_, (s, _)| matches!(s, St::Loading(_))); }
    /// `None` while loading; the f32 is a fade-in factor. `px` is the wanted width in pixels.
    pub fn get(&mut self, url: &str, px: u32) -> Option<(Bmp, f32)> { self.load(url, px, false) }
    /// The same, ahead of everything else that waits.
    pub fn soon(&mut self, url: &str, px: u32) -> Option<(Bmp, f32)> { self.load(url, px, true) }
    /// Failed, or taking so long that another address is worth a try.
    pub fn late(&self, url: &str, px: u32) -> bool {
        match self.map.get(&(url.to_string(), px)) { Some((St::Failed(_), _)) => true, Some((St::Loading(at), _)) => at.elapsed().as_secs() >= 3, _ => false }
    }
    fn load(&mut self, url: &str, px: u32, first: bool) -> Option<(Bmp, f32)> {
        let key = (url.to_string(), px);
        if let Some((st, used)) = self.map.get_mut(&key) {
            *used = self.frame;
            match st {
                St::Ready(b, at) => return Some((b.clone(), (at.elapsed().as_secs_f32() / 0.22).min(1.))),
                St::Loading(_) => return None,
                St::Failed(at) if at.elapsed() < Duration::from_secs(10) => return None,
                _ => {}
            }
        }
        self.map.insert(key.clone(), (St::Loading(Instant::now()), self.frame));
        let (tx, net, cpu) = (self.tx.clone(), if first { self.near.clone() } else { self.net.clone() }, self.cpu.clone());
        RT.spawn(async move {
            let path = DATA.join("img").join(hash(&key.0));
            let bytes = if let Some((local, _)) = key.0.strip_prefix("file://").and_then(|key| key.rsplit_once('#')) {
                fs::read(local).ok()
            } else {
                match fs::read(&path) {
                    Ok(b) => Some(b),
                    Err(_) => {
                        let _p = net.acquire().await;
                        match HTTP.get(&key.0).send().await {
                            Ok(r) if r.status().is_success() => r.bytes().await.ok().map(|b| { let _ = fs::write(&path, &b); b.to_vec() }),
                            _ => None,
                        }
                    }
                }
            };
            let px = match bytes {
                Some(b) => {
                    let _p = cpu.acquire().await;
                    // Not a picture after all: do not keep it for next time.
                    tokio::task::spawn_blocking(move || { let mut p = decode(&b, px).ok(); if px == SOFT && let Some(p) = &mut p { soften(p); } if p.is_none() { let _ = fs::remove_file(&path); } p }).await.ok().flatten()
                }
                None => None,
            };
            let _ = tx.send((key, px));
            wake();
        });
        None
    }
    pub fn has(&self, url: &str, px: u32) -> bool { matches!(self.map.get(&(url.to_string(), px)), Some((St::Ready(..), _))) }
    pub fn failed(&self, url: &str, px: u32) -> bool {
        matches!(self.map.get(&(url.to_string(), px)), Some((St::Failed(_), _)))
    }
}
