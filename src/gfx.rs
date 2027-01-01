//! Direct2D/DirectWrite canvas on a DirectComposition surface that sits above the video window.
use std::{cell::{Cell, RefCell}, collections::HashMap};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *}, Direct3D::*, Direct3D11::*, DirectComposition::*, DirectWrite::*,
            Dxgi::{Common::*, *},
        },
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
impl R {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn has(&self, (x, y): (f32, f32)) -> bool { x >= self.x && x < self.right() && y >= self.y && y < self.bottom() }
    pub fn grow(&self, d: f32) -> R { r(self.x - d, self.y - d, self.w + 2. * d, self.h + 2. * d) }
    pub fn and(&self, o: &R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        r(x, y, (self.right().min(o.right()) - x).max(0.), (self.bottom().min(o.bottom()) - y).max(0.))
    }
    pub fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() } }
}

/// A theme. Drawing code uses the midnight hex values as names; `C::d2d` swaps in the active palette.
#[derive(Clone, Copy)]
pub struct Pal { pub id: &'static str, pub name: &'static str, pub bg: u32, pub panel: u32, pub raise: u32, pub hi: u32, pub soft: u32, pub muted: u32, pub dim: u32, pub acc: u32, pub on_acc: u32 }
const fn pal(id: &'static str, name: &'static str, c: [u32; 9]) -> Pal { Pal { id, name, bg: c[0], panel: c[1], raise: c[2], hi: c[3], soft: c[4], muted: c[5], dim: c[6], acc: c[7], on_acc: c[8] } }
pub const THEMES: [Pal; 8] = [
    pal("midnight", "منتصف الليل", [0x050506, 0x101012, 0x17171a, 0xffffff, 0xd6d6da, 0xa3a3ab, 0x74747d, 0xffffff, 0x000000]),
    pal("graphite", "رمادي", [0x1a1a1d, 0x25252a, 0x303036, 0xffffff, 0xdcdce0, 0xb0b0b8, 0x85858f, 0xffffff, 0x000000]),
    pal("navy", "أزرق ليلي", [0x070b16, 0x0f1626, 0x182238, 0xf2f6ff, 0xcdd8ec, 0x9fb0cc, 0x6f809d, 0x7db2ff, 0x06101f]),
    pal("violet", "بنفسجي", [0x0c0714, 0x171024, 0x221833, 0xf8f3ff, 0xdacfea, 0xb0a2c6, 0x7f7196, 0xc29bff, 0x14081f]),
    pal("forest", "أخضر", [0x06100b, 0x0d1a13, 0x15271d, 0xf1fff7, 0xcbe0d4, 0x9cb8a8, 0x6d8a7a, 0x6fe0a0, 0x04140b]),
    pal("crimson", "عنّابي", [0x120609, 0x1d0c11, 0x2b131a, 0xfff4f5, 0xe8cfd3, 0xc3a0a6, 0x937077, 0xff7d90, 0x22060b]),
    pal("sand", "رملي", [0x120e08, 0x1d1710, 0x2b2318, 0xfffaf0, 0xe6dac6, 0xbdae96, 0x8c7e68, 0xf0c987, 0x1f1606]),
    pal("light", "أبيض", [0xf4f4f6, 0xffffff, 0xe3e3e8, 0x0b0b0d, 0x2c2c33, 0x55555e, 0x7a7a84, 0x0b0b0d, 0xffffff]),
];
thread_local! { static PAL: std::cell::Cell<Pal> = const { std::cell::Cell::new(THEMES[0]) }; }
thread_local! { static CORNERS: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) }; }
/// Scales every rounded corner, so one setting changes the whole feel.
pub fn set_corners(k: f32) { CORNERS.with(|c| c.set(k)) }
pub fn corner(rad: f32, a: &R) -> f32 { if rad <= 3. { rad } else { (rad * CORNERS.with(|c| c.get())).min(a.w.min(a.h) / 2.) } }
pub fn set_pal(p: Pal) { PAL.with(|c| c.set(p)) }
/// The theme with the user's own highlight colour, if one was chosen.
pub fn themed(id: &str, accent: u32) -> Pal {
    let mut p = theme(id);
    if accent != 0 {
        p.acc = accent;
        // Black or white on top, whichever reads better.
        let l = 0.3 * (accent >> 16 & 255) as f32 + 0.59 * (accent >> 8 & 255) as f32 + 0.11 * (accent & 255) as f32;
        p.on_acc = if l > 128. { 0 } else { 0xffffff };
    }
    p
}
pub fn theme(id: &str) -> Pal { THEMES.iter().find(|p| p.id == id).copied().unwrap_or(THEMES[0]) }
/// Filled highlights (main button, progress), the text on them, and white that no theme changes.
pub const ACC: C = C(0xfffffe, 1.);
pub const ONA: C = C(0x000001, 1.);
pub const WHITE: C = C(0xfffffd, 1.);

const RAW: u32 = 1 << 24;
/// A colour no theme touches.
pub const fn raw(c: u32) -> C { C(c | RAW, 1.) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C(pub u32, pub f32);
impl C {
    pub fn a(self, k: f32) -> C { C(self.0, self.1 * k) }
    /// The colour the active theme gives this name.
    fn hex(self) -> u32 {
        let p = PAL.with(|c| c.get());
        match self.0 {
            o if o & RAW != 0 => o & 0xffffff,
            0xffffff => p.hi, 0xfffffe => p.acc, 0x000001 => p.on_acc, 0x050506 => p.bg,
            0x101012 | 0x0d0d0f | 0x0b0b0d | 0x0a0a0c => p.panel, 0x17171a | 0x131315 | 0x1c1c20 => p.raise,
            0xd6d6da | 0xd0d0d6 | 0xdcdce0 => p.soft, 0xa3a3ab | 0x9a9aa2 => p.muted, 0x74747d => p.dim, 0xfffffd => 0xffffff, o => o,
        }
    }
    pub fn d2d(self) -> D2D1_COLOR_F {
        let hex = self.hex();
        let f = |s: u32| ((hex >> s) & 255) as f32 / 255.;
        D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a: self.1 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { Right, Left, Center }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum W { Medium, Bold, Black }

#[derive(Clone, Copy)]
pub struct T { pub size: f32, pub w: W, pub c: C, pub al: Al, pub lines: u32, pub mid: bool, pub wide: bool, pub own: bool, pub brand: bool, pub mine: bool }
/// Headings and labels: Thmanyah with its elongated (ss01) letterforms.
pub const fn t(size: f32, w: W, c: C) -> T { T { size, w, c, al: Al::Right, lines: 1, mid: false, wide: true, own: true, brand: false, mine: false } }
impl T {
    pub const fn center(mut self) -> T { self.al = Al::Center; self }
    pub const fn left(mut self) -> T { self.al = Al::Left; self }
    pub const fn lines(mut self, n: u32) -> T { self.lines = n; self }
    pub const fn mid(mut self) -> T { self.mid = true; self }
    /// Text that is not the app's own wording (subtitles, what the user typed): never translated.
    pub const fn verbatim(mut self) -> T { self.own = false; self }
    /// Thmanyah in English too: the subtitle look is the user's choice.
    pub const fn thmanyah(mut self) -> T { self.brand = true; self }
    /// The font file the user added for subtitles.
    pub const fn mine(mut self) -> T { self.mine = true; self.wide = false; self }
    /// Regular letterforms, for running text.
    pub const fn body(mut self) -> T { self.wide = false; self }
}

pub fn is_arabic(s: &str) -> bool { s.chars().any(|c| matches!(c, '\u{600}'..='\u{6ff}' | '\u{750}'..='\u{77f}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')) }

#[derive(Clone)]
pub struct Bmp { pub brush: ID2D1BitmapBrush1, pub w: f32, pub h: f32,
    /// Average brightness of what is not see-through, 0 to 255; negative for a picture without transparency.
    pub light: f32,
    /// Its main colour.
    pub tint: u32 }

type LayoutKey = (String, i32, W, Al, i32, u32, bool, bool, bool);

pub struct Gfx {
    pub dc: ID2D1DeviceContext5,
    swap: IDXGISwapChain1,
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    dw: IDWriteFactory5,
    fonts: IDWriteFontCollection1,
    family: HSTRING,
    loader: IDWriteInMemoryFontFileLoader,
    own: Option<(IDWriteFontCollection1, HSTRING)>,
    ar_own: Option<(IDWriteFontCollection1, HSTRING)>,
    en_own: Option<(IDWriteFontCollection1, HSTRING)>,
    /// A plain face for the English interface; Thmanyah's Latin letters are ornate and tire the eye in menus.
    latin: HSTRING,
    /// Labels without the elongated letterforms.
    straight: Cell<bool>,
    brush: ID2D1SolidColorBrush,
    wide: IDWriteTypography,
    layouts: RefCell<HashMap<LayoutKey, (IDWriteTextLayout, f32, f32)>>,
    icons: RefCell<HashMap<(usize, u32, bool), ID2D1SvgDocument>>,
    pub scale: f32,
    pub w: f32,
    pub h: f32,
    /// Pages are laid out right to left. In English each x becomes `mirror - x`, which turns the whole layout around.
    mirror: Cell<Option<f32>>,
    /// Clips in force as they are on screen, and how many see-through layers are open.
    pub clips: RefCell<Vec<R>>,
    pub layers: Cell<u32>,
    pub lenses: RefCell<crate::glass::Lenses>,
}

static FONTS: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/thmanyahserifdisplay-Medium.otf"),
    include_bytes!("../assets/fonts/thmanyahserifdisplay-Bold.otf"),
    include_bytes!("../assets/fonts/thmanyahserifdisplay-Black.otf"),
];

/// A collection holding just these files, and the name of its first family.
fn collect(dw: &IDWriteFactory5, loader: &IDWriteInMemoryFontFileLoader, files: &[&[u8]]) -> Result<(IDWriteFontCollection1, HSTRING)> {
    unsafe {
        let set: IDWriteFontSetBuilder1 = dw.CreateFontSetBuilder()?;
        for f in files { set.AddFontFile(&loader.CreateInMemoryFontFileReference(dw, f.as_ptr() as _, f.len() as u32, None)?)?; }
        let fonts = dw.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
        let names = fonts.GetFontFamily(0)?.GetFamilyNames()?;
        let mut buf = [0u16; 256];
        names.GetString(0, &mut buf)?;
        Ok((fonts, HSTRING::from_wide(&buf[..names.GetStringLength(0)? as usize])))
    }
}

impl Gfx {
    /// Takes a font file for `T::mine`, or lets go of it. False when it is not a font.
    pub fn own_font(&mut self, file: Option<&[u8]>) -> bool {
        let made = file.map(|f| collect(&self.dw, &self.loader, &[f]));
        if matches!(made, Some(Err(_))) { return false }
        self.own = made.and_then(|m| m.ok());
        self.layouts.borrow_mut().retain(|k, _| !k.8);
        true
    }
    /// Name of the user's font.
    pub fn own_name(&self) -> Option<String> { self.own.as_ref().map(|o| o.1.to_string()) }
    pub fn set_ar_font(&mut self, file: Option<&[u8]>) -> bool {
        let made = file.map(|f| collect(&self.dw, &self.loader, &[f]));
        if matches!(made, Some(Err(_))) { return false }
        self.ar_own = made.and_then(|m| m.ok());
        self.layouts.borrow_mut().clear();
        true
    }
    pub fn set_en_font(&mut self, file: Option<&[u8]>) -> bool {
        let made = file.map(|f| collect(&self.dw, &self.loader, &[f]));
        if matches!(made, Some(Err(_))) { return false }
        self.en_own = made.and_then(|m| m.ok());
        self.layouts.borrow_mut().clear();
        true
    }
    pub fn ar_font_name(&self) -> Option<String> { self.ar_own.as_ref().map(|o| o.1.to_string()) }
    pub fn en_font_name(&self) -> Option<String> { self.en_own.as_ref().map(|o| o.1.to_string()) }
    pub fn new(hwnd: HWND, pw: u32, ph: u32, scale: f32) -> Result<Gfx> {
        unsafe {
            let mut dev = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED;
            let hw = D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None);
            if hw.is_err() {
                D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
            }
            let dxgi: IDXGIDevice = dev.unwrap().cast()?;
            let factory: ID2D1Factory6 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc: ID2D1DeviceContext5 = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?.cast()?;
            let dxgi_factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: pw.max(8), Height: ph.max(8), Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default()
            };
            let swap = dxgi_factory.CreateSwapChainForComposition(&dxgi, &desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            // topmost = true: composed above child windows, which is where mpv draws.
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;

            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
            let (fonts, family) = collect(&dw, &loader, &FONTS)?;
            let mut sys = None;
            dw.cast::<IDWriteFactory>()?.GetSystemFontCollection(&mut sys, false)?;
            let has = |n: &HSTRING| sys.as_ref().is_some_and(|c| { let (mut i, mut ok) = (0, BOOL(0)); c.FindFamilyName(n, &mut i, &mut ok).is_ok() && ok.as_bool() });
            let latin = [h!("Segoe UI Variable Display"), h!("Segoe UI")].into_iter().find(|n| has(n)).unwrap_or(h!("Segoe UI")).clone();
            let wide = dw.CreateTypography()?;
            for tag in [b"ss01", b"kern", b"liga"] {
                wide.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG(u32::from_le_bytes(*tag)), parameter: 1 })?;
            }
            let brush = dc.CreateSolidColorBrush(&C(0, 1.).d2d(), None)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut g = Gfx {
                dc, swap, dcomp, _target: target, _visual: visual, dw, fonts, family, loader, own: None, ar_own: None, en_own: None, latin, straight: Cell::new(false), brush, wide,
                layouts: Default::default(), icons: Default::default(), scale, w: 0., h: 0., mirror: Cell::new(None), clips: Default::default(), layers: Cell::new(0), lenses: Default::default(),
            };
            g.bind(pw, ph)?;
            Ok(g)
        }
    }
    fn bind(&mut self, pw: u32, ph: u32) -> Result<()> {
        unsafe {
            let dpi = 96. * self.scale;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: dpi, dpiY: dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default()
            };
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            self.dc.SetTarget(&bmp);
            self.dc.SetDpi(dpi, dpi);
        }
        (self.w, self.h) = (pw as f32 / self.scale, ph as f32 / self.scale);
        Ok(())
    }
    pub fn resize(&mut self, pw: u32, ph: u32, scale: f32) -> Result<()> {
        self.scale = scale;
        unsafe {
            self.dc.SetTarget(None);
            self.swap.ResizeBuffers(0, pw.max(8), ph.max(8), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.bind(pw.max(8), ph.max(8))
    }
    pub fn begin(&self, bg: C) {
        unsafe {
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.Clear(Some(&bg.d2d()));
        }
        if self.layouts.borrow().len() > 700 { self.layouts.borrow_mut().clear(); }
    }
    pub fn end(&self) -> Result<()> {
        unsafe {
            self.dc.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
            self.dcomp.Commit()
        }
    }

    /// Sets the mirror axis (left edge + right edge of what is turned around); returns the previous one.
    pub fn mirror(&self, sum: Option<f32>) -> Option<f32> { self.mirror.replace(sum) }
    pub fn mirrored(&self) -> bool { self.mirror.get().is_some() }
    /// Where a rectangle of the layout really is on screen.
    pub fn place(&self, a: R) -> R { match self.mirror.get() { Some(s) => r(s - a.x - a.w, a.y, a.w, a.h), None => a } }
    fn px(&self, x: f32) -> f32 { self.mirror.get().map_or(x, |s| s - x) }

    /// Everything drawn until `unfade` is seen through by `alpha`.
    pub fn fade(&self, alpha: f32) {
        let lp = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 }, opacity: alpha,
            maskTransform: windows_numerics::Matrix3x2::identity(), ..Default::default()
        };
        self.layers.set(self.layers.get() + 1);
        unsafe { self.dc.PushLayer(&lp, None) }
    }
    /// Everything drawn until `unfade` melts away downwards, from `from` to nothing at `to`.
    pub fn melt(&self, a: R, from: f32, to: f32) {
        let a = self.place(a);
        // An even slope shows where it starts and where it ends; this one sets off and lands softly.
        let stops: Vec<D2D1_GRADIENT_STOP> = (0..=8).map(|i| { let t = i as f32 / 8.; D2D1_GRADIENT_STOP { position: t, color: C(0xffffff, 1. - t * t * (3. - 2. * t)).d2d() } }).collect();
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: a.x, Y: from }, endPoint: Vector2 { X: a.x, Y: to } };
        let mut lp = D2D1_LAYER_PARAMETERS1 { contentBounds: a.d2d(), opacity: 1., maskTransform: Matrix3x2::identity(), ..Default::default() };
        self.layers.set(self.layers.get() + 1);
        unsafe {
            let rt: &ID2D1RenderTarget = &self.dc;
            let mask: Option<ID2D1Brush> = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).and_then(|s| self.dc.CreateLinearGradientBrush(&p, None, &s)).and_then(|b| b.cast()).ok();
            lp.opacityBrush = std::mem::ManuallyDrop::new(mask);
            self.dc.PushLayer(&lp, None);
            std::mem::ManuallyDrop::drop(&mut lp.opacityBrush);
        }
    }
    pub fn unfade(&self) { self.layers.set(self.layers.get() - 1); unsafe { self.dc.PopLayer() } }
    pub fn push_clip(&self, a: R) { let a = self.place(a); self.clips.borrow_mut().push(a); unsafe { self.dc.PushAxisAlignedClip(&a.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn pop_clip(&self) { self.clips.borrow_mut().pop(); unsafe { self.dc.PopAxisAlignedClip() } }
    pub fn zoom(&self, k: f32, a: R) {
        let (cx, cy) = (self.px(a.x + a.w / 2.), a.y + a.h / 2.);
        unsafe { self.dc.SetTransform(&Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: cx - cx * k, M32: cy - cy * k }) }
    }
    pub fn unzoom(&self) { unsafe { self.dc.SetTransform(&Matrix3x2::identity()) } }

    fn solid(&self, c: C) -> &ID2D1SolidColorBrush { unsafe { self.brush.SetColor(&c.d2d()) }; &self.brush }
    pub fn fill(&self, a: R, rad: f32, c: C) {
        let (b, a) = (self.solid(c), self.place(a));
        let rad = corner(rad, &a);
        unsafe {
            if rad <= 0. { self.dc.FillRectangle(&a.d2d(), b) }
            else { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, b) }
        }
    }
    pub fn stroke(&self, a: R, rad: f32, c: C, w: f32) {
        let a = self.place(a);
        let rad = corner(rad, &a);
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, self.solid(c), w, None) }
    }
    pub fn circle(&self, x: f32, y: f32, rad: f32, c: C) {
        unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: self.px(x), Y: y }, radiusX: rad, radiusY: rad }, self.solid(c)) }
    }
    /// Loading arc made of fading dots; `p` is the phase in turns.
    pub fn spinner(&self, x: f32, y: f32, rad: f32, p: f32) {
        for i in 0..10 {
            let a = (i as f32 / 10. + p) * std::f32::consts::TAU;
            self.circle(x + a.cos() * rad, y + a.sin() * rad, rad * 0.13, C(0xffffff, 0.08 + 0.092 * i as f32));
        }
    }
    /// Two-stop gradient; vertical unless `horiz`.
    pub fn grad(&self, a: R, from: C, to: C, horiz: bool) {
        let a = self.place(a);
        let (from, to) = if horiz && self.mirrored() { (to, from) } else { (from, to) };
        unsafe {
            let stops = [D2D1_GRADIENT_STOP { position: 0., color: from.d2d() }, D2D1_GRADIENT_STOP { position: 1., color: to.d2d() }];
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { X: a.x, Y: a.y },
                endPoint: if horiz { Vector2 { X: a.right(), Y: a.y } } else { Vector2 { X: a.x, Y: a.bottom() } },
            };
            let rt: &ID2D1RenderTarget = &self.dc;
            if let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                && let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &s) {
                self.dc.FillRectangle(&a.d2d(), &b);
            }
        }
    }

    /// Round light that fades out, inside `a`; the middle is a point of the screen when `real`.
    pub fn light(&self, a: R, rad: f32, at: (f32, f32), far: f32, c: C, real: bool) {
        let a = self.place(a);
        let rad = corner(rad, &a);
        let center = Vector2 { X: if real { at.0 } else { self.px(at.0) }, Y: at.1 };
        unsafe {
            let stops = [(0., 1.), (0.35, 0.55), (0.7, 0.16), (1., 0.)].map(|(position, k)| D2D1_GRADIENT_STOP { position, color: c.a(k).d2d() });
            let rt: &ID2D1RenderTarget = &self.dc;
            if let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                && let Ok(b) = self.dc.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center, gradientOriginOffset: Vector2 { X: 0., Y: 0. }, radiusX: far, radiusY: far }, None, &s) {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, &b);
            }
        }
    }
    pub fn upload(&self, px: &[u8], w: u32, h: u32) -> Option<Bmp> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96., dpiY: 96., ..Default::default()
            };
            let b = self.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &props).ok()?;
            let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
            Some(Bmp { brush: self.dc.CreateBitmapBrush(&b, Some(&bp), None).ok()?, w: w as f32, h: h as f32, light: 0., tint: 0 })
        }
    }
    /// Fills `a` with the image, cropped to cover. `top` keeps the upper part (faces) in frame.
    pub fn image(&self, b: &Bmp, a: R, rad: f32, alpha: f32, top: bool) {
        let a = self.place(a);
        let k = (a.w / b.w).max(a.h / b.h);
        let (ox, oy) = (a.x + (a.w - b.w * k) / 2., a.y + (a.h - b.h * k) * if top { 0.15 } else { 0.5 });
        self.blit(b, a, rad, alpha, k, ox, oy);
    }
    /// Draws `b` cropped to cover inside a true circle centered in `a` (unaffected by global corner roundness).
    pub fn image_circle(&self, b: &Bmp, a: R, alpha: f32, top: bool) {
        let a = self.place(a);
        let k = (a.w / b.w).max(a.h / b.h);
        let (ox, oy) = (a.x + (a.w - b.w * k) / 2., a.y + (a.h - b.h * k) * if top { 0.15 } else { 0.5 });
        unsafe {
            b.brush.SetTransform(&Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: ox, M32: oy });
            b.brush.SetOpacity(alpha);
            let el = D2D1_ELLIPSE {
                point: Vector2 { X: a.x + a.w / 2., Y: a.y + a.h / 2. },
                radiusX: a.w / 2.,
                radiusY: a.h / 2.,
            };
            self.dc.FillEllipse(&el, &b.brush);
        }
    }
    /// Whole image inside `a`, hugging its right edge.
    pub fn contain(&self, b: &Bmp, a: R, alpha: f32, center: bool) {
        let k = (a.w / b.w).min(a.h / b.h);
        let (w, h) = (b.w * k, b.h * k);
        let x = if center { a.x + (a.w - w) / 2. } else { a.right() - w };
        let y = if center { a.y + (a.h - h) / 2. } else { a.bottom() - h };
        let q = self.place(r(x, y, w, h));
        self.blit(b, q, 0., alpha, k, q.x, y);
    }
    fn blit(&self, b: &Bmp, a: R, rad: f32, alpha: f32, k: f32, ox: f32, oy: f32) {
        unsafe {
            b.brush.SetTransform(&Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: ox, M32: oy });
            b.brush.SetOpacity(alpha);
            let rad = corner(rad, &a);
            if rad <= 0. { self.dc.FillRectangle(&a.d2d(), &b.brush) }
            else { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, &b.brush) }
        }
    }

    pub fn set_straight(&self, on: bool) { if self.straight.replace(on) != on { self.layouts.borrow_mut().clear(); } }
    fn layout(&self, s: &str, width: f32, mut st: T) -> Option<(IDWriteTextLayout, f32, f32)> {
        let s = if st.own { crate::lang::tl(s) } else { s };
        if self.mirrored() { st.al = match st.al { Al::Right => Al::Left, Al::Left => Al::Right, c => c }; }
        let plain = crate::lang::en() && !st.brand && !is_arabic(s);
        let key = (s.to_string(), (st.size * 4.) as i32, st.w, st.al, (width * 2.) as i32, st.lines, st.wide, plain, st.mine);
        if let Some(l) = self.layouts.borrow().get(&key) { return Some(l.clone()); }
        // Everything but what the user is typing.
        let fixed = if st.own { crate::subs::tidy(s) } else { s.to_string() };
        let s = fixed.as_str();
        let made = unsafe {
            (|| -> Result<_> {
                let weight = match st.w { W::Medium => DWRITE_FONT_WEIGHT_MEDIUM, W::Bold => DWRITE_FONT_WEIGHT_BOLD, W::Black => DWRITE_FONT_WEIGHT_BLACK };
                let f = if let (true, Some((c, n))) = (st.mine, &self.own) {
                    self.dw.CreateTextFormat(n, c, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("ar"))?
                } else if plain {
                    let weight = match st.w { W::Medium => DWRITE_FONT_WEIGHT_NORMAL, W::Bold => DWRITE_FONT_WEIGHT_SEMI_BOLD, W::Black => DWRITE_FONT_WEIGHT_BOLD };
                    if let Some((c, n)) = &self.en_own {
                        self.dw.CreateTextFormat(n, c, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("en"))?
                    } else {
                        self.dw.CreateTextFormat(&self.latin, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("en"))?
                    }
                } else if let Some((c, n)) = &self.ar_own {
                    self.dw.CreateTextFormat(n, c, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("ar"))?
                } else { self.dw.CreateTextFormat(&self.family, &self.fonts, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("ar"))? };
                let rtl = is_arabic(s);
                if rtl { f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
                f.SetTextAlignment(match (st.al, rtl) {
                    (Al::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
                    (Al::Right, true) | (Al::Left, false) => DWRITE_TEXT_ALIGNMENT_LEADING,
                    _ => DWRITE_TEXT_ALIGNMENT_TRAILING,
                })?;
                f.SetWordWrapping(if st.lines == 1 { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_WRAP })?;
                let line = st.size * if st.wide { 1.5 } else { 1.62 };
                f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.72)?;
                let u: Vec<u16> = s.encode_utf16().collect();
                let l = self.dw.CreateTextLayout(&u, &f, width.max(1.), line * st.lines as f32 + 1.)?;
                l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &self.dw.CreateEllipsisTrimmingSign(&f)?)?;
                if st.wide && !plain && !(st.own && !st.brand && self.straight.get()) { l.SetTypography(&self.wide, DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 })?; }
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                Ok((l, m.width, m.height.min(line * st.lines as f32)))
            })().ok()?
        };
        self.layouts.borrow_mut().insert(key, made.clone());
        Some(made)
    }
    pub fn measure(&self, s: &str, width: f32, st: T) -> (f32, f32) {
        self.layout(s, width, st).map(|l| (l.1, l.2)).unwrap_or_default()
    }
    /// Draws inside `a`; returns the height used.
    pub fn text(&self, s: &str, a: R, st: T) -> f32 {
        if s.is_empty() { return 0. }
        let a = self.place(a);
        let Some((l, _, h)) = self.layout(s, a.w, st) else { return 0. };
        let y = if st.mid { a.y + (a.h - h) / 2. } else { a.y };
        let rt: &ID2D1RenderTarget = &self.dc;
        unsafe { rt.DrawTextLayout(Vector2 { X: a.x, Y: y }, &l, self.solid(st.c), D2D1_DRAW_TEXT_OPTIONS_CLIP) };
        h
    }

    pub fn icon(&self, svg: &'static str, cx: f32, cy: f32, size: f32, c: C, filled: bool) {
        // Arrows of the layout turn around with it.
        let svg = if !self.mirrored() { svg } else if svg == crate::icons::BACK { crate::icons::FORWARD } else if svg == crate::icons::FORWARD { crate::icons::BACK } else { svg };
        let cx = self.px(cx);
        let key = (svg.as_ptr() as usize, c.hex(), filled);
        let mut cache = self.icons.borrow_mut();
        let doc = match cache.get(&key) {
            Some(d) => d.clone(),
            None => {
                let hex = format!("#{:06x}", c.hex());
                let src = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"{}\" stroke=\"{hex}\" stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{svg}</svg>", if filled { &hex } else { "none" });
                let Some(d) = (unsafe { SHCreateMemStream(Some(src.as_bytes())) })
                    .and_then(|s| unsafe { self.dc.CreateSvgDocument(&s, D2D_SIZE_F { width: 24., height: 24. }) }.ok()) else { return };
                cache.insert(key, d.clone());
                d
            }
        };
        unsafe {
            let mut old = Matrix3x2::identity();
            self.dc.GetTransform(&mut old);
            let k = size / 24.;
            let m = Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: cx - size / 2., M32: cy - size / 2. };
            self.dc.SetTransform(&(m * old));
            if c.1 < 0.99 {
                let lp = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F { left: -1., top: -1., right: 25., bottom: 25. }, opacity: c.1,
                    maskTransform: Matrix3x2::identity(), ..Default::default()
                };
                self.dc.PushLayer(&lp, None);
                self.dc.DrawSvgDocument(&doc);
                self.dc.PopLayer();
            } else {
                self.dc.DrawSvgDocument(&doc);
            }
            self.dc.SetTransform(&old);
        }
    }
}
