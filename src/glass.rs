//! Liquid glass: a pane with a rounded edge. Light is bent there the way real glass bends it, and the edge glows in the
//! colours that lie behind it. Drawn with Direct2D, by a displacement map.
//! The displacement map came from https://github.com/nikdelvin/liquid-glass, MIT License, Copyright (c) 2025 Nikita Stadnik.
//! The look follows https://github.com/mkj0kjay/vue-web-liquid-glass and https://kube.io/blog/liquid-glass-css-svg/; the code is our own.
//! The film is drawn by the video engine and not by us, so over it the same is done by a shader there.
use crate::{app::*, gfx::*};
use std::collections::HashMap;
use windows::{Win32::Graphics::{Direct2D::{Common::*, *}, Dxgi::Common::*}, core::*};
use windows_numerics::{Matrix3x2, Vector2};

// Menu motion ported from bilalgursen/liquid-glass (MIT).
// Copyright (c) 2026 Bilal Abdullah Gürşen. See assets/liquid-glass-LICENSE.txt.
#[derive(Default, Clone, Copy)]
pub struct Spring { pub x: f32, pub v: f32 }
impl Spring {
    pub fn step(&mut self, target: f32, period: f32, bounce: f32, dt: f32) -> bool {
        let omega = std::f32::consts::TAU / period;
        let zeta = 1. - bounce;
        let d = self.x - target;
        if zeta > 0.9995 {
            let b = self.v + omega * d;
            let e = (-omega * dt).exp();
            self.x = target + (d + b * dt) * e;
            self.v = (self.v - omega * b * dt) * e;
        } else {
            let wd = omega * (1. - zeta * zeta).sqrt();
            let b = (self.v + zeta * omega * d) / wd;
            let e = (-zeta * omega * dt).exp();
            let (sin, cos) = (wd * dt).sin_cos();
            let x = (d * cos + b * sin) * e;
            self.x = target + x;
            self.v = e * wd * (b * cos - d * sin) - zeta * omega * x;
        }
        let moving = (self.x - target).abs() >= 0.0005 || self.v.abs() >= 0.005;
        if !moving { self.x = target; self.v = 0.; }
        moving
    }
}

#[derive(Default)]
pub struct Popup {
    pub open: bool,
    pub from: R,
    to: R,
    /// Where the button of each menu of the player was drawn last, by number of the menu.
    pub spots: [R; 6],
    springs: [Spring; 5],
    started: Option<std::time::Instant>,
    sampled: Option<std::time::Instant>,
}
impl Popup {
    pub fn start(&mut self, from: R) {
        if !self.active() { self.springs = Default::default(); }
        self.from = from;
        self.open = true;
        let now = std::time::Instant::now();
        self.started = Some(now);
        self.sampled = Some(now);
    }
    /// A menu of the player comes out of its own button, also when it is opened by a key.
    pub fn start_at(&mut self, menu: crate::player::Menu, else_from: R) {
        let s = self.spots[menu as usize];
        self.start(if s.w > 0. { s } else { else_from });
    }
    pub fn active(&self) -> bool { self.open || self.springs.iter().any(|s| s.x.abs() > 0.0005 || s.v.abs() > 0.005) }
    fn advance(&mut self, frame_dt: f32, motion: bool) -> bool {
        let goal = self.open as u8 as f32;
        let now = std::time::Instant::now();
        let dt = self.sampled.replace(now).map_or(frame_dt, |last| now.duration_since(last).as_secs_f32()).min(0.25);
        let settled_open = self.open && self.started.is_some_and(|at| at.elapsed().as_millis() >= 220);
        let mut moving = false;
        for (s, (period, bounce)) in self.springs.iter_mut().zip([(0.94, 0.18), (0.43, 0.47), (0.33, 0.), (0.54, 0.28), (0.58, 0.2)]) {
            if motion && !settled_open { moving |= s.step(goal, if self.open { period * 0.30 } else { 0.20 }, if self.open { bounce } else { 0.1 }, dt); }
            else { *s = Spring { x: goal, v: 0. }; }
        }
        moving
    }
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl App {
    pub fn popup_at(&mut self, to: R) -> bool {
        self.popup.to = to;
        self.popup_surface()
    }
    pub fn popup_surface(&mut self) -> bool {
        let p = &mut self.popup;
        let moving = p.advance(self.dt, self.cfg.motion);
        let axis = |c0: f32, h0: f32, c1: f32, h1: f32, e: f32, s: f32| {
            let dh = h1 - h0;
            let w = ((c1 - c0).abs() / dh.abs().max(1.)).clamp(0., 1.);
            let q = e + (s - e) * w;
            ((h0 + dh * q).max(0.5), c0 + (c1 - c0) * e + w * (c1 - c0).signum() * dh * (e - q))
        };
        let (a, b) = (p.from, p.to);
        let (hx, cx) = axis(a.x + a.w / 2., a.w / 2., b.x + b.w / 2., b.w / 2., p.springs[3].x, p.springs[4].x);
        let (hy, cy) = axis(a.y + a.h / 2., a.h / 2., b.y + b.h / 2., b.h / 2., p.springs[1].x, p.springs[2].x);
        let far = p.springs[0].x.clamp(0., 1.);
        let rad = hx.min(hy) + (18. - hx.min(hy)) * smooth(0.55, 0.85, far);
        // Words come once the pane is large enough to hold them.
        let content = p.open && (!moving || far >= 0.8 && hx >= b.w * 0.47 && hy >= b.h * 0.47);
        self.animating |= moving;
        let pane = if moving { r(cx - hx, cy - hy, hx * 2., hy * 2.) } else { b };
        let on_film = self.pl.as_ref().is_some_and(|p| p.visible);
        // Glass from the first moment to the last; what it costs to make anew for every size is only its edge.
        if moving && self.cfg.glass > 0 && !on_film { self.sheet(pane, rad.max(1.), C(0x25252a, 0.96)); }
        else if moving {
            // On its way back it melts into the button instead of vanishing there.
            let k = if self.popup.open { 1. } else { smooth(0., 0.3, far) };
            // Over the film it is as clear from the first moment as it is at rest. The film under it is bent by the video
            // engine, which shows that with its next picture; the pane does not wait for it.
            if self.cfg.glass > 0 && on_film && self.glass_film() {
                let q = self.g.place(pane);
                if k > 0.5 && self.over.len() < 3 { self.over.push((q, corner(rad, &q))); }
                self.g.fill(pane, rad.max(1.), C(0x25252a, if self.cfg.glass == 1 { 0.56 } else { 0.64 } * k));
                if self.cfg.look.rim { self.g.rim(pane, rad.max(1.), k); }
            } else {
                self.g.fill(pane, rad.max(1.), C(0x25252a, 0.94 * k)); self.g.stroke(pane, rad.max(1.), C(0xffffff, 0.24 * k), 1.);
            }
        }
        else if self.popup.open { self.sheet(b, 18., C(0x25252a, 0.96)); }
        content
    }
}

/// Everything needed to draw one size of panel at one place.
struct Lens { copy: ID2D1Bitmap1, brush: ID2D1ImageBrush, glow: ID2D1ImageBrush, used: u32, _keep: Vec<ID2D1Effect> }
#[derive(Default)]
pub struct Lenses { of: HashMap<[i32; 8], Lens>, bad: bool, turn: u32,
    /// The one drawn last: its glow goes on top of whatever tint follows.
    last: Option<([i32; 8], (f32, f32))> }

/// How far in the rounded edge reaches, and by how much a point at its very rim is moved, for a panel of this size; in its own units.
fn bend(w: f32, h: f32, k: f32) -> (f32, f32) { let s = w.min(h); ((s * 0.46).min(30. * k), (s * 0.62).min(58. * k)) }
/// How far light is thrown aside at `x` of the way in from the rim, 1 at the rim itself. The edge rises like a rounded square,
/// 1 - (1 - x)^4 to the fourth root, and the pane is some six times as thick as that. After Snell, for glass of 1.4.
fn throw(x: f32) -> f32 {
    let at = |x: f32| {
        let u = (1. - x).clamp(0., 1.);
        let v = (1. - u.powi(4)).max(1e-5);
        let steep = (u.powi(3) * v.powf(-0.75)).atan();
        (steep - (steep.sin() / 1.4).asin()).tan() * (6. + v.powf(0.25))
    };
    (at(x) / at(0.)).clamp(0., 1.)
}
/// Light along the rim, from the upper left and again from the lower right: a line of `wide`, brightest in its middle.
fn shine(w: usize, h: usize, at: (f32, f32), size: (f32, f32), rad: f32, wide: f32) -> Vec<u8> {
    let mut px = vec![0; w * h * 4];
    let (hw, hh) = (size.0 / 2., size.1 / 2.);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - at.0 - hw, y as f32 + 0.5 - at.1 - hh);
            if deep(dx, dy, hw, hh, rad.max(2. * wide)) { continue }
            let (out, nx, ny) = rim_at(dx, dy, hw, hh, rad);
            let d = -out / wide;
            if !(-0.6..2.).contains(&d) { continue }
            let c = (nx * dx.signum() * 0.5 + ny * dy.signum() * 0.866).abs() * (1. - (1. - d.max(0.)).powi(2)).max(0.).sqrt().max(if d < 0.7 { 0.55 } else { 0. });
            // Two sides glow and two stay dim, but none goes dark.
            let v = ((0.16 + 0.84 * c * c) * (1. - (1. - d.max(0.)).powi(2)).max(0.).sqrt() * 255.) as u8;
            px[(y * w + x) * 4..][..4].copy_from_slice(&[v; 4]);
        }
    }
    px
}
/// Too far inside for the edge to matter, which is most of a large pane.
fn deep(dx: f32, dy: f32, hw: f32, hh: f32, edge: f32) -> bool { hw - dx.abs() > edge && hh - dy.abs() > edge }
/// Distance to the edge, below zero inside, and the way out from there, for a point seen from the middle.
fn rim_at(dx: f32, dy: f32, hw: f32, hh: f32, rad: f32) -> (f32, f32, f32) {
    let (qx, qy) = (dx.abs() - hw + rad, dy.abs() - hh + rad);
    if qx > 0. && qy > 0. { let l = qx.hypot(qy).max(1e-3); (l - rad, qx / l, qy / l) } else if qx > qy { (qx - rad, 1., 0.) } else { (qy - rad, 0., 1.) }
}
/// Where each point of the panel looks: red is sideways, green up and down, the middle grey is straight ahead.
fn map(w: usize, h: usize, at: (f32, f32), size: (f32, f32), rad: f32, edge: f32) -> Vec<u8> {
    let table: Vec<f32> = (0..256).map(|i| throw(i as f32 / 255.)).collect();
    let mut px = [128, 128, 128, 255].repeat(w * h);
    let (hw, hh) = (size.0 / 2., size.1 / 2.);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - at.0 - hw, y as f32 + 0.5 - at.1 - hh);
            if deep(dx, dy, hw, hh, rad.max(edge)) { continue }
            let (out, nx, ny) = rim_at(dx, dy, hw, hh, rad);
            let k = if out > 1. || -out >= edge { 0. } else { table[((-out / edge).max(0.) * 255.) as usize] };
            let c = |d: f32, n: f32| (127.5 - 127.5 * k * n * d.signum()).round() as u8;
            px[(y * w + x) * 4..][..4].copy_from_slice(&[128, c(dy, ny), c(dx, nx), 255]);
        }
    }
    px
}
/// Colours made livelier and brighter.
fn vivid(sat: f32, light: f32) -> [f32; 20] {
    let l = [0.2126, 0.7152, 0.0722];
    let mut m = [0.; 20];
    for i in 0..3 { for o in 0..3 { m[i * 4 + o] = light * (l[i] * (1. - sat) + if i == o { sat } else { 0. }); } }
    m[15] = 1.;
    m
}
fn floats(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() }

impl Gfx {
    unsafe fn lens(&self, size: (u32, u32), at: (f32, f32), a: (f32, f32), rad: f32, blur: f32) -> Result<Lens> {
        unsafe {
            let bitmap = |px: Option<&[u8]>| {
                let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., ..Default::default() };
                self.dc.CreateBitmap(D2D_SIZE_U { width: size.0, height: size.1 }, px.map(|p| p.as_ptr() as _), size.0 * 4, &props)
            };
            let (edge, far) = bend(a.0, a.1, self.scale);
            // A clear drop runs over writing, which has to stay readable.
            let (edge, far) = if blur < 0.5 * self.scale { (edge * 0.6, far * 0.42) } else { (edge, far) };
            let copy = bitmap(None)?;
            // Both are worked out side by side: a growing pane needs them anew for every frame.
            let (w, h, scale) = (size.0 as usize, size.1 as usize, self.scale);
            let (bent, lit) = std::thread::scope(|s| { let lit = s.spawn(move || shine(w, h, at, a, rad, 1.15 * scale)); (map(w, h, at, a, rad, edge), lit.join().unwrap_or_default()) });
            if lit.len() < w * h * 4 { return Err(windows::Win32::Foundation::E_FAIL.into()) }
            let map = bitmap(Some(&bent))?;
            let mut keep = vec![];
            let mut make = |id: &GUID, inputs: &[&ID2D1Image], values: &[(u32, D2D1_PROPERTY_TYPE, Vec<u8>)]| -> Result<ID2D1Image> {
                let e = self.dc.CreateEffect(id)?;
                if inputs.len() > 2 { e.SetInputCount(inputs.len() as u32)?; }
                for (i, x) in inputs.iter().enumerate() { e.SetInput(i as u32, *x, false); }
                for (i, ty, v) in values { e.SetValue(*i, *ty, v)?; }
                let out = e.GetOutput()?;
                keep.push(e);
                Ok(out)
            };
            let (float, pick) = (D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_ENUM);
            let (raw, map): (ID2D1Image, ID2D1Image) = (copy.cast()?, map.cast()?);
            let soft = make(&CLSID_D2D1GaussianBlur, &[&raw], &[(0, float, floats(&[blur])), (2, pick, 1u32.to_le_bytes().into())])?;
            let moved = make(&CLSID_D2D1DisplacementMap, &[&soft, &map], &[(0, float, floats(&[2. * far])), (1, pick, 0u32.to_le_bytes().into()), (2, pick, 1u32.to_le_bytes().into())])?;
            let matrix = |m: [f32; 20]| vec![(0, D2D1_PROPERTY_TYPE_MATRIX_5X4, floats(&m)), (2, D2D1_PROPERTY_TYPE_BOOL, 1u32.to_le_bytes().into())];
            let out = make(&CLSID_D2D1ColorMatrix, &[&moved], &matrix(vivid(1.25, 1.06)))?;
            // The rim: the same picture with its colours driven far up, kept only where the light falls.
            let mut hot = vivid(5., 1.5);
            for o in 0..3 { hot[16 + o] = 0.34; }
            let hot = make(&CLSID_D2D1ColorMatrix, &[&moved], &matrix(hot))?;
            let light: ID2D1Image = bitmap(Some(&lit))?.cast()?;
            let glow = make(&CLSID_D2D1Composite, &[&light, &hot], &[(0, pick, (D2D1_COMPOSITE_MODE_SOURCE_IN.0 as u32).to_le_bytes().into())])?;
            let brush = |i: &ID2D1Image| self.dc.CreateImageBrush(i, &D2D1_IMAGE_BRUSH_PROPERTIES { sourceRectangle: D2D_RECT_F { left: 0., top: 0., right: size.0 as f32, bottom: size.1 as f32 }, extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR }, None);
            let (brush, glow) = (brush(&out)?, brush(&glow)?);
            Ok(Lens { copy, brush, glow, used: 0, _keep: keep })
        }
    }
    /// Draws the bent background of a panel. False when it cannot be done here.
    pub fn refract(&self, a: R, rad: f32, blur: f32) -> bool { self.refract_as(a, rad, blur, false) }
    /// `alone`: over the film there is nothing below but the film, so what was drawn here is replaced and not covered.
    pub fn refract_as(&self, a: R, rad: f32, blur: f32, alone: bool) -> bool {
        if self.lenses.borrow().bad || self.layers.get() > 0 { return false }
        let a = self.place(a);
        let rad = corner(rad, &a);
        let k = self.scale;
        let q = r(a.x * k, a.y * k, a.w * k, a.h * k);
        let (tw, th) = ((self.w * k).round(), (self.h * k).round());
        let m = (blur * k * 3.).ceil() + 2.;
        let (l, t, rt, b) = ((q.x - m).floor().max(0.), (q.y - m).floor().max(0.), (q.right() + m).ceil().min(tw), (q.bottom() + m).ceil().min(th));
        if rt - l < 8. || b - t < 8. || q.w < 8. || q.h < 8. { return false }
        let (size, at) = (((rt - l) as u32, (b - t) as u32), (q.x - l, q.y - t));
        let key = [size.0 as i32, size.1 as i32, (at.0 * 4.) as i32, (at.1 * 4.) as i32, (q.w * 4.) as i32, (q.h * 4.) as i32, (rad * k * 4.) as i32, (blur * 10.) as i32];
        let mut all = self.lenses.borrow_mut();
        // A pane that moves makes a new one at every step; those nobody asked for lately go.
        all.turn += 1;
        let turn = all.turn;
        if all.of.len() > 48 { all.of.retain(|_, x| turn - x.used < 40); }
        all.last = None;
        if !all.of.contains_key(&key) {
            match unsafe { self.lens(size, at, (q.w, q.h), rad * k, blur * k) } { Ok(x) => { all.of.insert(key, x); } Err(e) => { eprintln!("no glass: {e}"); all.bad = true; return false } }
        }
        all.last = Some((key, (l, t)));
        let x = all.of.get_mut(&key).unwrap();
        x.used = turn;
        // The picture so far can only be copied while nothing is clipped.
        let clips = self.clips.borrow();
        unsafe {
            for _ in clips.iter() { self.dc.PopAxisAlignedClip(); }
            let rt: &ID2D1RenderTarget = &self.dc;
            let got = x.copy.CopyFromRenderTarget(None, rt, Some(&D2D_RECT_U { left: l as u32, top: t as u32, right: l as u32 + size.0, bottom: t as u32 + size.1 }));
            for c in clips.iter() { self.dc.PushAxisAlignedClip(&c.d2d(), D2D1_ANTIALIAS_MODE_ALIASED); }
            if let Err(e) = got { eprintln!("no glass: {e}"); return false }
            x.brush.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: l, M32: t });
            self.dc.SetDpi(96., 96.);
            if alone { self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY); }
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: rad * k, radiusY: rad * k }, &x.brush);
            if alone { self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER); }
            self.dc.SetDpi(96. * k, 96. * k);
        }
        true
    }
    /// The glowing rim of the pane drawn last.
    pub fn glow(&self, a: R, rad: f32, k: f32) {
        let all = self.lenses.borrow();
        let Some((x, (l, t))) = all.last.and_then(|(key, at)| Some((all.of.get(&key)?, at))) else { return self.rim(a, rad, k) };
        let a = self.place(a);
        let (rad, s) = (corner(rad, &a) * self.scale, self.scale);
        let q = r(a.x * s, a.y * s, a.w * s, a.h * s);
        unsafe {
            x.glow.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: l, M32: t });
            x.glow.SetOpacity(k);
            self.dc.SetDpi(96., 96.);
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: rad, radiusY: rad }, &x.glow);
            self.dc.SetDpi(96. * s, 96. * s);
        }
    }
    /// Soft shadow around a panel.
    pub fn shade(&self, a: R, rad: f32) { for i in 0..7 { let d = 1. + i as f32 * 2.2; let q = a.grow(d); self.fill(r(q.x, q.y + 4., q.w, q.h), if rad > 0. { rad + d } else { 0. }, C(0x000000, 0.03)); } }
    /// Light along the edge: strongest at the upper left, and again where it leaves at the lower right.
    pub fn rim(&self, a: R, rad: f32, k: f32) {
        let a = self.place(a);
        let rad = corner(rad, &a);
        let stop = |position: f32, o: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1., g: 1., b: 1., a: o * k } };
        let ring = |stops: &[D2D1_GRADIENT_STOP], d: f32, w: f32| unsafe {
            let rt: &ID2D1RenderTarget = &self.dc;
            let q = a.grow(-d);
            // Along the diagonal of a square of the panel's height, so that wide panels are lit at their corners too.
            let s = q.w.min(q.h * 3.);
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: q.x + (q.w - s) / 2., Y: q.y }, endPoint: Vector2 { X: q.right() - (q.w - s) / 2., Y: q.bottom() } };
            if let Ok(c) = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) && let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &c) {
                self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: (rad - d).max(0.), radiusY: (rad - d).max(0.) }, &b, w, None);
            }
        };
        ring(&[stop(0., 0.8), stop(0.32, 0.2), stop(0.68, 0.2), stop(1., 0.7)], 0.6, 1.1);
    }
}

/// The same bending for the film, done by the video engine; up to three panels at once.
const SHADER: &str = include_str!("../assets/glass.glsl");

impl App {
    /// Background of a panel: glass, or `plain` where glass is off.
    pub fn sheet(&mut self, a: R, rad: f32, plain: C) {
        let clear = self.cfg.glass == 1;
        if self.cfg.glass > 0 && self.pl.as_ref().is_some_and(|p| p.visible) {
            if self.glass_film() {
                let q = self.g.place(a);
                if self.over.len() < 3 { self.over.push((q, corner(rad, &q))); }
                self.g.fill(a, rad, C(plain.0, if clear { 0.56 } else { 0.64 }));
                return self.edge(a, rad);
            }
        } else if self.cfg.glass > 0 {
            if self.cfg.look.rim { self.g.shade(a, rad); }
            if self.g.refract(a, rad, if clear { 1.6 } else { 9. }) {
                self.g.fill(a, rad, C(plain.0, if clear { 0.46 } else { 0.54 }));
                if self.cfg.look.rim { self.g.glow(a, rad, 1.); }
                return
            }
        }
        self.g.fill(a, rad, plain);
        if self.cfg.look.rim { self.g.stroke(a, rad, C(0xffffff, 0.12), 1.); }
    }
    /// Where a drop of glass that runs after `to` is now: its middle, how far it is drawn out, and how alive it is.
    pub fn drop_at(&mut self, id: &str, to: f32) -> (f32, f32, f32) {
        let (p, s, l) = (key(id, 90), key(id, 91), key(id, 92));
        if !self.cfg.motion || !self.anims.contains_key(&p) { self.anims.insert(p, to); self.anims.insert(s, 0.); self.anims.insert(l, 0.); return (to, 0., 0.) }
        let dt = self.dt.clamp(0.001, 0.05);
        let near = |v: f32, to: f32, k: f32| v + (to - v) * (1. - (-dt * k).exp());
        let at = self.anims[&p];
        let now = near(at, to, 12.);
        let fast = (now - at).abs() / dt;
        let draw = near(self.anims[&s], (fast / 2400.).min(0.34), 13.);
        let live = near(self.anims[&l], ((to - now).abs() > 4.) as u8 as f32, if (to - now).abs() > 4. { 26. } else { 9. });
        let rest = (to - now).abs() < 0.3 && draw < 0.004 && live < 0.01;
        let v = if rest { (to, 0., 0.) } else { self.animating = true; (now, draw, live) };
        self.anims.insert(p, v.0); self.anims.insert(s, v.1); self.anims.insert(l, v.2);
        v
    }
    /// The drop itself around `a`, its place at rest. On the move it swells, is drawn out along its way and shows what it runs over.
    pub fn drop(&mut self, a: R, down: bool, (_, draw, live): (f32, f32, f32)) {
        let (long, across) = ((1. + 0.16 * live) * (1. + draw), (1. + 0.12 * live) / (1. + draw * 0.55));
        let (w, h) = if down { (a.w * across, a.h * long) } else { (a.w * long, a.h * across) };
        // Whole steps, so that the same pane can be used again.
        let (w, h) = ((w / 2.).round() * 2., (h / 2.).round() * 2.);
        let q = r(a.x + (a.w - w) / 2., a.y + (a.h - h) / 2., w, h);
        let rad = if down { 18. } else { h / 2. };
        if self.cfg.glass > 0 && self.g.refract(q, rad, 0.4) {
            self.g.fill(q, rad, C(0xffffff, 0.13 - 0.09 * live));
            if self.cfg.look.rim { self.g.glow(q, rad, 0.75 + 0.25 * live); }
        } else { self.g.fill(q, rad, C(0xffffff, 0.16)); }
    }
    /// A knob of `w` by `h` around a point of the screen: white and small at rest; held, it swells into clear glass and bends
    /// what it lies on. `k` goes from the one to the other.
    pub fn knob(&mut self, x: f32, y: f32, w: f32, h: f32, k: f32) {
        let f = 0.62 + 0.38 * k;
        let (w, h) = ((w * f / 2.).round() * 2., (h * f / 2.).round() * 2.);
        let q = r(x - w / 2., y - h / 2., w, h);
        let film = self.pl.as_ref().is_some_and(|p| p.visible);
        for i in 0..3 { let d = i as f32 * 1.6; self.g.fill(r(q.x - d, q.y - d + 1.5, w + 2. * d, h + 2. * d), h / 2. + d, C(0x000000, 0.07)); }
        if k > 0.02 && self.cfg.glass > 0 && self.g.refract_as(q, h / 2., 0.45, film) {
            self.g.fill(q, h / 2., C(0xffffff, 1. - 0.9 * k));
            self.g.glow(q, h / 2., k);
        } else { self.g.fill(q, h / 2., C(0xffffff, 1. - 0.45 * k)); }
    }
    /// How far the knob of the slider at `a` is on its way from rest to being held.
    pub fn grip(&mut self, id: &str, a: R) -> f32 {
        let q = self.g.place(a);
        let on = self.held().is_some_and(|d| (d.x - q.x).abs() < 1.5 && (d.w - q.w).abs() < 1.5 && (d.y - q.y).abs() < 16.);
        self.anim(key(id, 95), on as u8 as f32)
    }
    /// A switch. Its knob turns to glass while it is pressed or on its way, and is then larger than the switch itself.
    pub fn switch(&mut self, id: &str, b: R, on: bool, hot: R) {
        let k = self.anim(key(id, 7), on as u8 as f32);
        self.g.fill(b, b.h / 2., C(0x94949f, 0.42 * (1. - k)));
        self.g.fill(b, b.h / 2., raw(0x3bbf4e).a(k * 0.95));
        // On is to the right, whichever way the page is read.
        let (near, far) = (b.x + b.h * 0.76, b.right() - b.h * 0.76);
        let d = self.drop_at(id, if on != self.g.mirrored() { far } else { near });
        let press = self.pressed(hot);
        let press = self.anim(key(id, 8), press as u8 as f32);
        let live = d.2.max(press);
        self.knob(d.0, b.y + b.h / 2., b.h * 2.05 * (1. + d.1 * 0.5), b.h * 1.36, live);
    }
    fn edge(&self, a: R, rad: f32) { if self.cfg.look.rim { self.g.rim(a, rad, 1.); } }
    /// The video engine can do it; asked once.
    fn glass_film(&mut self) -> bool {
        if let Some(b) = self.film_glass { return b }
        let Some(m) = &self.mpv else { return false };
        let ok = m.ask("current-vo").as_deref() == Some("gpu-next") && std::fs::write(crate::env::DATA.join("glass.glsl"), SHADER).is_ok();
        self.film_glass = Some(ok);
        ok
    }
    /// Tells the video engine where the panels over the film are; without any, the shader is taken out again.
    pub fn glass_sync(&mut self) {
        let over = std::mem::take(&mut self.over);
        let blur = if self.cfg.glass == 1 { 1.6 } else { 9. };
        let k = self.g.scale;
        let mut s = format!("ww={:.1},wh={:.1},soft={:.1},unit={k:.2}", self.g.w * k, self.g.h * k, blur * k);
        for i in 0..3 {
            let (a, rad) = over.get(i).copied().unwrap_or_default();
            s += &format!(",x{i}={:.1},y{i}={:.1},w{i}={:.1},h{i}={:.1},r{i}={:.1}", a.x * k, a.y * k, a.w * k, a.h * k, rad * k);
        }
        if over.is_empty() { s.clear(); }
        // Made ready while the film runs, so that the first menu does not have to wait for it.
        let early = s.is_empty() && !self.glass_loaded && self.cfg.glass > 0 && self.pl.as_ref().is_some_and(|p| p.visible && p.time > 0.5) && self.glass_film();
        if s == self.over_sent && !early { return }
        // The engine answers once for every picture of the film: what comes quicker only piles up in front of it.
        if self.over_at.elapsed().as_millis() < 30 { self.animating = true; return }
        let Some(m) = &self.mpv else { return self.over_sent.clear() };
        self.over_at = std::time::Instant::now();
        if s.is_empty() {
            m.cmd(&["set", "glsl-shader-opts", "w0=0,h0=0,w1=0,h1=0,w2=0,h2=0"]);
        } else { m.cmd(&["set", "glsl-shader-opts", &s]); }
        if !self.glass_loaded && (early || !s.is_empty()) {
            let path = crate::env::DATA.join("glass.glsl");
            m.cmd(&["set", "glsl-shaders", &path.to_string_lossy()]);
            self.glass_loaded = true;
        }
        self.over_sent = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_finishes_after_elapsed_time_even_if_frames_are_late() {
        let mut popup = Popup::default();
        popup.start(r(20., 20., 44., 44.));
        popup.started = Some(std::time::Instant::now() - std::time::Duration::from_millis(230));
        assert!(!popup.advance(0.001, true));
        assert!(popup.springs.iter().all(|s| s.x == 1. && s.v == 0.));
        popup.open = false;
        assert!(popup.advance(0.016, true));
    }
    #[test]
    fn menu_spring_reverses_and_settles_without_resetting() {
        let mut s = Spring::default();
        for _ in 0..10 { s.step(1., 0.43 * 0.45, 0.47, 1. / 120.); }
        assert!(s.x > 0.);
        for _ in 0..240 { s.step(0., 0.25, 0.1, 1. / 120.); }
        assert_eq!(s.x, 0.);
        assert_eq!(s.v, 0.);
    }
    #[test]
    fn a_pane_is_quick_to_make() {
        let t = std::time::Instant::now();
        for i in 0..20 { let (w, h) = (400. + i as f32, 410.); map(440, 450, (20., 20.), (w, h), 23., 38.); shine(440, 450, (20., 20.), (w, h), 23., 1.4); }
        println!("one pane in {:.2} ms", t.elapsed().as_secs_f32() * 50.);
    }
    #[test]
    fn edges_look_inwards() {
        let m = map(120, 60, (10., 10.), (100., 40.), 12., 12.);
        let at = |x: usize, y: usize| (m[(y * 120 + x) * 4 + 2], m[(y * 120 + x) * 4 + 1]);
        assert_eq!(at(60, 30), (128, 128));
        assert_eq!(at(2, 30), (128, 128));
        assert!(at(10, 30).0 > 150 && at(109, 30).0 < 106);
        assert!(at(60, 10).1 > 150 && at(60, 49).1 < 106);
        // Bent most at the rim, less and less inwards, and not at all where the pane is flat.
        let v: Vec<f32> = (0..=20).map(|i| throw(i as f32 / 20.)).collect();
        assert!(v[0] == 1. && v[20] < 0.001 && v.windows(2).all(|w| w[0] >= w[1]));
    }
}
