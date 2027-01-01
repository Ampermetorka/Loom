use super::{
    backdrop::{MAX_SIGMA, step},
    blend::{Blend, MIX},
    stage::GPUI_TOLERANCE,
};
use gpui::{
    BackdropEffect, Bounds, EffectBinding, EffectBlend, EffectContents, EffectEntryPoints, EffectFormat, EffectImage,
    EffectShader, EffectStep, EffectTarget, EffectTexture, Pixels, ScaledPixels, Window,
};
use std::{cell::RefCell, rc::Rc};

static SHADER: EffectShader = EffectShader {
    label: "group",
    source: include_str!("group.wgsl"),
    half_source: None,
};
const SOFTEN: EffectShader = EffectShader {
    label: "soften",
    source: include_str!("soften.wgsl"),
    half_source: None,
};
const SIDE_STEP: u32 = 64;
const IDLE_FRAMES: u8 = 60;
const MOST_ROOM: u64 = 2;
pub const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    Keep { clears: bool },
    Mask,
    Over(f32),
    Cross(f32),
    Erase,
    Outside,
    Mix(Blend, f32),
    Blur(f32),
}

impl Group {
    pub fn finish(kind: u32, opacity: f32) -> Option<Self> {
        [Self::Mask, Self::Over(opacity), Self::Erase, Self::Outside].get(kind as usize).copied()
    }

    pub fn reads(self) -> usize {
        match self {
            Self::Keep { .. } => 0,
            Self::Mask | Self::Cross(_) => 2,
            Self::Over(_) | Self::Erase | Self::Outside | Self::Mix(..) | Self::Blur(_) => 1,
        }
    }

    fn fragment(self) -> &'static str {
        match self {
            Self::Keep { .. } => "keep_frag",
            Self::Mask => "mask_frag",
            Self::Over(_) => "over_frag",
            Self::Cross(_) => "cross_frag",
            Self::Erase => "erase_frag",
            Self::Outside => "outside_frag",
            Self::Mix(..) => "mix_frag",
            Self::Blur(_) => "soften_frag",
        }
    }
}

pub fn prepare(mut prepare: impl FnMut(EffectShader, EffectEntryPoints)) {
    for fragment in ["page_frag", "panel_frag", "clear_frag", "mask_frag", "round_frag", "round_below_frag", "fade_frag", "fade_below_frag", "over_frag", "cross_frag", "erase_frag", "outside_frag"] {
        prepare(SHADER, EffectEntryPoints::Draw { vertex: "group_vert", fragment });
    }
    prepare(SHADER, EffectEntryPoints::Draw { vertex: "keep_vert", fragment: "keep_frag" });
    prepare(TRANSFORM, EffectEntryPoints::Draw { vertex: "transform_vert", fragment: "transform_frag" });
    prepare(MIX, EffectEntryPoints::Draw { vertex: "blend_vert", fragment: "mix_frag" });
}

struct Spare {
    image: Rc<EffectImage>,
    idle: u8,
}

#[derive(Default)]
pub struct Kept {
    stack: Vec<(Rc<EffectImage>, bool)>,
    ground: Option<Bounds<ScaledPixels>>,
    drawn: Vec<Rc<EffectImage>>,
    spares: Vec<Spare>,
}

thread_local! {
    static STARTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static KEPT: RefCell<Kept> = RefCell::default();
}

impl Kept {
    fn take(&mut self, size: [u32; 2]) -> Rc<EffectImage> {
        let area = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
        let room = |spare: &Spare| {
            let held = spare.image.texture.size;
            (held[0] >= size[0] && held[1] >= size[1] && area(held) <= MOST_ROOM * area(size)).then(|| area(held))
        };
        let found = self.spares.iter().enumerate().filter_map(|(at, spare)| Some((room(spare)?, at))).min();
        if let Some((_, at)) = found {
            let spare = self.spares.remove(at);
            return self.lend(spare.image);
        }
        let texture = EffectTexture { size, format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
        self.lend(Rc::new(EffectImage { texture, contents: EffectContents::Kept }))
    }

    fn lend(&mut self, image: Rc<EffectImage>) -> Rc<EffectImage> {
        self.drawn.push(Rc::clone(&image));
        image
    }

    fn begin_frame(&mut self) {
        let drawn = std::mem::take(&mut self.drawn);
        self.begin_steps(drawn);
    }

    fn begin_steps(&mut self, free: Vec<Rc<EffectImage>>) {
        self.stack.clear();
        self.ground = None;
        self.spares.retain_mut(|spare| {
            spare.idle = spare.idle.saturating_add(1);
            spare.idle < IDLE_FRAMES
        });
        self.free(free);
    }

    fn free(&mut self, images: Vec<Rc<EffectImage>>) {
        self.spares.splice(..0, images.into_iter().map(|image| Spare { image, idle: 1 }));
    }
}

pub fn swap(other: &mut Kept) {
    KEPT.with_borrow_mut(|kept| std::mem::swap(kept, other));
}

pub fn begin_frame() {
    KEPT.with_borrow_mut(Kept::begin_frame);
}

pub fn begin_opaque(ground: Bounds<Pixels>, scale: f32) {
    let near = |v: Pixels| ScaledPixels::from((f32::from(v) * scale - GPUI_TOLERANCE).ceil());
    let far = |v: Pixels| ScaledPixels::from((f32::from(v) * scale + GPUI_TOLERANCE).floor());
    let ground = Bounds::from_corners(
        gpui::point(near(ground.left()), near(ground.top())),
        gpui::point(far(ground.right()), far(ground.bottom())),
    );
    KEPT.with_borrow_mut(|kept| kept.ground = Some(ground));
}

pub type Held = Rc<RefCell<Vec<Rc<EffectImage>>>>;

pub fn begin_steps(gone: impl Iterator<Item = Held>) {
    let free = gone.flat_map(|held| held.take()).collect();
    KEPT.with_borrow_mut(|kept| {
        let drawn = std::mem::take(&mut kept.drawn);
        kept.begin_steps(free);
        kept.free(drawn);
    });
}

pub fn hold(held: &Held, paint: impl FnOnce()) {
    let outer = KEPT.with_borrow_mut(|kept| {
        kept.free(held.take());
        std::mem::take(&mut kept.drawn)
    });
    paint();
    held.replace(KEPT.with_borrow_mut(|kept| std::mem::replace(&mut kept.drawn, outer)));
}

pub fn reset() {
    STARTING.set(false);
    KEPT.with_borrow_mut(|kept| *kept = Kept::default());
}

pub fn area(bounds: Bounds<Pixels>, scale: f32) -> Option<Bounds<ScaledPixels>> {
    let near = |v: Pixels| ScaledPixels::from((f32::from(v) * scale + GPUI_TOLERANCE).floor());
    let far = |v: Pixels| ScaledPixels::from((f32::from(v) * scale - GPUI_TOLERANCE).ceil());
    let area = Bounds::from_corners(
        gpui::point(near(bounds.left()), near(bounds.top())),
        gpui::point(far(bounds.right()), far(bounds.bottom())),
    );
    (!bounds.is_empty() && !area.is_empty()).then_some(area)
}

fn draw((shader, vertex): (EffectShader, &'static str), fragment: &'static str, bindings: Vec<EffectBinding>, target: EffectTarget, area: Option<Bounds<ScaledPixels>>) -> EffectStep {
    EffectStep::Draw {
        shader,
        vertex,
        fragment,
        bindings,
        target,
        blend: EffectBlend::Replace,
        vertices: 0..3,
        area,
    }
}

pub fn full([w, h]: [u32; 2]) -> Bounds<ScaledPixels> {
    Bounds::new(Default::default(), gpui::size(ScaledPixels::from(w as f32), ScaledPixels::from(h as f32)))
}

fn clear(area: Bounds<ScaledPixels>) -> EffectStep {
    draw((SHADER, "group_vert"), "clear_frag", Vec::new(), EffectTarget::Frame, Some(area))
}

pub fn round(clip: Bounds<Pixels>, bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window) {
    let scale = window.scale_factor();
    let Some(quad) = area(bounds, scale) else { return };
    let Some(area) = (if bounds == clip { Some(quad) } else { area(clip, scale) }) else { return };
    let [x, y, w, h, left, top] = [area.origin.x, area.origin.y, quad.size.width, quad.size.height, quad.origin.x, quad.origin.y].map(ScaledPixels::as_f32);
    let metal = cfg!(target_os = "macos") as u8 as f32;
    let params = Rc::from([x, y, w, h, f32::from(radius) * scale, metal, left, top]);
    composite(area, ["round_frag", "round_below_frag"], params, window);
}

pub fn fade(clip: Bounds<Pixels>, bounds: Bounds<Pixels>, stops: &[(f32, gpui::Hsla)], window: &mut Window) {
    let scale = window.scale_factor();
    let Some(quad) = area(bounds, scale) else { return };
    let Some(area) = area(clip, scale) else { return };
    let mut values = [0.; 8 + 32 * 4];
    let metal = cfg!(target_os = "macos") as u8 as f32;
    values[..4].copy_from_slice(&[area.origin.x.as_f32(), area.origin.y.as_f32(), quad.size.width.as_f32(), (stops.len() - 1) as f32]);
    values[4..8].copy_from_slice(&[quad.top().as_f32(), quad.bottom().as_f32(), metal, 0.]);
    for (stop, &(at, color)) in values[8..].chunks_exact_mut(4).zip(stops) {
        stop[0] = at;
        stop[1] = color.a;
    }
    composite(area, ["fade_frag", "fade_below_frag"], Rc::from(values), window);
}

fn composite(area: Bounds<ScaledPixels>, [mixes, covers]: [&'static str; 2], params: Rc<[f32]>, window: &mut Window) {
    let Some((below, is_opaque)) = KEPT.with_borrow_mut(|kept| {
        let (below, _) = kept.stack.pop()?;
        let is_opaque = kept.ground.is_some_and(|ground| area.is_contained_within(&ground));
        Some((below, is_opaque && kept.stack.iter().all(|(_, clears)| !clears)))
    }) else { return };
    let (fragment, bindings) = if is_opaque {
        (covers, vec![EffectBinding::Image(below), EffectBinding::Uniform(params)])
    } else {
        (mixes, vec![EffectBinding::Frame, EffectBinding::Uniform(params), EffectBinding::Image(below)])
    };
    let mut step = draw((SHADER, "group_vert"), fragment, bindings, EffectTarget::Frame, Some(area));
    if is_opaque && let EffectStep::Draw { blend, .. } = &mut step {
        *blend = EffectBlend::SourceOver;
    }
    window.paint_backdrop_effect(Rc::new(BackdropEffect { bounds: area, textures: Vec::new(), steps: vec![step] }));
}

pub fn erase(size: [u32; 2], window: &mut Window) {
    let bounds = full(size);
    window.paint_backdrop_effect(Rc::new(BackdropEffect { bounds, textures: Vec::new(), steps: vec![clear(bounds)] }));
}

pub fn capture(image: Rc<EffectImage>, bounds: Bounds<ScaledPixels>, window: &mut Window) {
    let size = image.texture.size.map(|v| v as f32);
    window.paint_backdrop_effect(Rc::new(capture_effect(image, bounds, size, true)));
}

fn capture_effect(image: Rc<EffectImage>, bounds: Bounds<ScaledPixels>, [w, h]: [f32; 2], clears: bool) -> BackdropEffect {
    let [width, height] = image.texture.size;
    let params = Rc::from([bounds.left().as_f32(), bounds.top().as_f32(), w, h, width as f32, height as f32, 0., 0.]);
    let copy = EffectStep::Draw {
        shader: SHADER, vertex: "keep_vert", fragment: "keep_frag",
        bindings: vec![EffectBinding::Frame, EffectBinding::Uniform(params), EffectBinding::Image(image)],
        target: EffectTarget::Kept, blend: EffectBlend::Replace, vertices: 0..4, area: None,
    };
    let steps = if clears { vec![copy, clear(bounds)] } else { vec![copy] };
    BackdropEffect { bounds, textures: Vec::new(), steps }
}

pub fn behind_glass(base: &Rc<EffectImage>, glass: &BackdropEffect,
    foreground: Option<(&Rc<EffectImage>, ([f32; 2], f32, Bounds<ScaledPixels>))>, window: &mut Window) -> bool {
    let mut steps = glass.steps.clone();
    let Some(first) = steps.iter().position(|s| s.target() == EffectTarget::Frame) else { return false };
    for step in &mut steps[..=first] {
        if !step.reads_frame() { continue; }
        let (EffectStep::Compute { bindings, .. } | EffectStep::Draw { bindings, .. }) = step else { return false };
        for binding in bindings {
            if matches!(binding, EffectBinding::Frame | EffectBinding::FramePixel) {
                *binding = EffectBinding::Image(base.clone());
            }
        }
    }
    let bounds = full(base.texture.size);
    let page = page_effect(base.clone(), [0., 0.], 1., bounds, true);
    steps.splice(first..first, page.steps);
    if let Some((image, (by, opacity, clip))) = foreground && !clip.is_empty() && opacity > 0. {
        steps.extend(page_effect(image.clone(), by, opacity, clip, false).steps);
    }
    window.paint_backdrop_effect(Rc::new(BackdropEffect { bounds, textures: glass.textures.clone(), steps }));
    true
}

pub fn page_effect(image: Rc<EffectImage>, [x, y]: [f32; 2], opacity: f32, bounds: Bounds<ScaledPixels>, opaque: bool) -> BackdropEffect {
    let params = vec![x, y, 0., 0., opacity, 0., 0., 0.];
    let pass = EffectStep::Draw {
        shader: SHADER, vertex: "group_vert", fragment: "page_frag",
        bindings: vec![EffectBinding::Image(image), EffectBinding::Uniform(params.into())],
        target: EffectTarget::Frame, blend: if opaque { EffectBlend::Replace } else { EffectBlend::SourceOver }, vertices: 0..3, area: Some(bounds),
    };
    BackdropEffect { bounds, textures: Vec::new(), steps: vec![pass] }
}

pub fn panel(base: &Rc<EffectImage>, image: &Rc<EffectImage>, [x, y]: [f32; 2], opacity: f32, dim: f32, clip: Bounds<ScaledPixels>, window: &mut Window) {
    window.paint_backdrop_effect(Rc::new(panel_effect(base, image, [x, y], opacity, dim, clip)));
}

fn panel_effect(base: &Rc<EffectImage>, image: &Rc<EffectImage>, [x, y]: [f32; 2], opacity: f32, dim: f32, clip: Bounds<ScaledPixels>) -> BackdropEffect {
    let bounds = full(base.texture.size);
    let params = vec![clip.left().as_f32(), clip.top().as_f32(), clip.right().as_f32(), clip.bottom().as_f32(), x, y, opacity, 1. - dim];
    let bindings = vec![EffectBinding::Image(base.clone()), EffectBinding::Uniform(params.into()), EffectBinding::Image(image.clone())];
    let pass = draw((SHADER, "group_vert"), "panel_frag", bindings, EffectTarget::Frame, Some(bounds));
    BackdropEffect { bounds, textures: Vec::new(), steps: vec![pass] }
}

pub fn prepare_pages(window: &Window, cx: &gpui::App) -> bool {
    let mut building = false;
    for sample in &page_samples() {
        building |= matches!(window.prepare_backdrop_effect(sample, cx), gpui::EffectState::Building);
    }
    STARTING.set(building);
    building
}

pub fn preparing(window: &Window, cx: &gpui::App) -> bool {
    STARTING.get() && prepare_pages(window, cx)
}

fn page_samples() -> [BackdropEffect; 5] {
    let texture = EffectTexture { size: [1, 1], format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
    let image = Rc::new(EffectImage { texture, contents: EffectContents::Kept });
    let bounds = full(texture.size);
    [
        capture_effect(image.clone(), bounds, [1., 1.], true),
        page_effect(image.clone(), [0., 0.], 1., bounds, false),
        panel_effect(&image, &image, [0., 0.], 1., 0., bounds),
        page_effect(image.clone(), [0., 0.], 1., bounds, true),
        Transform { zoom: [1.; 2], ..Default::default() }.effect(&image, bounds, [0., 0.], 1., bounds).unwrap(),
    ]
}

const TRANSFORM: EffectShader = EffectShader {
    label: "transform",
    source: include_str!("transform.wgsl"),
    half_source: None,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Transform {
    pub zoom: [f32; 2],
    pub rect: [f32; 4],
    pub radius: f32,
}

impl Transform {
    pub fn active(self) -> bool { self.zoom != [1.; 2] || self.rect[2] > 0. }

    pub fn effect(self, image: &Rc<EffectImage>, area: Bounds<ScaledPixels>, [x,y]: [f32; 2], opacity: f32, clip: Bounds<ScaledPixels>) -> Option<BackdropEffect> {
        let [zx, zy] = self.zoom;
        if !self.zoom.into_iter().all(|v| v.is_finite() && v > 0.) { return None; }
        let at = |v: ScaledPixels, k, offset| ScaledPixels::from(v.as_f32() * k + offset);
        let start = gpui::point(at(area.left(), zx, x), at(area.top(), zy, y));
        let end = gpui::point(at(area.right(), zx, x), at(area.bottom(), zy, y));
        let bounds = Bounds::from_corners(start, end).intersect(&clip);
        if bounds.is_empty() { return None; }
        let [left, top, width, height] = self.rect;
        let params = vec![start.x.as_f32(), start.y.as_f32(), zx, zy, left * zx + x, top * zy + y,
            width * zx, height * zy, self.radius * zx.min(zy), opacity, 0., 0.];
        let pass = EffectStep::Draw {
            shader: TRANSFORM, vertex: "transform_vert", fragment: "transform_frag",
            bindings: vec![EffectBinding::Image(image.clone()), EffectBinding::Uniform(params.into()), EffectBinding::LinearSampler],
            target: EffectTarget::Frame, blend: EffectBlend::SourceOver, vertices: 0..3, area: Some(bounds),
        };
        Some(BackdropEffect { bounds, textures: Vec::new(), steps: vec![pass] })
    }
}

fn soften(sigma: f32, area: Bounds<ScaledPixels>, kept: Rc<EffectImage>) -> (Vec<EffectTexture>, Vec<EffectStep>) {
    let sigma = sigma.clamp(0.01, MAX_SIGMA);
    let step = step(sigma);
    let [x, y, w, h] = [area.origin.x, area.origin.y, area.size.width, area.size.height].map(ScaledPixels::as_f32);
    let pass = |fragment, source, along: [f32; 2], more: Vec<EffectBinding>, index: Option<usize>| {
        let params = vec![x, y, w, h, sigma, step, along[0], along[1]];
        let bindings = [source, EffectBinding::Uniform(params.into())].into_iter().chain(more).collect();
        let target = index.map_or(EffectTarget::Frame, |index| EffectTarget::Texture { index, mip: 0 });
        draw((SOFTEN, "soften_vert"), fragment, bindings, target, index.is_none().then_some(area))
    };
    let last = vec![EffectBinding::LinearSampler, EffectBinding::Image(kept)];
    if step == 1. {
        let texture = EffectTexture { size: [w, h].map(|side| side as u32), format: EffectFormat::Rgba8Unorm, mip_levels: 1 };
        let steps = vec![
            pass("soften_across", EffectBinding::Frame, [0., 0.], Vec::new(), Some(0)),
            pass("soften_down", EffectBinding::Texture(0), [0., 0.], last, None),
        ];
        return (vec![texture], steps);
    }
    let size = [w, h].map(|side| (side / step).ceil() as u32 + 2);
    let texture = EffectTexture { size, format: EffectFormat::Rgba16Float, mip_levels: 1 };
    let steps = vec![
        pass("soften_shrink", EffectBinding::Frame, [0., 0.], vec![EffectBinding::LinearSampler], Some(0)),
        pass("soften_blur", EffectBinding::Texture(0), [1., 0.], Vec::new(), Some(1)),
        pass("soften_blur", EffectBinding::Texture(1), [0., 1.], Vec::new(), Some(0)),
        pass("soften_frag", EffectBinding::Texture(0), [0., 0.], last, None),
    ];
    (vec![texture; 2], steps)
}

impl Group {
    pub fn paint(self, bounds: Bounds<Pixels>, window: &mut Window) {
        let scale = window.scale_factor();
        let Some(area) = area(bounds, scale) else { return };
        if let Self::Keep { clears } = self {
            let [w, h] = [area.size.width, area.size.height].map(ScaledPixels::as_f32);
            let image = KEPT.with_borrow_mut(|kept| {
                let image = kept.take([w, h].map(|side| (side as u32).max(1).next_multiple_of(SIDE_STEP)));
                kept.stack.push((Rc::clone(&image), clears));
                image
            });
            window.paint_backdrop_effect(Rc::new(capture_effect(image, area, [w, h], clears)));
            return;
        }
        if let Some(effect) = KEPT.with_borrow_mut(|kept| self.effect(kept, area, scale)) {
            window.paint_backdrop_effect(Rc::new(effect));
        }
    }

    fn effect(self, kept: &mut Kept, area: Bounds<ScaledPixels>, scale: f32) -> Option<BackdropEffect> {
        if let Self::Blur(sigma) = self {
            let (below, _) = kept.stack.pop()?;
            let (textures, steps) = soften(sigma * scale, area, below);
            return Some(BackdropEffect { bounds: area, textures, steps });
        }
        let count = self.reads();
        let first = kept.stack.len().checked_sub(count)?;
        let (shader, vertex, params): (_, _, Rc<[f32]>) = match self {
            Self::Mix(blend, opacity) => (MIX, "blend_vert", blend.over(area.map(|v| v.as_f32()), opacity).into()),
            _ => {
                let [x, y, w, h] = [area.origin.x, area.origin.y, area.size.width, area.size.height].map(ScaledPixels::as_f32);
                let opacity = match self { Self::Over(value) | Self::Cross(value) => value, _ => 1. };
                (SHADER, "group_vert", Rc::from([x, y, w, h, opacity, 0., 0., 0.]))
            }
        };
        let mut bindings = Vec::with_capacity(2 + count);
        bindings.push(EffectBinding::Frame);
        bindings.push(EffectBinding::Uniform(params));
        bindings.extend(kept.stack.drain(first..).map(|(image, _)| EffectBinding::Image(image)));
        let step = draw((shader, vertex), self.fragment(), bindings, EffectTarget::Frame, Some(area));
        Some(BackdropEffect { bounds: area, textures: Vec::new(), steps: vec![step] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[test]
    fn closing_a_group_takes_just_its_inputs_in_stack_order() {
        let mut kept = Kept::default();
        let area = full([19, 13]);
        let outer = kept.take([32, 32]);
        let first = kept.take([32, 32]);
        let second = kept.take([32, 32]);
        kept.stack.push((outer.clone(), true));
        assert!(Group::Mask.effect(&mut kept, area, 1.).is_none());
        for group in [Group::Over(0.4), Group::Cross(0.7), Group::Mask, Group::Outside, Group::Erase, Group::Mix(Blend::new(1, false).unwrap(), 0.3)] {
            kept.stack.push((first.clone(), false));
            if group.reads() == 2 { kept.stack.push((second.clone(), true)); }
            let effect = group.effect(&mut kept, area, 1.).unwrap();
            let [EffectStep::Draw { bindings, fragment, vertex, .. }] = effect.steps.as_slice() else { panic!() };
            assert_eq!(*fragment, group.fragment());
            let [EffectBinding::Frame, EffectBinding::Uniform(values), EffectBinding::Image(base), rest @ ..] = bindings.as_slice() else { panic!() };
            assert!(Rc::ptr_eq(base, &first));
            match rest {
                [] => assert_eq!(group.reads(), 1),
                [EffectBinding::Image(top)] => assert!(Rc::ptr_eq(top, &second)),
                _ => panic!(),
            }
            if let Group::Mix(_, opacity) = group {
                assert_eq!((*vertex, values[11]), ("blend_vert", opacity));
            } else {
                let opacity = match group { Group::Over(o) | Group::Cross(o) => o, _ => 1. };
                assert_eq!(*vertex, "group_vert");
                assert_eq!(&**values, &[0., 0., 19., 13., opacity, 0., 0., 0.]);
            }
            assert_eq!(kept.stack.len(), 1);
            assert!(Rc::ptr_eq(&kept.stack[0].0, &outer));
        }
        let blur = Group::Blur(2.).effect(&mut kept, area, 1.).unwrap();
        assert!(matches!(blur.steps.last().unwrap().bindings().last(), Some(EffectBinding::Image(image)) if Rc::ptr_eq(image, &outer)));
        assert!(kept.stack.is_empty());
        assert!(Group::Blur(2.).effect(&mut kept, area, 1.).is_none());
    }

    #[test]
    fn only_the_capture_reads_the_frame_when_a_group_is_cleared() {
        let mut kept = Kept::default();
        let bounds = full([19, 13]);
        for clears in [true, false] {
            let effect = capture_effect(kept.take([32, 32]), bounds, [19., 13.], clears);
            assert_eq!(effect.steps.len(), if clears { 2 } else { 1 });
            assert!(effect.steps[0].reads_frame());
            let EffectStep::Draw { vertex, vertices, bindings, area, .. } = &effect.steps[0] else { panic!() };
            assert_eq!((*vertex, vertices.clone(), *area), ("keep_vert", 0..4, None));
            let EffectBinding::Uniform(params) = &bindings[1] else { panic!() };
            assert_eq!(&params[2..6], &[19., 13., 32., 32.]);
            assert!(effect.steps[1..].iter().all(|step| step.bindings().is_empty()));
        }
    }

    #[test]
    fn a_group_is_put_back_on_every_pixel_that_its_content_is_clipped_to() {
        let pixels = |left, right, scale| {
            let bounds = Bounds::from_corners(gpui::point(px(left), px(left)), gpui::point(px(right), px(right)));
            let area = area(bounds, scale).unwrap();
            [area.left(), area.top(), area.right(), area.bottom()].map(ScaledPixels::as_f32)
        };
        assert_eq!(pixels(371., 721., 1.25), [463., 463., 902., 902.]);
        assert_eq!(pixels(10., 20., 1.), [10., 10., 20., 20.]);
        assert_eq!(pixels(10.25, 20.75, 1.), [10., 10., 21., 21.]);
        assert_eq!(pixels(3., 7., 1.5), [4., 4., 11., 11.]);
        assert_eq!(pixels(3., 7., 1.75), [5., 5., 13., 13.]);
        assert_eq!(pixels(3.25, 7.75, 2.), [6., 6., 16., 16.]);
        assert_eq!(area(Bounds::new(gpui::point(px(3.3), px(3.3)), gpui::size(px(0.), px(5.))), 1.25), None);
        assert_eq!(area(Bounds::new(gpui::point(px(3.), px(3.)), gpui::size(px(0.002), px(5.))), 1.), None);
    }

    #[test]
    fn a_kept_picture_serves_smaller_sizes_too() {
        let mut kept = Kept::default();
        let sizes = |kept: &Kept| kept.spares.iter().map(|spare| spare.image.texture.size).collect::<Vec<_>>();
        for size in [[640, 512], [1280, 512], [704, 576]] {
            kept.take(size);
        }
        kept.begin_frame();
        assert_eq!(kept.take([640, 512]).texture.size, [640, 512]);
        assert_eq!(kept.take([640, 512]).texture.size, [704, 576]);
        assert_eq!(kept.take([256, 512]).texture.size, [256, 512]);
        assert_eq!(kept.take([1024, 512]).texture.size, [1280, 512]);
        assert!(sizes(&kept).is_empty());
    }

    #[test]
    fn a_group_that_stays_gets_the_same_picture_in_every_frame() {
        let mut kept = Kept::default();
        let mut frame = |groups: &[[u32; 2]]| {
            kept.begin_frame();
            groups.iter().map(|size| Rc::as_ptr(&kept.take(*size))).collect::<Vec<_>>()
        };
        let strips = [[640, 64], [640, 64], [64, 64], [640, 64], [64, 64], [640, 64]];
        frame(&[[640, 64]; 7]);
        let first = frame(&strips);
        for _ in 0..3 {
            assert_eq!(frame(&strips), first);
        }
    }
}
