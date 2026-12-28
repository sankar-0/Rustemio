//! Liquid glass: what lies under a panel is bent at its edges, split into colours a little and lit along the rim.
//! The recipe (displacement map, one pass a colour, brightness and saturation) is that of
//! https://github.com/nikdelvin/liquid-glass, MIT License, Copyright (c) 2025 Nikita Stadnik, redone with Direct2D.
//! The film is drawn by the video engine and not by us, so over it the same is done by a shader there.
use crate::{app::*, gfx::*};
use std::collections::HashMap;
use windows::{Win32::Graphics::{Direct2D::{Common::*, *}, Dxgi::Common::*}, core::*};
use windows_numerics::{Matrix3x2, Vector2};

/// Everything needed to draw one size of panel at one place.
struct Lens { copy: ID2D1Bitmap1, brush: ID2D1ImageBrush, _keep: Vec<ID2D1Effect> }
#[derive(Default)]
pub struct Lenses { of: HashMap<[i32; 8], Lens>, bad: bool }

/// How far in the bent edge reaches, and by how much a point there is moved, for a panel of this size; in its own units.
fn bend(w: f32, h: f32, k: f32) -> (f32, f32) { let s = w.min(h); ((s * 0.34).min(26. * k), (s * 0.4).min(46. * k)) }
/// Where each point of the panel looks: red is sideways, green up and down, the middle grey is straight ahead.
fn map(w: usize, h: usize, at: (f32, f32), size: (f32, f32), rad: f32, edge: f32) -> Vec<u8> {
    let mut px = vec![0; w * h * 4];
    let (hw, hh) = (size.0 / 2., size.1 / 2.);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - at.0 - hw, y as f32 + 0.5 - at.1 - hh);
            let (qx, qy) = (dx.abs() - hw + rad, dy.abs() - hh + rad);
            // Distance to the edge from inside, and the way towards the middle from there.
            let (out, nx, ny) = if qx > 0. && qy > 0. { let l = qx.hypot(qy); (l - rad, qx / l, qy / l) } else if qx > qy { (qx - rad, 1., 0.) } else { (qy - rad, 0., 1.) };
            let t = (1. + out / edge).clamp(0., 1.);
            let k = if out > 1. { 0. } else { 1. - (1. - t * t).max(0.).sqrt() };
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
            let copy = bitmap(None)?;
            let map = bitmap(Some(&map(size.0 as usize, size.1 as usize, at, a, rad, edge)))?;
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
            let mut parts = vec![];
            for c in 0..3 {
                let moved = make(&CLSID_D2D1DisplacementMap, &[&soft, &map], &[(0, float, floats(&[2. * far * (1.12 - 0.06 * c as f32)])), (1, pick, 0u32.to_le_bytes().into()), (2, pick, 1u32.to_le_bytes().into())])?;
                let mut m = [0.; 20];
                (m[c * 5], m[15]) = (1., 1.);
                parts.push(make(&CLSID_D2D1ColorMatrix, &[&moved], &[(0, D2D1_PROPERTY_TYPE_MATRIX_5X4, floats(&m))])?);
            }
            let whole = make(&CLSID_D2D1Composite, &[&parts[0], &parts[1], &parts[2]], &[(0, pick, (D2D1_COMPOSITE_MODE_PLUS.0 as u32).to_le_bytes().into())])?;
            let out = make(&CLSID_D2D1ColorMatrix, &[&whole], &[(0, D2D1_PROPERTY_TYPE_MATRIX_5X4, floats(&vivid(1.45, 1.12))), (2, D2D1_PROPERTY_TYPE_BOOL, 1u32.to_le_bytes().into())])?;
            let brush = self.dc.CreateImageBrush(&out, &D2D1_IMAGE_BRUSH_PROPERTIES { sourceRectangle: D2D_RECT_F { left: 0., top: 0., right: size.0 as f32, bottom: size.1 as f32 }, extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR }, None)?;
            Ok(Lens { copy, brush, _keep: keep })
        }
    }
    /// Draws the bent background of a panel. False when it cannot be done here.
    pub fn refract(&self, a: R, rad: f32, blur: f32) -> bool {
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
        if all.of.len() > 40 { all.of.clear(); }
        if !all.of.contains_key(&key) {
            match unsafe { self.lens(size, at, (q.w, q.h), rad * k, blur * k) } { Ok(x) => { all.of.insert(key, x); } Err(e) => { eprintln!("no glass: {e}"); all.bad = true; return false } }
        }
        let x = &all.of[&key];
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
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2d(), radiusX: rad * k, radiusY: rad * k }, &x.brush);
            self.dc.SetDpi(96. * k, 96. * k);
        }
        true
    }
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
        ring(&[stop(0., 0.16), stop(0.35, 0.03), stop(0.65, 0.02), stop(1., 0.1)], 2., 3.);
        ring(&[stop(0., 0.75), stop(0.3, 0.2), stop(0.62, 0.12), stop(1., 0.5)], 0.6, 1.1);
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
        } else if self.cfg.glass > 0 && self.g.refract(a, rad, if clear { 1.5 } else { 9. }) {
            self.g.fill(a, rad, C(plain.0, if clear { 0.4 } else { 0.5 }));
            return self.edge(a, rad);
        }
        self.g.fill(a, rad, plain);
        if self.cfg.look.rim { self.g.stroke(a, rad, C(0xffffff, 0.12), 1.); }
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
        let blur = if self.cfg.glass == 1 { 1.5 } else { 9. };
        let k = self.g.scale;
        let mut s = format!("ww={:.1},wh={:.1},soft={:.1},unit={k:.2}", self.g.w * k, self.g.h * k, blur * k);
        for i in 0..3 {
            let (a, rad) = over.get(i).copied().unwrap_or_default();
            s += &format!(",x{i}={:.1},y{i}={:.1},w{i}={:.1},h{i}={:.1},r{i}={:.1}", a.x * k, a.y * k, a.w * k, a.h * k, rad * k);
        }
        if over.is_empty() { s.clear(); }
        if s == self.over_sent { return }
        let Some(m) = &self.mpv else { return self.over_sent.clear() };
        if s.is_empty() { m.set("glsl-shaders", ""); } else {
            m.set("glsl-shader-opts", &s);
            if self.over_sent.is_empty() { m.set("glsl-shaders", &crate::env::DATA.join("glass.glsl").to_string_lossy()); }
        }
        self.over_sent = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_look_inwards() {
        let m = map(120, 60, (10., 10.), (100., 40.), 12., 12.);
        let at = |x: usize, y: usize| (m[(y * 120 + x) * 4 + 2], m[(y * 120 + x) * 4 + 1]);
        assert_eq!(at(60, 30), (128, 128));
        assert_eq!(at(2, 30), (128, 128));
        assert!(at(11, 30).0 > 180 && at(108, 30).0 < 75);
        assert!(at(60, 11).1 > 180 && at(60, 48).1 < 75);
    }
}
