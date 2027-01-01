use super::{blend::{area, drawing}, stage::rect};
use gpui::{BackdropEffect, Bounds, EffectBinding, EffectImage, EffectShader, Pixels, ScaledPixels, Window, px};
use std::{
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAX_CLIPS: usize = 4;

const NEAR: f32 = 1e-3;
const FAR: f32 = 1e5;
const SCALAR_NEARLY_ZERO: f32 = 1. / (1 << 12) as f32;

const SHADER: EffectShader = EffectShader { label: "turn", source: include_str!("turn.wgsl"), half_source: None };

static NEXT_TURNED_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_id() -> u64 {
    NEXT_TURNED_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    pub sx: f32,
    pub kx: f32,
    pub ky: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Flat {
    fn default() -> Self {
        Self::identity()
    }
}

impl Flat {
    pub fn identity() -> Self {
        Self { sx: 1., kx: 0., ky: 0., sy: 1., tx: 0., ty: 0. }
    }

    pub fn from_row(sx: f32, ky: f32, kx: f32, sy: f32, tx: f32, ty: f32) -> Self {
        Self { sx, kx, ky, sy, tx, ty }
    }

    pub fn from_scale(sx: f32, sy: f32) -> Self {
        Self::from_row(sx, 0., 0., sy, 0., 0.)
    }

    pub fn from_translate(tx: f32, ty: f32) -> Self {
        Self::from_row(1., 0., 0., 1., tx, ty)
    }

    pub fn is_finite(&self) -> bool {
        self.sx.is_finite() && self.ky.is_finite() && self.kx.is_finite() && self.sy.is_finite() && self.tx.is_finite() && self.ty.is_finite()
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::identity()
    }

    pub fn has_skew(&self) -> bool {
        self.kx != 0. || self.ky != 0.
    }

    #[must_use]
    pub fn pre_concat(&self, other: Self) -> Self {
        concat(*self, other)
    }

    #[must_use]
    pub fn post_concat(&self, other: Self) -> Self {
        concat(other, *self)
    }

    #[must_use]
    pub fn pre_scale(&self, sx: f32, sy: f32) -> Self {
        self.pre_concat(Self::from_scale(sx, sy))
    }

    #[must_use]
    pub fn post_scale(&self, sx: f32, sy: f32) -> Self {
        self.post_concat(Self::from_scale(sx, sy))
    }

    #[must_use]
    pub fn pre_translate(&self, tx: f32, ty: f32) -> Self {
        self.pre_concat(Self::from_translate(tx, ty))
    }

    pub fn invert(&self) -> Option<Self> {
        if self.is_identity() {
            return Some(*self);
        }
        if !self.has_skew() {
            let inv = if self.sx != 1. || self.sy != 1. {
                let (inv_x, inv_y) = (1. / self.sx, 1. / self.sy);
                Self::from_row(inv_x, 0., 0., inv_y, -self.tx * inv_x, -self.ty * inv_y)
            } else {
                Self::from_translate(-self.tx, -self.ty)
            };
            return inv.is_finite().then_some(inv);
        }
        let det = f64::from(self.sx) * f64::from(self.sy) - f64::from(self.kx) * f64::from(self.ky);
        let tolerance = SCALAR_NEARLY_ZERO * SCALAR_NEARLY_ZERO * SCALAR_NEARLY_ZERO;
        if !((det as f32).abs() > tolerance) {
            return None;
        }
        let inv_det = 1. / det;
        let dcross = |a: f32, b: f32, c: f32, d: f32| ((f64::from(a) * f64::from(b) - f64::from(c) * f64::from(d)) * inv_det) as f32;
        let inv = Self::from_row(
            (f64::from(self.sy) * inv_det) as f32,
            (-f64::from(self.ky) * inv_det) as f32,
            (-f64::from(self.kx) * inv_det) as f32,
            (f64::from(self.sx) * inv_det) as f32,
            dcross(self.kx, self.ty, self.sy, self.tx),
            dcross(self.ky, self.tx, self.sx, self.ty),
        );
        inv.is_finite().then_some(inv)
    }
}

fn concat(a: Flat, b: Flat) -> Flat {
    if a.is_identity() {
        b
    } else if b.is_identity() {
        a
    } else if !a.has_skew() && !b.has_skew() {
        Flat::from_row(a.sx * b.sx, 0., 0., a.sy * b.sy, a.sx * b.tx + a.tx, a.sy * b.ty + a.ty)
    } else {
        let mix = |x: f32, y: f32, z: f32, w: f32| (f64::from(x) * f64::from(y) + f64::from(z) * f64::from(w)) as f32;
        Flat::from_row(
            mix(a.sx, b.sx, a.kx, b.ky),
            mix(a.ky, b.sx, a.sy, b.ky),
            mix(a.sx, b.kx, a.kx, b.sy),
            mix(a.ky, b.kx, a.sy, b.sy),
            mix(a.sx, b.tx, a.kx, b.ty) + a.tx,
            mix(a.ky, b.tx, a.sy, b.ty) + a.ty,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Placement {
    pub flat: Flat,
    pub depth: [f32; 3],
}

impl Placement {
    pub fn is_flat(&self) -> bool {
        self.depth == [0., 0., 1.]
    }

    pub fn is_finite(&self) -> bool {
        self.flat.is_finite() && self.depth.iter().all(|v| v.is_finite())
    }

    pub fn apply(&self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let (t, [p, q, r]) = (self.flat, self.depth);
        let w = p * x + q * y + r;
        (w > NEAR).then(|| [(t.sx * x + t.kx * y + t.tx) / w, (t.ky * x + t.sy * y + t.ty) / w])
    }

    pub fn area(&self, [left, top, right, bottom]: [f32; 4]) -> Option<Bounds<Pixels>> {
        let corners = [self.apply([left, top])?, self.apply([right, top])?, self.apply([right, bottom])?, self.apply([left, bottom])?];
        let span = |axis: usize| corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), p| (low.min(p[axis]), high.max(p[axis])));
        let ((left, right), (top, bottom)) = (span(0), span(1));
        [left, top, right, bottom].iter().all(|edge| edge.abs() < FAR).then(|| rect(left, top, right - left, bottom - top))
    }

    pub fn moved(&self, x: f32, y: f32) -> Self {
        let (t, [p, q, r]) = (self.flat, self.depth);
        Self { flat: Flat::from_row(t.sx + x * p, t.ky + y * p, t.kx + x * q, t.sy + y * q, t.tx + x * r, t.ty + y * r), depth: self.depth }
    }

    pub fn then(&self, [a, b, c, d, x, y]: [f32; 6]) -> Self {
        let (t, [p, q, r]) = (self.flat, self.depth);
        let flat = Flat::from_row(
            a * t.sx + c * t.ky + x * p,
            b * t.sx + d * t.ky + y * p,
            a * t.kx + c * t.sy + x * q,
            b * t.kx + d * t.sy + y * q,
            a * t.tx + c * t.ty + x * r,
            b * t.tx + d * t.ty + y * r,
        );
        Self { flat, depth: self.depth }
    }

    pub fn bits(&self) -> [u32; 9] {
        let (t, [p, q, r]) = (self.flat, self.depth);
        [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty, p, q, r].map(f32::to_bits)
    }

    pub fn on_grid(&self, left: f32, top: f32, scale: f32) -> Self {
        let [p, q, r] = self.depth;
        Self { flat: self.flat.pre_translate(left, top).pre_scale(1. / scale, 1. / scale), depth: [p / scale, q / scale, p * left + q * top + r] }
    }

    pub fn back(&self, zoom: f32, [w, h]: [f32; 2]) -> Option<[[f32; 3]; 3]> {
        let (t, zoom) = (self.flat, f64::from(zoom));
        let [a, b, c, d, x, y] = [t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(|v| f64::from(v) * zoom);
        let [p, q, r] = self.depth.map(f64::from);
        let rows = [[d * r - q * y, q * x - c * r, c * y - d * x], [p * y - b * r, a * r - p * x, b * x - a * y], [b * q - p * d, p * c - a * q, a * d - b * c]];
        let whole = a * rows[0][0] + c * rows[1][0] + x * rows[2][0];
        let sides = [f64::from(w), f64::from(h), 1.];
        let back: [[f32; 3]; 3] = std::array::from_fn(|i| rows[i].map(|v| (v / (whole * sides[i])) as f32));
        back.as_flattened().iter().all(|v| v.is_finite()).then_some(back)
    }
}

#[derive(Clone)]
pub struct Turned {
    pub id: u64,
    pub place: Placement,
    pub reach: Bounds<Pixels>,
    pub picture: Rc<EffectImage>,
    pub clips: Vec<(Bounds<Pixels>, [f32; 4])>,
    pub opacity: f32,
}

impl PartialEq for Turned {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.place == other.place && self.clips == other.clips && self.opacity == other.opacity && Rc::ptr_eq(&self.picture, &other.picture)
    }
}

impl Turned {
    pub fn new(id: u64, place: Placement, picture: Rc<EffectImage>, clips: Vec<(Bounds<Pixels>, [f32; 4])>, opacity: f32, clip: Bounds<Pixels>) -> Self {
        let [w, h] = picture.texture.size.map(|side| side as f32);
        Self { id, place, reach: place.area([0., 0., w, h]).unwrap_or(clip), picture, clips, opacity }
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.reach
    }

    pub fn paint_at(&self, by: gpui::Point<Pixels>, window: &mut Window) {
        let scale = window.scale_factor();
        let place = self.place.moved(by.x.into(), by.y.into());
        let Some(area) = area((self.bounds() + by).dilate(px(1. / scale)), scale) else { return };
        let mut params = if place.is_flat() {
            let [w, h] = self.picture.texture.size.map(|side| side as f32);
            let Some(back) = place.flat.post_scale(scale, scale).invert().map(|t| t.post_scale(1. / w, 1. / h)) else { return };
            vec![back.sx, back.kx, back.tx, self.clips.len() as f32, back.ky, back.sy, back.ty, self.opacity, 0., 0., 0., 0.]
        } else {
            let Some([across, down, depth]) = place.back(scale, self.picture.texture.size.map(|side| side as f32)) else { return };
            [(across, self.clips.len() as f32), (down, self.opacity), (depth, 1.)].iter().flat_map(|([x, y, z], last)| [*x, *y, *z, *last]).collect()
        };
        for (clip, radii) in &self.clips {
            let clip = *clip + by;
            params.extend([clip.left(), clip.top(), clip.right(), clip.bottom()].map(|edge| f32::from(edge) * scale));
            params.extend(radii.map(|radius| radius * scale));
        }
        params.resize(12 + 8 * MAX_CLIPS, 0.);
        window.paint_backdrop_effect(Rc::new(effect(area, params, Rc::clone(&self.picture))));
    }
}

pub(super) fn effect(area: Bounds<ScaledPixels>, params: Vec<f32>, picture: Rc<EffectImage>) -> BackdropEffect {
    let bindings = vec![EffectBinding::Uniform(params.into()), EffectBinding::Image(picture), EffectBinding::LinearSampler];
    drawing(SHADER, "turn_vert", "turn_frag", area, bindings)
}

#[cfg(all(test, feature = "capture"))]
mod tests {
    use super::super::{
        blend::capture::{near, quad, shot},
        stage::{loom_clip_pop, loom_clip_push, soft::{loom_turn_begin, loom_turn_clip, loom_turn_depth, loom_turn_end}},
    };

    fn corner(turn: fn() -> bool) {
        quad(0., 0., 60., 0xffffffff);
        assert!(loom_turn_begin());
        loom_clip_push(10., 10., 20., 20.);
        quad(10., 10., 20., 0xff0000ff);
        quad(20., 10., 10., 0x0000ffff);
        loom_clip_pop();
        assert!(turn());
    }

    #[test]
    fn the_whole_picture_turns_and_mirrors_under_the_clip() {
        let quarter = shot("quarter", 60., || corner(|| loom_turn_end(0., 1., -1., 0., 60., 0., 1.)));
        for (x, y, color) in [(45., 25., 0x0000ff), (35., 25., 0xff0000), (45., 15., 0xff0000), (25., 25., 0xffffff), (55., 15., 0xffffff)] {
            near(&quarter, x, y, color, 1).unwrap();
        }
        let mirrored = shot("mirrored", 60., || corner(|| loom_turn_end(-1., 0., 0., 1., 60., 0., 1.)));
        for (x, y, color) in [(35., 15., 0x0000ff), (45., 15., 0xff0000), (35., 25., 0xff0000), (25., 15., 0xffffff)] {
            near(&mirrored, x, y, color, 1).unwrap();
        }
        let clipped = shot("clipped", 60., || {
            loom_clip_push(0., 0., 40., 60.);
            corner(|| loom_turn_end(-1., 0., 0., 1., 60., 0., 1.));
            loom_clip_pop();
        });
        near(&clipped, 35., 15., 0x0000ff, 1).unwrap();
        near(&clipped, 45., 15., 0xff0000, 100).unwrap_err();
    }

    #[test]
    fn a_rounded_clip_around_the_view_cuts_the_picture() {
        let round = || {
            quad(0., 0., 60., 0xffffffff);
            assert!(loom_turn_begin());
            loom_clip_push(0., 0., 60., 60.);
            quad(0., 0., 60., 0xff0000ff);
            loom_clip_pop();
            loom_turn_clip(0., 0., 60., 60., 20., 0., 30., 0.);
            assert!(loom_turn_end(0., 1., -1., 0., 60., 0., 1.));
        };
        let flat = shot("rounded", 60., round);
        for (x, y, color) in [(1., 1., 0xffffff), (59., 1., 0xff0000), (55., 55., 0xffffff), (1., 59., 0xff0000), (7., 7., 0xff0000), (45., 45., 0xff0000)] {
            near(&flat, x, y, color, 1).unwrap();
        }
        let nested = shot("nested", 60., || {
            quad(0., 0., 60., 0xffffffff);
            assert!(loom_turn_begin());
            assert!(loom_turn_begin());
            loom_clip_push(0., 0., 60., 60.);
            quad(0., 0., 60., 0xff0000ff);
            loom_clip_pop();
            loom_turn_clip(0., 0., 60., 60., 20., 0., 0., 0.);
            assert!(loom_turn_end(0., 1., -1., 0., 60., 0., 1.));
            assert!(loom_turn_end(-1., 0., 0., 1., 60., 0., 1.));
        });
        for (x, y, color) in [(59., 1., 0xffffff), (1., 1., 0xff0000), (59., 59., 0xff0000)] {
            near(&nested, x, y, color, 1).unwrap();
        }
    }

    fn trapezoid() -> bool {
        loom_turn_depth(0.02, 0., 1.);
        loom_turn_end(1., 0., 0., 1., 0., 0., 1.)
    }

    fn tilted(turn: fn() -> bool) {
        quad(0., 0., 60., 0xffffffff);
        assert!(loom_turn_begin());
        quad(0., 0., 50., 0xff0000ff);
        quad(25., 0., 25., 0x0000ffff);
        quad(25., 25., 25., 0x0000ffff);
        assert!(turn());
    }

    #[test]
    fn a_picture_with_depth_is_a_trapezoid() {
        let flat = shot("trapezoid", 60., || tilted(trapezoid));
        for (x, y, color) in [(4., 20., 0xff0000), (14., 10., 0xff0000), (20., 6., 0x0000ff), (20., 20., 0x0000ff), (24., 30., 0xffffff), (28., 10., 0xffffff), (4., 44., 0xff0000), (4., 50., 0xffffff)] {
            near(&flat, x, y, color, 1).unwrap();
        }
        let nested = shot("nested trapezoid", 60., || {
            quad(0., 0., 60., 0xffffffff);
            assert!(loom_turn_begin());
            tilted(trapezoid);
            assert!(loom_turn_end(-1., 0., 0., 1., 60., 0., 1.));
        });
        for (x, y) in (0..60).flat_map(|x| (0..60).map(move |y| (x, y))) {
            let color = flat.get_pixel(2 * x, 2 * y).0;
            near(&nested, 59.5 - x as f32, y as f32, u32::from_be_bytes([0, color[0], color[1], color[2]]), 3).unwrap();
        }
    }

    #[test]
    fn a_depth_without_a_picture_is_forgotten() {
        let straight = shot("straight", 60., || {
            loom_turn_depth(0.02, 0., 1.);
            assert!(!loom_turn_end(1., 0., 0., 1., 0., 0., 1.));
            corner(|| loom_turn_end(0.8, 0.6, -0.6, 0.8, 18., -10., 1.));
        });
        near(&straight, 33.2, 16.4, 0x0000ff, 1).unwrap();
    }

    #[test]
    fn what_is_behind_the_eye_is_not_drawn() {
        let wide = shot("wide", 60., || tilted(|| {
            loom_turn_depth(-0.04, 0., 1.);
            loom_turn_end(1., 0., 0., 1., 10., 0., 1.)
        }));
        for (x, color) in [(12., 0xff0000), (58., 0xff0000), (4., 0xffffff)] {
            near(&wide, x, 20., color, 1).unwrap();
        }
        let behind = shot("behind", 60., || tilted(|| {
            loom_turn_depth(-0.04, 0., 1.);
            loom_turn_end(1., 0., 0., 1., -60., -50., 1.)
        }));
        near(&behind, 20., 20., 0xffffff, 1).unwrap();
        let nested = shot("nested behind", 60., || {
            quad(0., 0., 60., 0xffffffff);
            assert!(loom_turn_begin());
            loom_clip_push(0., 0., 60., 60.);
            tilted(|| {
                loom_turn_depth(-0.04, 0., 1.);
                loom_turn_end(1., 0., 0., 1., -60., -50., 1.)
            });
            loom_clip_pop();
            assert!(loom_turn_end(-1., 0., 0., 1., 60., 0., 1.));
        });
        assert!(nested.pixels().all(|pixel| pixel.0 == [255; 4]));
    }

    #[test]
    fn a_nested_picture_follows_its_depth() {
        fn nested(depth: fn() -> bool) {
            quad(0., 0., 60., 0xffffffff);
            assert!(loom_turn_begin());
            tilted(depth);
            assert!(loom_turn_end(-1., 0., 0., 1., 60., 0., 1.));
        }
        let deep = shot("deep", 60., || nested(trapezoid));
        assert_eq!(deep, shot("deep again", 60., || nested(trapezoid)));
        let deeper = shot("deeper", 60., || nested(|| {
            loom_turn_depth(0.03, 0., 1.);
            loom_turn_end(1., 0., 0., 1., 0., 0., 1.)
        }));
        assert_ne!(deep, deeper);
    }

    #[test]
    fn a_slanted_edge_is_smooth() {
        let slanted = shot("slanted", 60., || corner(|| loom_turn_end(0.8, 0.6, -0.6, 0.8, 18., -10., 1.)));
        near(&slanted, 18., 15., 0xff0000, 1).unwrap();
        let mixed = slanted.pixels().filter(|p| p[0] == 255 && (20..235).contains(&p[1])).count();
        assert!(mixed > 20, "{mixed}");
    }
}

#[cfg(test)]
mod flat_tests {
    use super::Flat;

    #[test]
    fn flat_concat_and_invert_match_affine_algebra() {
        assert_eq!(Flat::identity(), Flat::from_row(1., 0., 0., 1., 0., 0.));
        assert!(Flat::identity().is_identity());
        assert!(!Flat::identity().has_skew());
        assert_eq!(Flat::from_row(1.2, 3.4, -5.6, -7.8, 1.2, 3.4).pre_scale(2., -4.), Flat::from_row(2.4, 6.8, 22.4, 31.2, 1.2, 3.4));
        assert_eq!(Flat::from_row(1.2, 3.4, -5.6, -7.8, 1.2, 3.4).post_scale(2., -4.), Flat::from_row(2.4, -13.6, -11.2, 31.2, 2.4, -13.6));
        assert_eq!(Flat::from_scale(2., 3.).pre_translate(5., 7.), Flat::from_row(2., 0., 0., 3., 10., 21.));
        assert_eq!(Flat::identity().invert(), Some(Flat::identity()));
        assert_eq!(Flat::from_translate(4., -9.).invert(), Some(Flat::from_translate(-4., 9.)));
        assert_eq!(Flat::from_row(2., 0., 0., 4., 6., -8.).invert(), Some(Flat::from_row(0.5, 0., 0., 0.25, -3., 2.)));
        let skewed = Flat::from_row(0.8, 0.6, -0.6, 0.8, 18., -10.);
        let back = skewed.invert().unwrap();
        let round = skewed.pre_concat(back);
        assert!((round.sx - 1.).abs() < 1e-6 && (round.sy - 1.).abs() < 1e-6 && round.kx.abs() < 1e-6 && round.ky.abs() < 1e-6 && round.tx.abs() < 1e-5 && round.ty.abs() < 1e-5);
        assert_eq!(Flat::from_scale(0., 1.).invert(), None);
        assert_eq!(Flat::from_row(1., 2., 2., 4., 0., 0.).invert(), None);
        assert_eq!(Flat::from_row(f32::NAN, 0., 0., 1., 0., 0.).invert(), None);
        assert!(!Flat::from_row(1., 0., 0., f32::INFINITY, 0., 0.).is_finite());
    }
}
