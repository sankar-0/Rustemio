//! Touches of motion and light. Springs and short moves that show where a thing comes from, quicker out than in, and none
//! of it with "interface motion" off.
//! Ideas, not code, from https://animate-ui.com (gliding highlight, shine, toasts), https://liquidglass.onemorethink.dev
//! (the page that turns behind a wave) and https://bencho.dev (tabs like jelly, edge light, a shimmer while a picture loads).
use crate::{app::*, gfx::*, glass::Spring, icons};
use std::time::Instant;
use windows::{Win32::Graphics::{Direct2D::{Common::*, *}, Dxgi::Common::*}, core::*};
use windows_numerics::{Matrix3x2, Vector2};

pub type Turn = (Box<dyn FnOnce(&mut App)>, (f32, f32), Instant);
/// The page as it was, while the next one comes out from behind a ring of colour.
pub struct Sweep { old: ID2D1BitmapBrush1, at: Instant, from: (f32, f32) }
const TURN: f32 = 0.85;

fn blend(a: u32, b: u32, k: f32) -> u32 { [16, 8, 0].iter().fold(0, |o, s| { let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32); o | ((x + (y - x) * k).round() as u32) << s }) }
/// The wave from its back to its front: deep, vivid, light, pale. Silver unless the app has a colour of its own.
fn colours(acc: u32) -> [u32; 4] {
    let (hi, lo) = [16, 8, 0].iter().fold((0, 255), |(h, l), s| { let v = acc >> s & 255; (h.max(v), l.min(v)) });
    if hi - lo < 40 { [0x4b5568, 0x98a4bb, 0xdde3ee, 0xffffff] } else { [blend(acc, 0, 0.45), acc, blend(acc, 0xffffff, 0.45), blend(acc, 0xffffff, 0.82)] }
}
/// How far the ring has come, 0 to 1: it gathers, crosses, and leaves without slowing much.
fn way(t: f32) -> f32 { let t = t.clamp(0., 1.); t * t * (1.9 - 0.9 * t) }

impl Gfx {
    /// The picture drawn so far, as a brush. Only outside of clips and layers.
    fn snap(&self) -> Option<ID2D1BitmapBrush1> {
        unsafe {
            let dpi = 96. * self.scale;
            let size = self.dc.GetPixelSize();
            let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: dpi, dpiY: dpi, ..Default::default() };
            let b = self.dc.CreateBitmap(size, None, 0, &p).ok()?;
            let rt: &ID2D1RenderTarget = &self.dc;
            b.CopyFromRenderTarget(None, rt, None).ok()?;
            let p = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
            self.dc.CreateBitmapBrush(&b, Some(&p), None).ok()
        }
    }
    /// `old` everywhere further than `rad` from `p`, bent along the edge, and the wave itself.
    fn wave(&self, old: &ID2D1BitmapBrush1, p: (f32, f32), rad: f32, wide: f32, cols: [u32; 4], k: f32) -> Result<()> {
        const N: usize = 12;
        let c = Vector2 { X: p.0, Y: p.1 };
        unsafe {
            let f = self.dc.GetFactory()?;
            let disc = |x: f32| -> Result<ID2D1Geometry> { f.CreateEllipseGeometry(&D2D1_ELLIPSE { point: c, radiusX: x.max(0.01), radiusY: x.max(0.01) })?.cast() };
            let all: ID2D1Geometry = f.CreateRectangleGeometry(&D2D_RECT_F { left: 0., top: 0., right: self.w, bottom: self.h })?.cast()?;
            for i in 0..=N {
                // From the edge outwards the page is pushed ahead of the wave, less and less, until it lies still.
                let (a, u) = (rad + wide * i as f32 / N as f32, 1. - i as f32 / N as f32);
                let outer = if i == N { all.clone() } else { disc(rad + wide * (i + 1) as f32 / N as f32 + 0.6)? };
                let ring = f.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &[Some(outer), Some(disc(a)?)])?;
                let s = 1. + 0.16 * u * u * wide / (rad + wide);
                old.SetTransform(&Matrix3x2 { M11: s, M12: 0., M21: 0., M22: s, M31: p.0 * (1. - s), M32: p.1 * (1. - s) });
                self.dc.FillGeometry(&ring, old, None);
            }
            let end = rad + wide;
            let at = |d: f32| ((rad + d * wide) / end).clamp(0., 1.);
            let stop = |d: f32, c: u32, a: f32| D2D1_GRADIENT_STOP { position: at(d), color: raw(c).a(a * k).d2d() };
            let stops = [stop(-1.5, cols[0], 0.), stop(-0.8, cols[0], 0.3), stop(-0.25, cols[1], 0.62), stop(0., cols[2], 0.85), stop(0.13, cols[3], 0.36), stop(0.48, cols[3], 0.)];
            let rt: &ID2D1RenderTarget = &self.dc;
            let g = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let b = self.dc.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: c, gradientOriginOffset: Vector2 { X: 0., Y: 0. }, radiusX: end, radiusY: end }, None, &g)?;
            self.dc.FillRectangle(&D2D_RECT_F { left: 0., top: 0., right: self.w, bottom: self.h }, &b);
        }
        Ok(())
    }
    /// A slanted band of light across `a`; `at` is where it is, 0 before it and 1 past it.
    pub fn band(&self, a: R, rad: f32, at: f32, c: C) {
        let a = self.place(a);
        let rad = corner(rad, &a);
        let (w, lean) = (a.w.max(70.) * 0.34, a.h * 0.2);
        let x = a.x - w + (a.w + 2. * w) * at;
        unsafe {
            let stops = [(0., 0.), (0.5, 1.), (1., 0.)].map(|(position, k)| D2D1_GRADIENT_STOP { position, color: c.a(k).d2d() });
            let rt: &ID2D1RenderTarget = &self.dc;
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: x - w, Y: a.y + a.h / 2. - lean }, endPoint: Vector2 { X: x + w, Y: a.y + a.h / 2. + lean } };
            if let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) && let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &s) {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, &b);
            }
        }
    }
    /// The edge of `a` glows on the side of `at`, a point of the screen.
    pub fn edge_light(&self, a: R, rad: f32, at: (f32, f32), c: C, w: f32) {
        let a = self.place(a);
        let (rad, far) = (corner(rad, &a), a.w.min(a.h).max(60.) * 0.95);
        unsafe {
            let stops = [(0., 1.), (0.45, 0.5), (1., 0.)].map(|(position, k)| D2D1_GRADIENT_STOP { position, color: c.a(k).d2d() });
            let rt: &ID2D1RenderTarget = &self.dc;
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { X: at.0, Y: at.1 }, gradientOriginOffset: Vector2 { X: 0., Y: 0. }, radiusX: far, radiusY: far };
            if let Ok(s) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) && let Ok(b) = self.dc.CreateRadialGradientBrush(&p, None, &s) {
                self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: rad, radiusY: rad }, &b, w, None);
            }
        }
    }
}

impl App {
    /// Does `f`, and lets what it changes come out from behind a wave that starts at the pointer. For the few steps that
    /// change everything on the screen.
    pub fn turn_page(&mut self, f: impl FnOnce(&mut App) + 'static) {
        if !self.cfg.motion || !self.cfg.sweep || self.turn.is_some() { return f(self) }
        let at = if self.mouse.0 >= 0. { self.mouse } else { (self.g.w / 2., self.g.h / 2.) };
        self.turn = Some((Box::new(f), at, Instant::now()));
        self.dirty = true;
    }
    /// The last thing drawn in a frame: keeps the page that is about to go, or draws the wave over the new one.
    pub fn sweep_draw(&mut self) {
        if let Some((_, from, _)) = &self.turn { self.sweep = self.g.snap().map(|old| Sweep { old, at: Instant::now(), from: *from }); return }
        let Some(s) = &self.sweep else { return };
        let t = s.at.elapsed().as_secs_f32() / TURN;
        let far = [(0., 0.), (self.g.w, 0.), (0., self.g.h), (self.g.w, self.g.h)].iter().map(|c| (c.0 - s.from.0).hypot(c.1 - s.from.1)).fold(0., f32::max);
        let wide = (far * 0.2).clamp(110., 260.);
        let rad = (far + wide * 1.5) * way(t);
        if t >= 1. || self.g.wave(&s.old, s.from, rad, wide, colours(self.pal().acc), (t * 9.).min(1.)).is_err() { self.sweep = None; self.dirty = true; return }
        self.animating = true;
    }
    /// After the frame: the change itself. Also when no frame came, as in a window that is minimised.
    pub fn sweep_turn(&mut self, drawn: bool) {
        if !self.turn.as_ref().is_some_and(|t| drawn || t.2.elapsed().as_millis() > 120) { return }
        let (f, ..) = self.turn.take().unwrap();
        f(self);
        if let Some(s) = &mut self.sweep { s.at = Instant::now(); }
        self.dirty = true;
    }
    /// Goes after `goal` on a spring, starting at `from` the first time. `period` in seconds, `bounce` from 0 to 1.
    pub fn spring(&mut self, id: u64, from: f32, goal: f32, period: f32, bounce: f32) -> f32 {
        // Its speed is kept beside it.
        let fast = id ^ 0x5bd1_e995_7f4a_7c15;
        if !self.cfg.motion { self.anims.insert(id, goal); self.anims.insert(fast, 0.); return goal }
        let mut s = Spring { x: *self.anims.entry(id).or_insert(from), v: *self.anims.entry(fast).or_insert(0.) };
        if s.step(goal, period, bounce, self.dt.clamp(0.001, 0.04)) { self.animating = true; }
        self.anims.insert(id, s.x); self.anims.insert(fast, s.v);
        s.x
    }
    /// A highlight that glides after `to` and lands with a small wobble. `base` is what it lies on, so that scrolling moves both.
    pub fn glide(&mut self, id: &str, base: (f32, f32), to: R) -> R {
        let goal = [to.x - base.0 + to.w / 2., to.y - base.1 + to.h / 2., to.w, to.h];
        let keys: [u64; 8] = std::array::from_fn(|i| key(id, 110 + i));
        if !self.cfg.motion || !self.anims.contains_key(&keys[0]) {
            for i in 0..4 { self.anims.insert(keys[i], goal[i]); self.anims.insert(keys[i + 4], 0.); }
            return to;
        }
        let dt = self.dt.clamp(0.001, 0.04);
        // The size lags behind the place: that is the jelly.
        let how = [(0.34, 0.12), (0.34, 0.12), (0.46, 0.42), (0.4, 0.3)];
        let v: [f32; 4] = std::array::from_fn(|i| {
            let mut s = Spring { x: self.anims[&keys[i]], v: self.anims[&keys[i + 4]] };
            s.step(goal[i], how[i].0, how[i].1, dt);
            if (s.x - goal[i]).abs() < 0.15 && s.v.abs() < 3. { s = Spring { x: goal[i], v: 0. }; } else { self.animating = true; }
            self.anims.insert(keys[i], s.x); self.anims.insert(keys[i + 4], s.v);
            s.x
        });
        // Drawn out along the way while it is fast.
        let fast = (self.anims[&keys[4]].abs() / 5000.).min(0.22);
        let (w, h) = ((v[2] * (1. + fast)).max(1.), (v[3] * (1. - fast * 0.55)).max(1.));
        r(base.0 + v[0] - w / 2., base.1 + v[1] - h / 2., w, h)
    }
    /// Stands in for a picture that is on its way.
    pub fn shimmer(&mut self, a: R, rad: f32) {
        if !self.cfg.motion || !self.cfg.gleam { return }
        // One light for the whole row: each catches it a little after the one before.
        let p = (self.t0.elapsed().as_secs_f32() / 1.5 - self.g.place(a).x / 1700.).rem_euclid(1.35);
        if p < 1. { self.g.band(a, rad, p, C(0xffffff, 0.085)); }
        self.animating = true;
    }
    pub fn rim_light(&self, a: R, rad: f32, k: f32) { if self.cfg.gleam && k > 0.01 { self.g.edge_light(a, rad, self.mouse, C(0xffffff, 0.95 * k), 1.6); } }
    /// One light across a button when the pointer comes to it.
    pub fn shine(&mut self, a: R, rad: f32, id: u64, on: bool) {
        if !on { self.anims.remove(&id); return }
        if !self.cfg.motion || !self.cfg.gleam { return }
        let v = self.anims.entry(id).or_insert(0.);
        if *v < 1. { *v = (*v + self.dt / 0.75).min(1.); let p = *v; self.animating = true; self.g.band(a, rad, 1. - (1. - p).powi(2), raw(0xffffff).a(0.55)); }
    }
    /// What the app has to say, the newest in front and up to two before it peeking out behind.
    pub fn draw_toasts(&mut self) {
        let (w, h, n) = (self.g.w, self.g.h, self.toasts.len());
        for i in 0..n {
            let (s, at) = self.toasts[i].clone();
            let back = (n - 1 - i) as f32;
            let (age, still) = (at.elapsed().as_secs_f32(), !self.cfg.motion);
            // In on a spring, out in half the time.
            let inn = if still { 1. } else { let mut s = Spring { x: 0., v: 0. }; s.step(1., 0.42, 0.3, age.min(2.)); s.x };
            let out = if still { 1. } else { ((TOAST - age) / 0.16).clamp(0., 1.) };
            if !still && (age < 1. || age > TOAST - 0.2) { self.animating = true; }
            let back = self.anim(key("toast", at.duration_since(self.t0).as_millis() as usize), back);
            let k = (inn.min(1.) * out).clamp(0., 1.);
            let tw = self.g.measure(&s, 700., t(15.5, W::Bold, HI)).0;
            let bw = (tw + 78.) * (1. - 0.06 * back);
            let b = r((w - bw) / 2., h - self.pad() - 44. - 54. * inn - 10. * back + 10. * (1. - out), bw, 48.);
            let b = if self.pl.is_some() { r(b.x, b.y + self.pad() - self.osd_h() + 20., b.w, b.h) } else { b };
            self.g.fill(r(b.x, b.y + 5., b.w, b.h).grow(3.), 27., C(0x000000, 0.2 * k));
            self.g.fill(b, 24., C(0x1c1c20, 0.97 * k));
            self.g.stroke(b, 24., C(0xffffff, 0.2 * k), 1.);
            let front = k * (1. - back).clamp(0., 1.);
            if front < 0.02 { continue }
            self.g.circle(b.right() - 25., b.y + 24., 12., ACC.a(front));
            self.g.icon(icons::CHECK, b.right() - 25., b.y + 24., 14., ONA.a(front), false);
            self.g.text(&s, r(b.x + 20., b.y, b.w - 66., b.h), t(15.5, W::Bold, HI.a(front)).mid());
        }
    }
}
/// Seconds a message stays.
pub const TOAST: f32 = 4.;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_wave_goes_one_way() {
        let v: Vec<f32> = (0..=50).map(|i| way(i as f32 / 50.)).collect();
        assert!(v[0] == 0. && (v[50] - 1.).abs() < 1e-5 && v.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(colours(0xffffff)[3], 0xffffff);
        assert_eq!(colours(0x3b82f6)[1], 0x3b82f6);
        assert_eq!(blend(0, 0xffffff, 0.5), 0x808080);
    }
}
