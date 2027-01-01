use crate::{
    Frame,
    list::Error,
    runtime::{Display, DisplayLayer, Op},
};
use loom_runtime::{
    display::{Command, Effect, KeptCommands, KeptRange, Scene, Step},
    layout::tree::Kind,
};

#[derive(Default)]
pub struct FieldLabels {
    instances: Vec<u32>,
    entries: Vec<Option<(Frame, Op)>>,
}

impl FieldLabels {
    pub fn read(scene: &Scene, display: &Display) -> Result<Self, Error> {
        if display.layers.is_empty() && display.picture_labels.is_empty() {
            return Ok(Self::default());
        }
        let mut instances = Vec::new();
        for cmd in &scene.commands {
            if matches!(
                cmd.step,
                Step::Control {
                    kind: Kind::TextField | Kind::SearchField | Kind::TokenField,
                    ..
                }
            ) {
                instances.push(cmd.instance);
            }
        }
        if instances.is_empty() {
            return Ok(Self::default());
        }
        instances.sort_unstable();
        instances.dedup();
        let mut entries = vec![None; instances.len()];
        for (i, layer) in display.layers.iter().enumerate() {
            let end = display
                .layers
                .get(i + 1)
                .map_or(display.ops.len(), |next| next.ops as usize);
            let ops = display
                .ops
                .get(layer.ops as usize..end)
                .ok_or(Error::Index)?;
            if let Ok(pos) = instances.binary_search(&layer.instance)
                && let Some(op) = ops.iter().find(|op| matches!(op, Op::Text { .. }))
            {
                entries[pos] = Some((layer.frame, *op));
            }
        }
        for &(instance, frame, op) in &display.picture_labels {
            if let Ok(pos) = instances.binary_search(&instance) {
                entries[pos] = Some((frame, op));
            }
        }
        Ok(Self { instances, entries })
    }

    pub fn at(&self, instance: u32, frame: Frame) -> Option<Op> {
        let pos = self.instances.binary_search(&instance).ok()?;
        let (base, op) = self.entries[pos]?;
        if base == frame {
            return Some(op);
        }
        match op {
            Op::Text { frame: area, color, align } => {
                let left = area.x - base.x;
                let top = area.y - base.y;
                let right = ((base.x + base.width) - (area.x + area.width)).max(0.);
                let bottom = ((base.y + base.height) - (area.y + area.height)).max(0.);
                Some(Op::Text {
                    frame: Frame {
                        x: frame.x + left,
                        y: frame.y + top,
                        width: (frame.width - left - right).max(0.),
                        height: (frame.height - top - bottom).max(0.),
                    },
                    color,
                    align,
                })
            }
            _ => Some(op),
        }
    }
}

pub(crate) fn visit_text(
    display: &Display,
    kept: &[KeptRange],
    mut visit: impl FnMut(&DisplayLayer, Op, u32, Option<u32>) -> Result<(), Error>,
) -> Result<(), Error> {
    if !display.is_complete()
        || display.layers.len() > crate::list::MAX_COMMANDS
        || display.ops.len() > crate::list::MAX_COMMANDS
    {
        return Err(Error::Limit);
    }
    let Some(scene) = display.drawing() else {
        return super::page_paint::visible_ops(display, |index, layer, op| visit(layer, op, index, None));
    };
    if scene.commands.len() > crate::list::MAX_COMMANDS {
        return Err(Error::Limit);
    }
    let mut fields: Option<FieldLabels> = None;
    let mut fields_loaded = display.layers.is_empty() && display.picture_labels.is_empty();
    let mut kept = KeptCommands::new(kept);
    let mut end_of_copy = 0;
    let mut copied = None;
    let mut hidden_until = 0;
    let mut last = None;
    for (at, &Command { element, instance, step }) in scene.commands.iter().enumerate() {
        let (frame, op) = match step {
            Step::Group { effect: Effect::Replica { .. }, end } => {
                end_of_copy = end_of_copy.max(end as usize);
                continue;
            }
            Step::Group { effect: Effect::Opacity(by), end } if by <= 0.001 => {
                hidden_until = hidden_until.max(end as usize);
                continue;
            }
            Step::Content(op @ Op::Text { frame, .. }) => (frame, op),
            Step::Letters { copy: 0, frame, color, align, .. } if scene.reveal(instance).is_some() => {
                (frame, Op::Text { frame, color, align })
            }
            Step::Control {
                kind: Kind::TextField | Kind::SearchField | Kind::TokenField,
                frame,
            } => {
                if !fields_loaded {
                    fields = Some(FieldLabels::read(scene, display)?);
                    fields_loaded = true;
                }
                match fields.as_ref().and_then(|fields| fields.at(instance, frame)) {
                    Some(op) => (frame, op),
                    None => continue,
                }
            }
            _ => continue,
        };
        if at < end_of_copy
            && !copied
                .get_or_insert_with(loom_runtime::hashing::Set::<u64>::default)
                .insert((u64::from(instance) << 32) | u64::from(element))
        {
            continue;
        }
        if last.replace((instance, element, op)) == Some((instance, element, op)) {
            continue;
        }
        let layer = DisplayLayer {
            element,
            instance,
            frame,
            clip: frame,
            opacity: if at < hidden_until { 0. } else { 1. },
            ops: 0,
        };
        visit(&layer, op, at as u32, kept.before(at as u32))?;
    }
    Ok(())
}

pub fn visible_clip(display: &Display, target: usize) -> Option<Frame> {
    visible_clip_in(display.drawing()?, display, target)
}

fn visible_clip_in(scene: &Scene, display: &Display, target: usize) -> Option<Frame> {
    let mut clip = display
        .surface()
        .map(|(size, _)| Frame { x: 0., y: 0., width: size.width, height: size.height });
    let mut transform = loom_runtime::display::Affine::moved(0., 0.);
    let mut i = 0;
    while i < target && i < scene.commands.len() {
        if let Step::Group { effect, end } = scene.commands[i].step {
            let end = end as usize;
            if end <= target {
                i = end.max(i + 1);
                continue;
            }
            match effect {
                Effect::Clip(shell) | Effect::Viewport(shell) => {
                    let mut bounds = transform.bounds(shell.frame);
                    if let Some(rows) = scene.scroll_coverage(&(i + 1..end)) {
                        let covered = transform.bounds(rows);
                        bounds.y = covered.y;
                        bounds.height = covered.height;
                        if let Some(c) = &mut clip {
                            c.y = covered.y;
                            c.height = covered.height;
                        }
                    }
                    clip = Some(clip.map_or(bounds, |c| {
                        let left = c.x.max(bounds.x);
                        let top = c.y.max(bounds.y);
                        let right = (c.x + c.width).min(bounds.x + bounds.width);
                        let bottom = (c.y + c.height).min(bounds.y + bounds.height);
                        Frame { x: left, y: top, width: (right - left).max(0.), height: (bottom - top).max(0.) }
                    }));
                }
                Effect::Transform(t) => transform = t.then(transform),
                _ => {}
            }
        }
        i += 1;
    }
    clip.and_then(|c| transform.inverse().map(|inv| inv.bounds(c)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Align;

    #[test]
    fn field_label_tracks_animated_control_frame() {
        let base = Frame { x: 70., y: 20., width: 200., height: 30. };
        let area = Frame { x: 78., y: 20., width: 184., height: 30. };
        let animated = Frame { x: 40., y: 20., width: 230., height: 30. };
        let mut display = Display::default();
        display.layers.push(DisplayLayer {
            element: 1,
            instance: 5,
            frame: base,
            clip: base,
            opacity: 1.,
            ops: 0,
        });
        display.ops.push(Op::Text { frame: area, color: [1.; 4], align: Align::Start });
        let mut scene = Scene::default();
        scene.commands.push(Command {
            element: 1,
            instance: 5,
            step: Step::Control { kind: Kind::TextField, frame: animated },
        });
        let labels = FieldLabels::read(&scene, &display).unwrap();
        assert_eq!(
            labels.at(5, animated),
            Some(Op::Text {
                frame: Frame { x: 48., y: 20., width: 214., height: 30. },
                color: [1.; 4],
                align: Align::Start,
            })
        );
        assert_eq!(
            labels.at(5, base),
            Some(Op::Text { frame: area, color: [1.; 4], align: Align::Start })
        );
    }

    #[test]
    fn visible_clip_clips_through_viewport_and_transform_skipping_siblings() {
        use loom_runtime::display::{Affine, Shell};
        let display = Display::default();
        let mut scene = Scene::default();
        let viewport = Frame { x: 10., y: 20., width: 200., height: 100. };
        let sibling = Frame { x: 0., y: 0., width: 10., height: 10. };
        let text_frame = Frame { x: 0., y: 0., width: 180., height: 1500. };
        scene.commands.push(Command {
            element: 1,
            instance: 1,
            step: Step::Group {
                effect: Effect::Viewport(Shell { frame: viewport, radii: [0.; 4], smooth: false }),
                end: 5,
            },
        });
        scene.commands.push(Command {
            element: 2,
            instance: 2,
            step: Step::Group {
                effect: Effect::Clip(Shell { frame: sibling, radii: [0.; 4], smooth: false }),
                end: 3,
            },
        });
        scene.commands.push(Command {
            element: 3,
            instance: 3,
            step: Step::Content(Op::Text { frame: sibling, color: [0.; 4], align: Align::Start }),
        });
        scene.commands.push(Command {
            element: 4,
            instance: 4,
            step: Step::Group { effect: Effect::Transform(Affine::moved(0., -900.)), end: 5 },
        });
        scene.commands.push(Command {
            element: 5,
            instance: 5,
            step: Step::Content(Op::Text { frame: text_frame, color: [0., 0., 0., 1.], align: Align::Start }),
        });
        assert_eq!(
            visible_clip_in(&scene, &display, 4),
            Some(Frame { x: 10., y: 920., width: 200., height: 100. })
        );
    }
}
