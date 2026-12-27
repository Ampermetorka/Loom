#[path = "scrubber.rs"]
mod scrubber;
use crate::{
    geometry::Affine,
    list::{DisplayList, Error, MAX_COMMANDS, Picture, Revision},
    page_paint::{ImageRequest, PagePaint, visible_ops},
    placement::ImageDrawing,
    runtime::{DisplayLayer, Op, Size, layer_pose, transform},
};
use loom_runtime::page::Snapshot;

pub struct ImageAsset {
    pub handle: u32,
    pub size: Size,
    pub tint: Option<u32>,
    pub time: f64,
    pub grows: f32,
    pub viewport: Option<Affine>,
}

pub const THEME_WALLPAPER: &str = "\u{1f}wallpaper";

fn named<'a>(snapshot: &Snapshot<'_, '_>, name: &'a str) -> ImageRequest<'a> {
    let color = |token| crate::runtime::packed(snapshot.layout.theme.token(token), 1.);
    ImageRequest {
        identity: Default::default(),
        name: name.into(),
        shape: Default::default(),
        placement: crate::placement::Placement::Fit,
        sampling: Default::default(),
        mode: "fit".into(),
        tint_rgba: None,
        current_rgba: color("text"),
        accent_rgba: color("accent"),
        tint: loom_runtime::model::Value::Null,
        symbol: loom_runtime::model::Value::Null,
        grayscale: false,
        inline_emoji: false,
        original_colors: false,
        asked: None,
        optional: false,
        bitmap: false,
    }
}

#[derive(Default)]
pub struct PageImages {
    revision: Option<(Revision, Affine)>,
    session: Option<u64>,
    has_segments: bool,
    instances: Vec<(u32, Option<usize>)>,
    drawings: Vec<ImageDrawing>,
    inline: Option<Vec<ImageRequest<'static>>>,
    assets: Vec<Option<ImageAsset>>,
    pub(crate) masks: std::collections::BTreeMap<u32, ImageAsset>,
    pub(crate) arts: Vec<Option<ImageAsset>>,
    pub(crate) patterns: Vec<Option<ImageAsset>>,
    pub(crate) segment_icons: std::collections::BTreeMap<(u32, usize), ImageAsset>,
}

impl PageImages {
    pub fn forget(&mut self) {
        self.revision = None;
    }

    pub fn resolve_inline(
        requests: Vec<ImageRequest<'static>>,
        prepare: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<Vec<Option<ImageAsset>>, Error> {
        let mut batch = Self {
            inline: Some(requests),
            ..Default::default()
        };
        prepare(&mut batch)?;
        Ok(batch.assets)
    }

    pub fn answer_inline(
        &mut self,
        mut resolve: impl FnMut(&mut ImageRequest<'_>) -> Result<Option<ImageAsset>, Error>,
    ) -> Result<bool, Error> {
        let Some(requests) = &mut self.inline else {
            return Ok(false);
        };
        if requests.len() > MAX_COMMANDS {
            return Err(Error::Limit);
        }
        self.assets.clear();
        for request in requests {
            self.assets.push(resolve(request)?);
        }
        Ok(true)
    }

    pub fn prepare(
        &mut self,
        snapshot: &Snapshot<'_, '_>,
        parent: Affine,
        mut resolve: impl FnMut(&ImageRequest<'_>) -> Result<Option<ImageAsset>, Error>,
    ) -> Result<bool, Error> {
        self.prepare_placed(snapshot, parent, |request, _| resolve(request))
    }

    pub fn prepare_placed(
        &mut self,
        snapshot: &Snapshot<'_, '_>,
        parent: Affine,
        mut resolve: impl FnMut(&mut ImageRequest<'_>, Option<u32>) -> Result<Option<ImageAsset>, Error>,
    ) -> Result<bool, Error> {
        if self.answer_inline(|request| resolve(request, None))? {
            return Ok(true);
        }
        let stamp = (Revision::from(snapshot), parent);
        if self.revision == Some(stamp) {
            return Ok(false);
        }
        self.revision = None;
        if !parent.is_finite() {
            return Err(Error::Geometry);
        }
        self.instances.clear();
        let page = PagePaint::new(snapshot.session);
        let mut total = 0;
        let mut used = 0;
        self.segment_icons.clear();
        self.masks.clear();
        self.arts.clear();
        self.patterns.clear();
        if self.session != Some(snapshot.session_id) {
            self.session = Some(snapshot.session_id);
            self.has_segments = snapshot
                .session
                .document()
                .tree
                .nodes
                .iter()
                .any(|node| {
                    node.kind == crate::Kind::Segments as u8 || node.kind == crate::Kind::StepSlider as u8
                });
        }
        if let Some(scene) = snapshot.display.drawing() {
            total += scene.arts.len();
            if total > MAX_COMMANDS {
                return Err(Error::Limit);
            }
            for name in &scene.arts {
                self.arts.push(resolve(&mut named(snapshot, name), None)?);
            }
            if !scene.patterns.is_empty() {
                self.patterns.resize_with(scene.patterns.len(), || None);
                for command in &scene.commands {
                    let loom_runtime::display::Step::Pattern { pattern: index, frame, .. } = command.step else {
                        continue;
                    };
                    total += 1;
                    if total > MAX_COMMANDS {
                        return Err(Error::Limit);
                    }
                    let pattern = scene.patterns.get(index as usize).ok_or(Error::Index)?;
                    let mut request = ImageRequest {
                        mode: "fill".into(),
                        current_rgba: 0x000000ff,
                        original_colors: true,
                        asked: Some(pattern.size.unwrap_or([frame.width, frame.height])),
                        optional: true,
                        bitmap: pattern.blends,
                        ..named(snapshot, pattern.name.as_deref().unwrap_or(THEME_WALLPAPER))
                    };
                    self.patterns[index as usize] = resolve(&mut request, None)?;
                }
            }
            if !scene.masks.is_empty() || self.has_segments {
                for command in &scene.commands {
                use loom_runtime::display::{Effect, MaskOperand, Step};
                if let Step::Group { effect: Effect::Mask { bounds, operand, .. }, .. } = command.step
                    && let MaskOperand::Image { name, slice, .. } = scene.masks.get(operand as usize).ok_or(Error::Index)?
                    && !name.is_empty() && bounds.width > 0. && bounds.height > 0.
                {
                    total += 1;
                    if total > MAX_COMMANDS {
                        return Err(Error::Limit);
                    }
                    let mode = slice.as_deref().unwrap_or("fit");
                    let mut request = ImageRequest {
                        identity: Default::default(),
                        name: name.as_ref().into(),
                        shape: crate::list::BoxShape { frame: bounds, ..Default::default() },
                        placement: crate::placement::Placement::parse(mode).unwrap_or_default(),
                        sampling: Default::default(),
                        mode: mode.into(),
                        tint_rgba: Some(0xffffffff),
                        current_rgba: 0xffffffff,
                        accent_rgba: crate::runtime::packed(snapshot.layout.theme.token("accent"), 1.),
                        tint: loom_runtime::model::Value::Null,
                        symbol: loom_runtime::model::Value::Null,
                        grayscale: false,
                        inline_emoji: false,
                        original_colors: true,
                        asked: None,
                        optional: false,
                        bitmap: false,
                    };
                    if let Some(asset) = resolve(&mut request, None)? {
                        self.masks.insert(operand, asset);
                    }
                    continue;
                }
                if let Step::Control { kind: crate::Kind::StepSlider, frame } = command.step {
                    let (element, instance) = (command.element, command.instance);
                    let layer = DisplayLayer { element, instance, frame, clip: frame, opacity: 1., ops: 0 };
                    for (index, name) in crate::step_fills::StepFills::pictures(snapshot, instance)? {
                        total += 1;
                        if total > MAX_COMMANDS {
                            return Err(Error::Limit);
                        }
                        let Some(mut request) = scrubber::icon(snapshot, &layer, &name) else { continue };
                        request.optional = true;
                        if let Some(asset) = resolve(&mut request, Some(instance))? {
                            self.segment_icons.insert((element, index), asset);
                        }
                    }
                    continue;
                }
                if !matches!(
                    command.step,
                    loom_runtime::display::Step::Control {
                        kind: crate::Kind::Segments,
                        ..
                    }
                ) {
                    continue;
                }
                let Some((titles, _)) = snapshot.layout.segment_titles(command.element) else {
                    continue;
                };
                let color = |token| crate::runtime::packed(snapshot.layout.theme.token(token), 1.);
                let icons = scene.segment_icons(snapshot.layout, command.element);
                for (index, icon) in icons.iter().enumerate() {
                    total += 1;
                    if total > MAX_COMMANDS {
                        return Err(Error::Limit);
                    }
                    let mut request = ImageRequest {
                        identity: Default::default(),
                        name: icon.name.as_str().into(),
                        shape: crate::list::BoxShape {
                            frame: crate::Frame {
                                width: 18.,
                                height: 18.,
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                        placement: crate::placement::Placement::Fit,
                        sampling: Default::default(),
                        mode: "fit".into(),
                        tint_rgba: None,
                        current_rgba: color(if titles.white { "white" } else { "text" }),
                        accent_rgba: color("accent"),
                        tint: loom_runtime::model::Value::Null,
                        symbol: loom_runtime::model::Value::Null,
                        grayscale: false,
                        inline_emoji: false,
                        original_colors: false,
                        asked: None,
                        optional: false,
                        bitmap: false,
                    };
                    if let Some(asset) = resolve(&mut request, None)? {
                        self.segment_icons.insert((command.element, index), asset);
                    }
                }
                }
            }
        }
        visible_ops(snapshot.display, |layer, op| {
            if !matches!(op, Op::Picture { .. }) {
                return Ok(());
            }
            let icons = snapshot.display.drawing().map_or(&[][..], |scene| scene.control_icons(layer.element));
            if !icons.is_empty() {
                let place = transform(layer.frame, layer_pose(snapshot.layout, layer))?.then(parent);
                if used == self.drawings.len() {
                    self.drawings.push(ImageDrawing::default());
                }
                let drawing = &mut self.drawings[used];
                drawing.clear();
                for icon in icons {
                    let Some(mut request) = scrubber::icon(snapshot, layer, &icon.name) else { continue };
                    let Some(asset) = resolve(&mut request, Some(layer.instance))? else { continue };
                    request.shape.frame = icon.frame(asset.size);
                    drawing.append(
                        Picture {
                            handle: asset.handle,
                            time: asset.time,
                            shape: request.shape,
                            image: request.shape.frame,
                            tint: asset.tint,
                            opacity: icon.opacity as f32,
                            grows: asset.grows,
                        },
                        request.placement,
                        asset.size,
                        place,
                        snapshot.layout.layout.scale,
                        asset.viewport,
                    )?;
                }
                total += drawing.list().commands.len();
                if total > MAX_COMMANDS {
                    return Err(Error::Limit);
                }
                self.instances.push((layer.instance, Some(used)));
                used += 1;
                return Ok(());
            }
            let scrubber = scrubber::request(snapshot, layer);
            let is_scrubber = scrubber.is_some();
            let mut request = scrubber.map_or_else(|| page.image(snapshot.layout, layer, op), Ok)?;
            let frame = request.shape.frame;
            if !is_scrubber && (frame.width <= 0. || frame.height <= 0.) {
                self.instances.push((layer.instance, None));
                return Ok(());
            }
            if let Some((old, tint, progress)) = snapshot.layout.image_fade(layer.element) {
                let place = transform(layer.frame, layer_pose(snapshot.layout, layer))?.then(parent);
                if used == self.drawings.len() {
                    self.drawings.push(ImageDrawing::default());
                }
                let drawing = &mut self.drawings[used];
                drawing.crossfade(progress, |drawing, leaving| {
                    let mut face = page.image(snapshot.layout, layer, op)?;
                    if leaving {
                        face.name = old.into();
                        face.tint_rgba = tint.map(|ink| crate::runtime::packed(ink, 1.));
                    }
                    if let Some(asset) = resolve(&mut face, Some(layer.instance))? {
                        drawing.append(
                            Picture {
                                handle: asset.handle,
                                time: asset.time,
                                shape: face.shape,
                                image: face.shape.frame,
                                tint: asset.tint,
                                opacity: 1.,
                                grows: asset.grows,
                            },
                            face.placement,
                            asset.size,
                            place,
                            snapshot.layout.layout.scale,
                            asset.viewport,
                        )?;
                    }
                    Ok(())
                })?;
                total += drawing.list().commands.len();
                if total > MAX_COMMANDS {
                    return Err(Error::Limit);
                }
                self.instances.push((layer.instance, Some(used)));
                used += 1;
                return Ok(());
            }
            if let Some(asset) = resolve(&mut request, Some(layer.instance))? {
                let slot = used;
                used += 1;
                if slot == self.drawings.len() {
                    self.drawings.push(ImageDrawing::default());
                }
                if let Some(rect) = snapshot.display.drawing().and_then(|s| s.scrubber_frame(layer.element, asset.size)) {
                    request.shape.frame = rect;
                }
                if request.shape.frame.width <= 0. || request.shape.frame.height <= 0. {
                    self.instances.push((layer.instance, None));
                    return Ok(());
                }
                let place =
                    transform(layer.frame, layer_pose(snapshot.layout, layer))?.then(parent);
                let drawing = &mut self.drawings[slot];
                let mark = page.checkmark(layer)?;
                if let Some((_, _, clipped)) = mark {
                    drawing.center_checkmark(&mut request, &asset, clipped);
                }
                drawing.prepare(
                    Picture {
                        handle: asset.handle,
                        time: asset.time,
                        shape: request.shape,
                        image: request.shape.frame,
                        tint: asset.tint,
                        opacity: 1.,
                        grows: asset.grows,
                    },
                    request.placement,
                    asset.size,
                    place,
                    snapshot.layout.layout.scale,
                    asset.viewport,
                )?;
                if let Some((name, selected, _)) = mark
                    && let [opacity, scale] = snapshot.display.drawing()
                        .and_then(|scene| scene.checkmark_pose(request.identity))
                        .unwrap_or([if selected { 1. } else { 0. }, 1.])
                    && opacity > 0.
                {
                    request.name = name.into();
                    request.shape = crate::list::BoxShape { frame, ..Default::default() };
                    if let Some(overlay) = resolve(&mut request, Some(layer.instance))? {
                        drawing.push_checkmark(request, overlay, opacity, scale)?;
                    }
                }
                total += drawing.list().commands.len();
                if total > MAX_COMMANDS {
                    return Err(Error::Limit);
                }
                self.instances.push((layer.instance, Some(slot)));
            } else {
                self.instances.push((layer.instance, None));
            }
            Ok(())
        })?;
        self.drawings.truncate(used);
        self.instances.sort_unstable_by_key(|i| i.0);
        if self.instances.windows(2).any(|p| p[0].0 == p[1].0) {
            return Err(Error::Index);
        }
        self.revision = Some(stamp);
        Ok(true)
    }
    pub fn drawing(
        &self,
        layer: &DisplayLayer,
        expected: Revision,
    ) -> Result<DisplayList<'_>, Error> {
        if self.revision.map(|stamp| stamp.0) != Some(expected) {
            return Err(Error::Resource);
        }
        let index = self
            .instances
            .binary_search_by_key(&layer.instance, |i| i.0)
            .map_err(|_| Error::Resource)?;
        Ok(self.instances[index]
            .1
            .map_or_else(DisplayList::default, |slot| self.drawings[slot].list()))
    }
}
