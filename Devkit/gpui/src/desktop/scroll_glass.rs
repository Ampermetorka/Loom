use gpui::{
    BackdropEffect, EffectBinding as Binding, EffectBlend, EffectContents, EffectFormat, EffectImage, EffectState,
    EffectStep as Step, EffectTarget as Target, EffectTexture, Window,
};
use loom_render::scene_lens::layout;
use std::{
    cell::{Cell, OnceCell},
    rc::{Rc, Weak},
    time::Duration,
};

pub(crate) struct Panel {
    pub(crate) item: usize,
    passes: OnceCell<Option<Passes>>,
    full: OnceCell<Option<Rc<BackdropEffect>>>,
    full_ready: OnceCell<bool>,
}

impl Panel {
    pub(crate) fn needed(timing: Option<Duration>) -> bool {
        timing.is_some_and(|time| time > Duration::from_micros(5500))
    }

    pub(crate) fn new(item: usize) -> Self {
        Self { item, passes: OnceCell::new(), full: OnceCell::new(), full_ready: OnceCell::new() }
    }

    pub(crate) fn full(
        &self, source: &BackdropEffect, private: bool, window: &Window, cx: &gpui::App,
    ) -> Option<&Rc<BackdropEffect>> {
        if !super::HALF_FLOATS.get() { return None; }
        let effect = self.full.get_or_init(|| full_lens(source, private)).as_ref()?;
        if self.full_ready.get().is_none() {
            let ready = match window.prepare_backdrop_effect(effect, cx) {
                EffectState::Building => return None,
                EffectState::Ready => true,
                EffectState::Failed(_) => false,
            };
            let _ = self.full_ready.set(ready);
        }
        (self.full_ready.get() == Some(&true)).then_some(effect)
    }

    pub(crate) fn paint(
        &self,
        source: &BackdropEffect,
        time: f64,
        window: &Window,
        cx: &gpui::App,
    ) -> Option<Rc<BackdropEffect>> {
        Some(self.ready(source, window, cx, Mode::Scroll)?.effect(time))
    }

    pub(crate) fn sliding(
        &self, source: &BackdropEffect, by: gpui::Point<gpui::ScaledPixels>, window: &Window, cx: &gpui::App,
    ) -> Option<&BackdropEffect> {
        self.ready(source, window, cx, Mode::Slide)?.sliding(by)
    }

    fn ready(&self, source: &BackdropEffect, window: &Window, cx: &gpui::App, mode: Mode) -> Option<&Passes> {
        let passes = self.passes.get_or_init(|| Passes::build(source, mode)).as_ref()?;
        if passes.ready.get().is_none() {
            let ready = match window.prepare_backdrop_effect(&passes.update, cx) {
                EffectState::Building => return None,
                EffectState::Ready => true,
                EffectState::Failed(_) => false,
            };
            let _ = passes.ready.set(ready);
        }
        (passes.ready.get() == Some(&true)).then_some(passes)
    }
}

const MAX_PANEL_PIXELS: u32 = 225_000;
pub(crate) const MAX_PANELS: usize = 4;

pub(super) struct Surface {
    parameters: [Rc<[f32]>; 4],
    image: Weak<EffectImage>,
    _held: Option<Rc<EffectImage>>,
}

fn surface(texture: EffectTexture, step: Step, private: bool) -> Option<Binding> {
    let Step::Draw { bindings, fragment, .. } = &step else { return None };
    let is_held = *fragment != "lens_field";
    let [_, _, Binding::Uniform(lens), Binding::Uniform(rim), _, Binding::Uniform(bounds), _, Binding::Uniform(tint)] =
        bindings.as_slice()
    else {
        return None;
    };
    let parameters = [lens.clone(), rim.clone(), bounds.clone(), tint.clone()];
    let create =
        || Rc::new(EffectImage { texture, contents: EffectContents::Steps { textures: vec![], steps: vec![step] } });
    if private {
        return Some(Binding::Image(create()));
    }
    Some(Binding::Image(super::PROGRAMS.with_borrow_mut(|cache| {
        let surfaces = &mut cache.surfaces;
        surfaces.retain(|surface| surface.image.strong_count() > 0);
        if let Some(index) = surfaces.iter().position(|s| s.parameters == parameters)
            && let Some(image) = surfaces[index].image.upgrade() {
            surfaces[index..].rotate_left(1);
            return image;
        }
        if surfaces.len() == MAX_PANELS {
            surfaces.remove(0);
        }
        let image = create();
        surfaces.push(Surface { parameters, image: Rc::downgrade(&image), _held: is_held.then(|| image.clone()) });
        image
    })))
}

fn visible_area(
    area: &gpui::Bounds<gpui::ScaledPixels>, lens: &[f32],
) -> gpui::Bounds<gpui::ScaledPixels> {
    if lens[layout::ELEMENTS + 6] == 4.
        && lens[layout::SHAPE_XFORM + 2] == 0. && lens[layout::RING_SHADOW_MASK] == 1.
        && lens[layout::SHADOW_INV_RADIUS] > 0. {
        let reach = 2. / lens[layout::SHADOW_INV_RADIUS] + 3.;
        let center = &lens[layout::ELEMENTS..];
        let edge = |axis: usize, sign: f32| {
            let extent = center[4 + axis] + reach + lens[layout::SHADOW_OFFSET + axis].abs();
            gpui::ScaledPixels::from((center[axis] + sign * extent) * lens[layout::DEVICE_SCALE])
        };
        area.intersect(&gpui::Bounds::from_corners(gpui::point(edge(0, -1.), edge(1, -1.)), gpui::point(edge(0, 1.), edge(1, 1.))))
    } else { *area }
}

pub(super) fn full_lens(source: &BackdropEffect, private: bool) -> Option<Rc<BackdropEffect>> {
    let mut effect = BackdropEffect { bounds: source.bounds, textures: source.textures.clone(), steps: source.steps.clone() };
    let Step::Draw { shader, vertex, fragment: fragment @ "glass_rim_frag", bindings, vertices, area: Some(area), .. } =
        effect.steps.last_mut()? else { return None };
    let [_, _, Binding::Uniform(lens), _, Binding::Image(field), _, Binding::FramePixel, _] =
        bindings.as_slice() else { return None };
    if field.texture.size != [1, 1]
        || lens.len() < layout::BACKDROP_CLARITY
        || lens[layout::ELEMENT_COUNT] != 1.
        || lens[layout::ELEMENTS + 2] != 0.
        || lens[layout::ORIGIN_PX..layout::ELEMENTS] != [0., 0.]
    {
        return None;
    }
    if lens[layout::DEVICE_SCALE] >= 1. {
        *area = visible_area(area, lens);
    }
    let x = (area.left().as_f32() * 0.5).floor() * 2. - 2.;
    let y = (area.top().as_f32() * 0.5).floor() * 2. - 2.;
    let w = ((area.right().as_f32() - x) * 0.5).ceil() as u32;
    let h = ((area.bottom().as_f32() - y) * 0.5).ceil() as u32;
    if w > 1023 || h > 511 || (w + 1) * (h + 1) > if private { 131_072 } else { 40_000 } {
        return None;
    }
    let (w, h) = (w * 2 + 2, h * 2 + 2);
    bindings[5] = Binding::Uniform(Rc::from([x, y, -(w as f32), h as f32]));
    let mut inputs = bindings.clone();
    inputs[0] = inputs[4].clone();
    inputs[6] = inputs[4].clone();
    bindings[4] = surface(
        EffectTexture { format: EffectFormat::Rgba16Float, size: [w, h * 2], mip_levels: 1 },
        Step::Draw {
            shader: *shader, vertex, fragment: "lens_field", bindings: inputs, vertices: vertices.clone(),
            target: Target::Image, area: None, blend: EffectBlend::Replace,
        },
        private,
    )?;
    *fragment = "lit_rim_frag";
    Some(Rc::new(effect))
}

enum Mode {
    Warm,
    Scroll,
    Slide,
}

struct Passes {
    update: Rc<BackdropEffect>,
    reuse: Rc<BackdropEffect>,
    ready: OnceCell<bool>,
    last: Cell<Option<(f64, bool)>>,
}

pub(super) fn warmup(source: &BackdropEffect) -> Option<Rc<BackdropEffect>> {
    Passes::build(source, Mode::Warm).map(|p| p.update)
}

impl Passes {
    fn build(source: &BackdropEffect, mode: Mode) -> Option<Self> {
        let moving = matches!(mode, Mode::Slide);
        let warming = matches!(mode, Mode::Warm);
        let [_, levels] = source.textures.as_slice() else { return None };
        let [
            Step::Compute { entry: "lg_capture", bindings: capture, .. },
            Step::Compute { entry: "lg_copy_base", bindings: base, .. },
            ..,
            Step::Draw {
                fragment: "glass_rim_frag",
                bindings,
                target: Target::Frame,
                area: Some(area),
                vertex,
                vertices,
                blend: EffectBlend::SourceOver,
                ..
            },
        ] = source.steps.as_slice()
        else {
            return None;
        };
        let [Binding::Frame, _, Binding::Uniform(region), _] = capture.as_slice() else { return None };
        let [_, _, Binding::Uniform(padding), _] = base.as_slice() else { return None };
        let [
            _,
            sampler,
            Binding::Uniform(lens),
            _,
            Binding::Image(field),
            _,
            Binding::FramePixel,
            Binding::Uniform(tint),
        ] = bindings.as_slice()
        else {
            return None;
        };
        if (!moving && *area != source.bounds)
            || tint.len() != 52
            || (!warming && tint[25..28] == [0.; 3])
            || field.texture.size[0] != 1
            || region.len() != 16
            || region[4..6] != if moving { [4., 1.] } else { [2., 0.] }
            || region[9..11] != [0., 0.]
            || padding.len() != 16
            || padding[6..8] != [2., 1.]
            || lens.len() != layout::BACKDROP_CLARITY
            || lens[layout::BLUR_FILL_ENABLED] < 0.5
            || lens[layout::FLAG_C..=layout::FLAG_R] != [1., 1.]
            || lens[layout::FLAG_E] != f32::from(moving)
            || moving && (lens[layout::SHADOW_CONTRIBUTION] != 0. || lens[layout::ABERRATION_AMOUNT] != 0.)
            || lens[layout::ELEMENT_COUNT] != 1.
            || lens[layout::ELEMENTS + 2] != 0.
            || lens[layout::ORIGIN_PX..layout::ELEMENTS] != [0., 0.]
            || lens[layout::POINTS_TO_TEXELS] <= 0.
            || lens[layout::DEVICE_SCALE] <= 0.
        {
            return None;
        }
        let area = if moving { visible_area(area, lens) } else { *area };
        let x = (area.left().as_f32() * 0.5).floor() * 2.;
        let y = (area.top().as_f32() * 0.5).floor() * 2.;
        let w = ((area.right().as_f32() - x) * 0.5).ceil() as u32;
        let h = ((area.bottom().as_f32() - y) * 0.5).ceil() as u32;
        let [width, height] = levels.size;
        let (max_height, max_pixels) = if moving { (512, 131_072) } else { (256, MAX_PANEL_PIXELS / 4) };
        if w == 0
            || h == 0
            || w > 1024
            || h > max_height
            || w * h > max_pixels
            || width < 8
            || height < 8
            || !width.is_multiple_of(8)
            || !height.is_multiple_of(8)
        {
            return None;
        }
        let (w, h) = (w * 2, h * 2);
        let bounds = [
            area.left().as_f32().floor(),
            area.top().as_f32().floor(),
            area.right().as_f32().ceil(),
            area.bottom().as_f32().ceil(),
        ];
        let shader = crate::glass::scrolling();
        let draw = |fragment, bindings, target| Step::Draw {
            shader,
            vertex,
            fragment,
            vertices: vertices.clone(),
            bindings,
            target,
            area: (target == Target::Frame).then_some(area),
            blend: if target == Target::Frame { EffectBlend::SourceOver } else { EffectBlend::Replace },
        };
        let stride = if moving { 4 } else { 8 };
        let blur = Binding::Image(Rc::new(EffectImage {
            texture: EffectTexture { format: EffectFormat::Rgba8Unorm, size: [width / stride, height / stride], mip_levels: 1 },
            contents: EffectContents::Kept,
        }));
        let mut params = [0.; 12];
        params[..5].copy_from_slice(&region[..5]);
        params[5] = padding[0];
        params[6] = height as f32 - region[3] + padding[1];
        params[7] = stride as f32;
        params[8..].copy_from_slice(&bounds);
        let reduced = draw(
            "scroll_blur",
            vec![Binding::Frame, sampler.clone(), Binding::Uniform(params.into()), blur.clone()],
            Target::Kept,
        );
        let mut panel = bindings.clone();
        panel[5] = Binding::Uniform(Rc::from([x, y, w as f32, h as f32]));
        let mut field_inputs = panel.clone();
        field_inputs[0] = panel[4].clone();
        field_inputs[6] = panel[4].clone();
        panel[0] = blur;
        panel[4] = surface(
            EffectTexture { format: EffectFormat::Rgba16Float, size: [w, h * 2], mip_levels: 1 },
            draw(if moving { "slide_surface" } else { "glass_surface" }, field_inputs, Target::Image),
            warming || moving,
        )?;
        panel[5] = Binding::Uniform(bounds.into());
        panel[6] = Binding::Frame;
        let glass = draw(if moving { "slide_glass" } else { "scroll_glass" }, panel, Target::Frame);
        let frame = |steps| Rc::new(BackdropEffect { bounds: source.bounds, textures: vec![], steps });
        Some(Self {
            update: frame(vec![reduced, glass.clone()]),
            reuse: frame(vec![glass]),
            ready: OnceCell::new(),
            last: Cell::new(None),
        })
    }

    fn sliding(&self, by: gpui::Point<gpui::ScaledPixels>) -> Option<&BackdropEffect> {
        let Step::Draw { area: Some(area), .. } = self.update.steps.last()? else { return None };
        let placed = *area + by;
        (placed.intersect(&self.update.bounds) == placed).then_some(&self.update)
    }

    fn effect(&self, time: f64) -> Rc<BackdropEffect> {
        let refresh = match self.last.get() {
            Some((previous, refreshed)) if time == previous => refreshed,
            Some((previous, true)) if time > previous && time - previous < 0.025 => false,
            _ => true,
        };
        self.last.set(Some((time, refresh)));
        if refresh { self.update.clone() } else { self.reuse.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_render::{Frame, drawing::GlassStyle, scene_lens};

    fn lens(tint: bool) -> BackdropEffect {
        at(Frame { x: 148., y: 10., width: 88., height: 44. }, tint, 1.)
    }

    fn at(frame: Frame, tint: bool, opacity: f64) -> BackdropEffect {
        let style = GlassStyle {
            lens: true,
            baked: false,
            dark: false,
            follows_system: true,
            radius: Some(22.),
            tint: None,
            strength: 0.3,
            border: true,
            shadow: true,
            force_blur: false,
            custom_tint: false,
            clip: false,
            clear: false,
            outline_blur: None,
            lens_depth: None,
            elevation: None,
            flatten: None,
            clarity: None,
        };
        let viewport = Frame { x: 0., y: 0., width: 384., height: 819.2 };
        let program =
            scene_lens::program(style, tint.then_some([1., 1., 1., 0.6]), frame, 22., viewport, 1.875, true, opacity)
                .unwrap();
        let mut effect = crate::glass::decode_transient(&program).unwrap();
        super::super::join::join(&mut effect);
        effect
    }

    #[test]
    fn the_first_window_prepares_every_shader_of_a_fading_tinted_lens() {
        let mut prepared = Vec::new();
        super::super::prepare_programs(|shader, points| prepared.push((gpui::EffectSource::Shader(shader).key(), points)));
        let lens = at(Frame { x: 148., y: 10., width: 88., height: 44. }, true, 0.4);
        for step in &lens.steps {
            let (source, points) = step.shader();
            assert!(prepared.contains(&(source.key(), points)), "{}: {points:?}", source.label());
        }
    }

    #[test]
    fn a_fading_lens_keeps_the_body_blend_and_joins_tint_rim_and_opacity() {
        let lens = at(Frame { x: 148., y: 10., width: 88., height: 44. }, true, 0.4);
        let draws: Vec<_> = lens.steps.iter().filter_map(|step| match step {
            Step::Draw { fragment, .. } => Some(*fragment),
            _ => None,
        }).collect();
        assert_eq!(draws, ["keep_frag", "glass_frag", "tinted_rim_frag"]);
        let [Step::Draw { bindings: keep, target: Target::Texture { index, .. }, .. }, .., Step::Draw { bindings: mix, .. }] =
            lens.steps.as_slice() else { panic!() };
        let [.., Binding::Texture(source), Binding::Uniform(opacity)] = mix.as_slice() else { panic!() };
        assert_eq!(index, source);
        assert_eq!(opacity[2], 0.4);
        assert!(matches!(keep.last(), Some(Binding::Uniform(values)) if values == opacity));
    }

    #[test]
    fn full_lighting_keeps_the_live_pyramid_and_only_shares_equal_lenses() {
        let source = lens(true);
        let extract = |source: &BackdropEffect, private| {
            let effect = full_lens(source, private).unwrap();
            assert_eq!(effect.bounds, source.bounds);
            assert_eq!(effect.textures, source.textures);
            assert_eq!(effect.steps.len(), source.steps.len());
            let Some(Step::Draw { bindings, .. }) = effect.steps.last() else { panic!() };
            let Binding::Image(field) = &bindings[4] else { panic!() };
            assert_eq!(field.texture.format, EffectFormat::Rgba16Float);
            assert!(matches!(field.contents, EffectContents::Steps { .. }));
            assert!(matches!(bindings[6], Binding::FramePixel));
            field.clone()
        };
        let shared = extract(&source, false);
        assert!(Rc::ptr_eq(&shared, &extract(&lens(true), false)));
        assert!(!Rc::ptr_eq(&shared, &extract(&source, true)));
        let mut shifted = lens(true);
        let Some(Step::Draw { bindings, .. }) = shifted.steps.last_mut() else { panic!() };
        let Binding::Uniform(uniform) = &mut bindings[2] else { panic!() };
        Rc::make_mut(uniform)[layout::ELEMENTS] += 1.;
        assert!(!Rc::ptr_eq(&shared, &extract(&shifted, false)));
        let size = shared.texture.size;
        assert_eq!(size[1] % 4, 0);
        let gone = Rc::downgrade(&shared);
        drop(shared);
        assert!(gone.upgrade().is_none());
        let bar = at(Frame { x: 19.5, y: 707., width: 344., height: 48. }, true, 1.);
        let Some(Step::Draw { bindings, .. }) = full_lens(&bar, false).unwrap().steps.last().cloned() else { panic!() };
        let Binding::Image(field) = &bindings[4] else { panic!() };
        assert!(field.texture.size[0] * field.texture.size[1] * 8 < 2_000_000, "{:?}", field.texture.size);
        let large = at(Frame { x: 0., y: 0., width: 380., height: 810. }, true, 1.);
        assert!(full_lens(&large, true).is_none());
    }

    #[test]
    fn full_quality_until_the_gpu_exceeds_its_budget() {
        assert!(!Panel::needed(None));
        assert!(!Panel::needed(Some(Duration::from_micros(5500))));
        assert!(Panel::needed(Some(Duration::from_micros(5501))));
        assert!(Passes::build(&lens(false), Mode::Scroll).is_none());
        let mut sample = super::super::lens_sample().unwrap();
        super::super::join::join(&mut sample);
        assert!(warmup(&sample).is_some());
        let mut clipped = lens(true);
        clipped.bounds.size.width = Default::default();
        assert!(Passes::build(&clipped, Mode::Scroll).is_none());
    }

    #[test]
    fn the_blur_alternates_while_the_panel_keeps_refracting_the_current_frame() {
        let original = lens(true);
        let passes = Passes::build(&original, Mode::Scroll).unwrap();
        let first = passes.effect(1.);
        assert_eq!(first.bounds, original.bounds);
        assert!(Rc::ptr_eq(&first, &passes.effect(1.)));
        let next = passes.effect(1.011);
        assert!(Rc::ptr_eq(&next, &passes.effect(1.011)));
        assert!(Rc::ptr_eq(&first, &passes.effect(1.022)));
        assert!(Rc::ptr_eq(&first, &passes.effect(1.1)));
        let [Step::Draw { fragment: "scroll_blur", target: Target::Kept, bindings, .. }, _] = first.steps.as_slice()
        else {
            panic!()
        };
        let Some(Binding::Image(blur)) = bindings.last() else { panic!() };
        assert_eq!(blur.texture.size, original.textures[1].size.map(|n| n / 8));
        let [Step::Draw { fragment: "scroll_glass", target: Target::Frame, bindings, .. }] = next.steps.as_slice()
        else {
            panic!()
        };
        assert!(matches!(&bindings[0], Binding::Image(image) if Rc::ptr_eq(blur,image)));
        assert!(matches!(&bindings[6], Binding::Frame));
        let again = Passes::build(&original, Mode::Scroll).unwrap();
        assert_eq!(again.effect(1.011).steps.len(), 2);
        assert!(matches!(original.steps.first(), Some(Step::Compute { entry: "lg_capture", .. })));
    }

    #[test]
    fn new_scroll_bands_share_only_the_static_surface_and_reset_drops_it() {
        let images = |source: &BackdropEffect| {
            let passes = Passes::build(source, Mode::Scroll).unwrap();
            let Step::Draw { bindings, .. } = &passes.update.steps[1] else { panic!() };
            let (Binding::Image(surface), Binding::Image(blur)) = (&bindings[4], &bindings[0]) else { panic!() };
            (surface.clone(), blur.clone())
        };
        let (first, first_blur) = images(&lens(true));
        let (next, next_blur) = images(&lens(true));
        assert!(Rc::ptr_eq(&first, &next));
        assert!(!Rc::ptr_eq(&first_blur, &next_blur));
        for i in 0..MAX_PANELS {
            let mut other = lens(true);
            let Some(Step::Draw { bindings, .. }) = other.steps.last_mut() else { panic!() };
            let Binding::Uniform(tint) = &mut bindings[7] else { panic!() };
            Rc::make_mut(tint)[0] = i as f32 + 1.;
            assert!(!Rc::ptr_eq(&first, &images(&other).0));
        }
        let (evicted, _) = images(&lens(true));
        assert!(!Rc::ptr_eq(&first, &evicted));
        super::super::reset();
        assert!(!Rc::ptr_eq(&evicted, &images(&lens(true)).0));
    }

    #[test]
    fn a_sliding_menu_keeps_its_surface_and_samples_the_full_blur_region() {
        let original = at(Frame { x: 89., y: 274., width: 206., height: 222. }, true, 1.);
        assert!(Passes::build(&original, Mode::Scroll).is_none());
        let moving = Passes::build(&original, Mode::Slide).unwrap();
        let shift = |y| gpui::point(gpui::ScaledPixels(0.), gpui::ScaledPixels(y));
        assert!(moving.sliding(shift(30.)).is_some());
        assert!(moving.sliding(shift(700.)).is_none());
        let [
            Step::Draw { fragment: "scroll_blur", bindings: capture, target: Target::Kept, .. },
            Step::Draw { fragment: "slide_glass", bindings: lens, area: Some(area), target: Target::Frame, .. },
        ] = moving.update.steps.as_slice() else { panic!() };
        let Binding::Image(blur) = &capture[3] else { panic!() };
        assert_eq!(blur.texture.size, original.textures[1].size.map(|n| n / 4));
        assert!(matches!(&lens[0], Binding::Image(same) if Rc::ptr_eq(blur, same)));
        let Binding::Image(surface) = &lens[4] else { panic!() };
        assert!(matches!(surface.contents, EffectContents::Steps { .. }));
        assert!(area.size.width < original.bounds.size.width);
        assert!(area.size.height < original.bounds.size.height);
        assert!(area.left().as_f32() < 89. * 1.875 && area.right().as_f32() > 295. * 1.875);
        assert!(area.top().as_f32() < 274. * 1.875 && area.bottom().as_f32() > 496. * 1.875);
    }

    #[test]
    fn scrolling_glass_compiles_in_both_precisions() {
        let shader = crate::glass::scrolling();
        for source in [shader.source, shader.half_source.unwrap()] {
            let module = naga::front::wgsl::parse_str(source).unwrap();
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::SHADER_FLOAT16)
                .validate(&module)
                .unwrap();
        }
    }
}
