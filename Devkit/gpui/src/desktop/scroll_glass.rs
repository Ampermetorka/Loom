use gpui::{
    BackdropEffect, EffectBinding as Binding, EffectBlend, EffectContents, EffectFormat, EffectImage, EffectState,
    EffectStep as Step, EffectTarget as Target, EffectTexture, Window,
};
use loom_render::scene_lens::layout;
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
    time::Duration,
};

pub(crate) struct Panel {
    pub(crate) item: usize,
    passes: OnceCell<Option<Passes>>,
}

impl Panel {
    pub(crate) fn needed(timing: Option<Duration>) -> bool {
        timing.is_some_and(|time| time > Duration::from_micros(5500))
    }

    pub(crate) fn new(item: usize) -> Self {
        Self { item, passes: OnceCell::new() }
    }

    pub(crate) fn paint(
        &self,
        source: &BackdropEffect,
        time: f64,
        window: &Window,
        cx: &gpui::App,
    ) -> Option<Rc<BackdropEffect>> {
        let passes = self.passes.get_or_init(|| Passes::new(source)).as_ref()?;
        if passes.ready.get().is_none() {
            let ready = match window.prepare_backdrop_effect(&passes.update, cx) {
                EffectState::Building => return None,
                EffectState::Ready => true,
                EffectState::Failed(_) => false,
            };
            let _ = passes.ready.set(ready);
        }
        (passes.ready.get() == Some(&true)).then(|| passes.effect(time))
    }
}

const MAX_PANEL_PIXELS: u32 = 225_000;
pub(crate) const MAX_PANELS: usize = 4;

pub(super) struct Surface {
    parameters: [Rc<[f32]>; 4],
    image: Rc<EffectImage>,
}

fn surface(texture: EffectTexture, step: Step, warming: bool) -> Option<Binding> {
    let Step::Draw { bindings, .. } = &step else { return None };
    let [_, _, Binding::Uniform(lens), Binding::Uniform(rim), _, Binding::Uniform(bounds), _, Binding::Uniform(tint)] =
        bindings.as_slice()
    else {
        return None;
    };
    let parameters = [lens.clone(), rim.clone(), bounds.clone(), tint.clone()];
    let create =
        || Rc::new(EffectImage { texture, contents: EffectContents::Steps { textures: vec![], steps: vec![step] } });
    if warming {
        return Some(Binding::Image(create()));
    }
    Some(Binding::Image(super::PROGRAMS.with_borrow_mut(|cache| {
        let surfaces = &mut cache.surfaces;
        let entry = if let Some(index) = surfaces.iter().position(|s| s.parameters == parameters) {
            surfaces.remove(index)
        } else {
            if surfaces.len() == MAX_PANELS {
                surfaces.remove(0);
            }
            Surface { parameters, image: create() }
        };
        let image = entry.image.clone();
        surfaces.push(entry);
        image
    })))
}

struct Passes {
    update: Rc<BackdropEffect>,
    reuse: Rc<BackdropEffect>,
    ready: OnceCell<bool>,
    last: Cell<Option<(f64, bool)>>,
}

pub(super) fn warmup(source: &BackdropEffect) -> Option<Rc<BackdropEffect>> {
    Passes::build(source, true).map(|p| p.update)
}

impl Passes {
    fn new(source: &BackdropEffect) -> Option<Self> {
        Self::build(source, false)
    }

    fn build(source: &BackdropEffect, warming: bool) -> Option<Self> {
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
        if *area != source.bounds
            || tint.len() != 52
            || (!warming && tint[25..28] == [0.; 3])
            || field.texture.size[0] != 1
            || region.len() != 16
            || region[4..6] != [2., 0.]
            || region[9..11] != [0., 0.]
            || padding.len() != 16
            || padding[6..8] != [2., 1.]
            || lens.len() != layout::BACKDROP_CLARITY
            || lens[layout::BLUR_FILL_ENABLED] < 0.5
            || lens[layout::FLAG_C..=layout::FLAG_E] != [1., 1., 0.]
            || lens[layout::ELEMENT_COUNT] != 1.
            || lens[layout::ELEMENTS + 2] != 0.
            || lens[layout::ORIGIN_PX..layout::ELEMENTS] != [0., 0.]
            || lens[layout::POINTS_TO_TEXELS] <= 0.
            || lens[layout::DEVICE_SCALE] <= 0.
        {
            return None;
        }
        let x = (area.left().as_f32() * 0.5).floor() * 2.;
        let y = (area.top().as_f32() * 0.5).floor() * 2.;
        let w = ((area.right().as_f32() - x) * 0.5).ceil() as u32;
        let h = ((area.bottom().as_f32() - y) * 0.5).ceil() as u32;
        let [width, height] = levels.size;
        if w == 0
            || h == 0
            || w > 1024
            || h > 256
            || w * h > MAX_PANEL_PIXELS / 4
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
            area: (target == Target::Frame).then_some(*area),
            blend: if target == Target::Frame { EffectBlend::SourceOver } else { EffectBlend::Replace },
        };
        let blur = Binding::Image(Rc::new(EffectImage {
            texture: EffectTexture { format: EffectFormat::Rgba8Unorm, size: [width / 8, height / 8], mip_levels: 1 },
            contents: EffectContents::Kept,
        }));
        let mut params = [0.; 12];
        params[..5].copy_from_slice(&region[..5]);
        params[5] = padding[0];
        params[6] = height as f32 - region[3] + padding[1];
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
            draw("glass_surface", field_inputs, Target::Image),
            warming,
        )?;
        panel[5] = Binding::Uniform(bounds.into());
        panel[6] = Binding::Frame;
        let glass = draw("scroll_glass", panel, Target::Frame);
        let frame = |steps| Rc::new(BackdropEffect { bounds: source.bounds, textures: vec![], steps });
        Some(Self {
            update: frame(vec![reduced, glass.clone()]),
            reuse: frame(vec![glass]),
            ready: OnceCell::new(),
            last: Cell::new(None),
        })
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
        let frame = Frame { x: 148., y: 10., width: 88., height: 44. };
        let program =
            scene_lens::program(style, tint.then_some([1., 1., 1., 0.6]), frame, 22., viewport, 1.875, true, 1.)
                .unwrap();
        let mut effect = crate::glass::decode_transient(&program).unwrap();
        super::super::join::join(&mut effect);
        effect
    }

    #[test]
    fn full_quality_until_the_gpu_exceeds_its_budget() {
        assert!(!Panel::needed(None));
        assert!(!Panel::needed(Some(Duration::from_micros(5500))));
        assert!(Panel::needed(Some(Duration::from_micros(5501))));
        assert!(Passes::new(&lens(false)).is_none());
        let mut sample = super::super::lens_sample().unwrap();
        super::super::join::join(&mut sample);
        assert!(warmup(&sample).is_some());
        let mut clipped = lens(true);
        clipped.bounds.size.width = Default::default();
        assert!(Passes::new(&clipped).is_none());
    }

    #[test]
    fn the_blur_alternates_while_the_panel_keeps_refracting_the_current_frame() {
        let original = lens(true);
        let passes = Passes::new(&original).unwrap();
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
        let again = Passes::new(&original).unwrap();
        assert_eq!(again.effect(1.011).steps.len(), 2);
        assert!(matches!(original.steps.first(), Some(Step::Compute { entry: "lg_capture", .. })));
    }

    #[test]
    fn new_scroll_bands_share_only_the_static_surface_and_reset_drops_it() {
        let images = |source: &BackdropEffect| {
            let passes = Passes::new(source).unwrap();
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
