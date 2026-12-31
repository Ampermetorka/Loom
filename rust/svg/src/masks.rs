use std::rc::Rc;

use crate::attributes::Name;
use crate::build::Builder;
use crate::geometry::{Rect, Transform, max, min};
use crate::gradients::box_fraction;
use crate::style::{Style, keyword};
use crate::vector::{Clip, Gradient, Node, Paint, Verb};
use crate::{Error, error, text};

#[derive(Clone)]
pub(crate) struct Leaf {
    pub node: Node,
    pub index: usize,
    pub transform: Transform,
    pub opacity: f32,
    pub clips: Rc<[(i32, Transform)]>,
    pub has_effect: bool,
}

#[derive(Clone, Copy)]
struct Value {
    alpha: bool,
    linear: bool,
}

impl Value {
    fn of(self, color: u32) -> f64 {
        self.light(color) * f64::from(color & 0xff) / 255.0
    }

    fn light(self, color: u32) -> f64 {
        if self.alpha {
            return 1.0;
        }
        let channel = |shift: u32| {
            let v = f64::from(color >> shift & 0xff) / 255.0;
            if !self.linear {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2125 * channel(24) + 0.7154 * channel(16) + 0.0721 * channel(8)
    }
}

fn flat(t: Transform) -> bool {
    let size = t.determinant().abs();
    size.is_nan() || size <= 1e-12
}

impl<'a> Builder<'a> {
    pub fn mask_reference(&mut self, raw: &str) -> Option<usize> {
        let value = text::trimmed_lines(raw);
        let lower = text::lowercased(value);
        if lower == "none" {
            return None;
        }
        let closes_at_end = text::starts_with(&lower, "url(")
            && crate::clips::url_close(value, text::offset(value, 4))
                .is_some_and(|at| at + 1 == value.len());
        if !closes_at_end {
            self.warn(format!(
                "mask takes only url(#id); {} is ignored",
                text::prefix(value, 32)
            ));
            return None;
        }
        let Some(target) = self.reference(Some(value), "mask") else {
            if text::contains_char(&lower, '#') {
                self.warn("missing mask reference");
            }
            return None;
        };
        if !self.expands_paints {
            self.warn("masks need more than the limits allow and are ignored");
            return None;
        }
        self.has_expanded_paints = true;
        Some(target)
    }

    pub fn apply_mask(
        &mut self,
        target: usize,
        start: usize,
        space: Transform,
        mode: Option<String>,
    ) -> Result<(), Error> {
        if self.c.nodes.len() <= start {
            return Ok(());
        }
        self.steps += self.c.nodes.len() - start;
        if self.expanding.contains(&target) {
            self.note("a mask cycle is ignored");
            return Ok(());
        }
        if self.use_depth >= self.limits.max_use_depth {
            return error(format!(
                "masks nested deeper than {}",
                self.limits.max_use_depth
            ));
        }
        if flat(space) {
            return Ok(());
        }
        let p = self.props(target);
        let content = self.leaves(start)?;
        let back = space.inverted();
        let boxes = self.outline_boxes(&content, back);
        let Some(&first) = boxes.first() else {
            return Ok(());
        };
        let b = boxes[1..].iter().fold(first, |all, &next| all.union(next));
        let boxed = p.named("maskUnits") != Some("userSpaceOnUse");
        let content_boxed = p.named("maskContentUnits") == Some("objectBoundingBox");
        if !(min(b.width(), b.height()) > max(b.width(), b.height()) * 1e-6
            || (!boxed && !content_boxed))
        {
            self.c.nodes.truncate(start);
            return Ok(());
        }
        let side = |name: &str, fallback: &str, axis: usize, whole: f64| {
            let raw = p.named(name).unwrap_or(fallback);
            if !boxed {
                return self
                    .length(raw, axis)
                    .or_else(|| self.length(fallback, axis))
                    .unwrap_or(0.0);
            }
            box_fraction(raw)
                .or_else(|| box_fraction(fallback))
                .unwrap_or(0.0)
                * whole
        };
        let region = Rect::new(
            side("x", "-10%", 0, b.width()) + if boxed { b.min_x() } else { 0.0 },
            side("y", "-10%", 1, b.height()) + if boxed { b.min_y() } else { 0.0 },
            side("width", "120%", 0, b.width()),
            side("height", "120%", 1, b.height()),
        );
        let to_outer = if content_boxed {
            Transform::new(b.width(), 0.0, 0.0, b.height(), b.min_x(), b.min_y()).then(space)
        } else {
            space
        };
        let Some(shapes) = self.mask_shapes(target, to_outer, content_boxed)? else {
            self.warn("a mask with something that is ignored is left out");
            return Ok(());
        };
        let kind = mode.or_else(|| p.named("mask-type").map(keyword));
        let value = Value {
            alpha: kind.as_deref() == Some("alpha"),
            linear: self.interpolates_in_linear_rgb(target),
        };
        let drawn = if region.width() > 0.0 && region.height() > 0.0 {
            self.cover(start, &content, &shapes, value, region, space)?
        } else {
            Some(false)
        };
        let Some(drawn) = drawn else {
            self.warn("a mask of anything but plain shapes is ignored");
            return Ok(());
        };
        if !drawn {
            self.c.nodes.truncate(start);
            return Ok(());
        }
        self.clip_contents(start, region, space)?;
        if let Some(outer) = p.get(Name::Mask).and_then(|raw| self.mask_reference(raw)) {
            self.expanding.insert(target);
            self.use_depth += 1;
            let mode = self.mask_mode(target);
            let result = self.apply_mask(outer, start, space, mode);
            self.expanding.remove(&target);
            self.use_depth -= 1;
            result?;
        }
        Ok(())
    }

    pub fn outline_boxes(&self, leaves: &[Leaf], transform: Transform) -> Vec<Rect> {
        let mut boxes = Vec::new();
        let mut measured = None;
        for leaf in leaves {
            let Some(&window) = leaf
                .clips
                .iter()
                .find(|(index, _)| self.pattern_windows.get(*index as usize) == Some(&true))
            else {
                boxes.push(
                    self.c
                        .outline_box(&leaf.node, leaf.transform.then(transform)),
                );
                continue;
            };
            if measured == Some(window) {
                continue;
            }
            measured = Some(window);
            let node = &self.c.clip_nodes[self.c.clips[window.0 as usize].start as usize];
            boxes.push(self.c.outline_box(node, window.1.then(transform)));
        }
        boxes
    }

    pub fn content_box(&self, start: usize) -> Result<(Rect, Rect), Error> {
        let content = self.leaves(start)?;
        let Some(&first) = self
            .outline_boxes(&content[..content.len().min(1)], Transform::IDENTITY)
            .first()
        else {
            return Ok((Rect::ZERO, Rect::ZERO));
        };
        let outline = self
            .outline_boxes(&content, Transform::IDENTITY)
            .into_iter()
            .fold(first, |all, next| all.union(next));
        let edge = content
            .iter()
            .map(|leaf| {
                if leaf.node.stroke.is_none() {
                    return 0.0;
                }
                let t = leaf.transform;
                let scale = max(t.a.hypot(t.b), t.c.hypot(t.d));
                f64::from(leaf.node.stroke_width) / 2.0 * scale
            })
            .reduce(max)
            .unwrap_or(0.0);
        Ok((outline, outline.inset(-edge, -edge)))
    }

    pub fn mask_mode(&mut self, e: usize) -> Option<String> {
        if self.tree[e].attrs.others.contains_key("mask-mode") {
            self.warn("mask-mode is only read from the style attribute");
            return None;
        }
        let p = self.props(e);
        let modes: Vec<String> = text::split_on(p.named("mask-mode")?, ',')
            .into_iter()
            .map(keyword)
            .collect();
        if !modes
            .iter()
            .all(|m| matches!(m.as_str(), "alpha" | "luminance" | "match-source"))
        {
            return None;
        }
        modes.into_iter().next().filter(|m| m != "match-source")
    }

    fn mask_shapes(
        &mut self,
        target: usize,
        transform: Transform,
        boxed: bool,
    ) -> Result<Option<Vec<Leaf>>, Error> {
        let outer = (
            self.viewport,
            self.font_size,
            self.context_paints.clone(),
            self.marker_context,
            self.box_clip_depth,
        );
        let first = self.c.nodes.len();
        self.expanding.insert(target);
        self.use_depth += 1;
        if boxed {
            self.viewport = (1.0, 1.0);
        }
        (
            self.context_paints,
            self.marker_context,
            self.box_clip_depth,
        ) = (None, None, 0);
        let style: Style = self.inherited_style(target);
        let before = self.losses;
        let result = self.tree[target]
            .children
            .clone()
            .into_iter()
            .try_for_each(|child| {
                self.element(child, false, &style, transform, Transform::IDENTITY)
            })
            .and_then(|()| self.leaves(first))
            .map(|shapes| {
                self.c.nodes.truncate(first);
                (self.losses == before).then_some(shapes)
            });
        (
            self.viewport,
            self.font_size,
            self.context_paints,
            self.marker_context,
            self.box_clip_depth,
        ) = outer;
        self.expanding.remove(&target);
        self.use_depth -= 1;
        result
    }

    fn leaves(&self, start: usize) -> Result<Vec<Leaf>, Error> {
        struct Group {
            end: usize,
            transform: Transform,
            opacity: f32,
            clips: Rc<[(i32, Transform)]>,
            has_effect: bool,
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut out = Vec::with_capacity(self.c.nodes.len().saturating_sub(start));
        let none: Rc<[(i32, Transform)]> = Rc::from([]);
        for (index, node) in self.c.nodes.iter().enumerate().skip(start) {
            while groups.last().is_some_and(|g| g.end <= index) {
                groups.pop();
            }
            let last = groups.last();
            let transform = self
                .c
                .transform(node.transform)
                .then(last.map_or(Transform::IDENTITY, |g| g.transform));
            let opacity = node.opacity * last.map_or(1.0, |g| g.opacity);
            let mut clips = last.map_or_else(|| none.clone(), |g| g.clips.clone());
            if node.clip >= 0 {
                clips = clips
                    .iter()
                    .copied()
                    .chain([(node.clip, transform)])
                    .collect();
            }
            if node.group && groups.len() >= self.limits.max_depth {
                return error("drawing nested too deeply");
            }
            let has_effect = node.effect >= 0 || last.is_some_and(|g| g.has_effect);
            if node.group {
                groups.push(Group {
                    end: node.end as usize,
                    transform,
                    opacity,
                    clips,
                    has_effect,
                });
            } else {
                out.push(Leaf {
                    node: *node,
                    index,
                    transform,
                    opacity,
                    clips,
                    has_effect,
                });
            }
        }
        Ok(out)
    }

    fn cover(
        &mut self,
        start: usize,
        content: &[Leaf],
        shapes: &[Leaf],
        value: Value,
        region: Rect,
        space: Transform,
    ) -> Result<Option<bool>, Error> {
        let mut parts: Vec<&Leaf> = Vec::new();
        let mut holes: Vec<Node> = Vec::new();
        let mut amount = 0.0;
        for shape in shapes {
            if !shape.node.stroke.is_none()
                || shape.has_effect
                || !shape
                    .clips
                    .iter()
                    .all(|&(index, _)| self.c.clips[index as usize].user_space)
            {
                return Ok(None);
            }
            let (light, opacity) = match shape.node.fill {
                Paint::None => continue,
                Paint::Current => {
                    if !value.alpha {
                        return Ok(None);
                    }
                    (1.0, 1.0)
                }
                Paint::Color(color) => (value.light(color), f64::from(color & 0xff) / 255.0),
                Paint::Gradient(index) => {
                    if shapes.len() != 1 {
                        return Ok(None);
                    }
                    let gradient = self.c.gradients[index as usize].clone();
                    return self.fade(start, content, gradient, shape, value);
                }
            };
            let alpha = opacity * f64::from(shape.opacity * shape.node.fill_opacity);
            let strength = light * alpha;
            if alpha < 0.002 || (strength < 0.002 && parts.is_empty()) {
                continue;
            }
            if strength < 0.002 {
                self.spend_visit(16)?;
                self.steps += 1024;
                if !(alpha > 0.998
                    && shape.clips.is_empty()
                    && holes.len() < self.limits.max_depth / 4)
                {
                    return Ok(None);
                }
                let Some(hole) = self.hole(shape, region, space) else {
                    return Ok(None);
                };
                holes.push(hole);
                continue;
            }
            if !(holes.is_empty()
                && (parts.is_empty() || ((strength - amount).abs() < 0.002 && strength > 0.998)))
            {
                return Ok(None);
            }
            amount = strength;
            parts.push(shape);
        }
        if !(parts.len() == 1 || parts.iter().all(|p| p.clips.is_empty())) {
            return Ok(None);
        }
        if parts.is_empty() {
            return Ok(Some(false));
        }
        self.cut(
            start,
            &parts,
            if amount > 0.998 { 1.0 } else { amount as f32 },
        )?;
        for hole in holes {
            self.spend()?;
            let from = self.c.clip_nodes.len() as i32;
            let clip = Clip {
                start: from,
                end: from + 1,
                ..Clip::default()
            };
            self.c.clip_nodes.push(Node {
                end: from + 1,
                ..hole
            });
            let clip = self.add_clip(clip)?;
            self.cover_group(start, clip, 1.0)?;
        }
        Ok(Some(true))
    }

    fn hole(&mut self, shape: &Leaf, region: Rect, space: Transform) -> Option<Node> {
        let t = shape.transform;
        if !(shape.node.even_odd || self.c.is_simple(&shape.node)) || flat(t) {
            return None;
        }
        let around = region.inset(-region.width(), -region.height());
        let back = space.then(t.inverted());
        let corners = [
            (around.min_x(), around.min_y()),
            (around.max_x(), around.min_y()),
            (around.max_x(), around.max_y()),
            (around.min_x(), around.max_y()),
        ];
        let mut node = Node {
            verb_start: self.c.verbs.len() as i32,
            point_start: self.c.points.len() as i32,
            even_odd: true,
            ..Node::default()
        };
        node.transform = self.add_transform(t);
        self.c
            .verbs
            .extend([Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close].map(|v| v as u8));
        for (x, y) in corners {
            let (x, y) = back.point(x, y);
            self.c.points.extend([x as f32, y as f32]);
        }
        let mut count = 0;
        self.c.steps(&shape.node, |_, points| count += points.len());
        self.c.verbs.extend_from_within(shape.node.verbs());
        let from = shape.node.point_start as usize;
        self.c.points.extend_from_within(from..from + count);
        node.verb_count = self.c.verbs.len() as i32 - node.verb_start;
        Some(node)
    }

    fn cut(&mut self, start: usize, parts: &[&Leaf], opacity: f32) -> Result<(), Error> {
        let mut clip = Clip {
            start: self.c.clip_nodes.len() as i32,
            ..Clip::default()
        };
        for part in parts {
            self.spend()?;
            let mut node = Node {
                end: self.c.clip_nodes.len() as i32 + 1,
                ..Node::default()
            };
            node.transform = self.add_transform(part.transform);
            (
                node.verb_start,
                node.verb_count,
                node.point_start,
                node.even_odd,
            ) = (
                part.node.verb_start,
                part.node.verb_count,
                part.node.point_start,
                part.node.even_odd,
            );
            self.c.clip_nodes.push(node);
        }
        clip.end = self.c.clip_nodes.len() as i32;
        let clip = self.add_clip(clip)?;
        self.cover_group(start, clip, opacity)?;
        if let [only] = parts {
            for &(index, transform) in only.clips.iter() {
                let mut moved = self.c.clips[index as usize];
                moved.transform =
                    self.add_transform(self.c.transform(moved.transform).then(transform));
                let moved = self.add_clip(moved)?;
                self.cover_group(start, moved, 1.0)?;
            }
        }
        Ok(())
    }

    fn cover_group(&mut self, start: usize, clip: i32, opacity: f32) -> Result<(), Error> {
        self.spend()?;
        self.wrap(
            start,
            Node {
                clip,
                opacity,
                ..Node::group()
            },
        );
        Ok(())
    }

    fn fade(
        &mut self,
        start: usize,
        content: &[Leaf],
        gradient: Gradient,
        shape: &Leaf,
        value: Value,
    ) -> Result<Option<bool>, Error> {
        let [drawn] = content else { return Ok(None) };
        if drawn.has_effect || drawn.node.fill.is_none() == drawn.node.stroke.is_none() {
            return Ok(None);
        }
        let Paint::Color(color) = (if drawn.node.fill.is_none() {
            drawn.node.stroke
        } else {
            drawn.node.fill
        }) else {
            return Ok(None);
        };
        if flat(drawn.transform) {
            return Ok(None);
        }
        let mut placement = self.c.transform(gradient.transform);
        let mut faded = gradient;
        if !faded.user_space {
            let b = self.c.outline_box(&shape.node, Transform::IDENTITY);
            if !(b.width() > 0.0 && b.height() > 0.0) {
                return Ok(Some(false));
            }
            placement = placement.then(Transform::new(
                b.width(),
                0.0,
                0.0,
                b.height(),
                b.min_x(),
                b.min_y(),
            ));
        }
        placement = placement
            .then(shape.transform)
            .then(drawn.transform.inverted());
        faded.user_space = true;
        faded.transform = self.add_transform(placement);
        if faded.transform < 0 && !placement.is_identity() {
            return Ok(None);
        }
        let middle = |a: u32, b: u32| {
            [24, 16, 8, 0].iter().fold(0, |mixed, shift| {
                mixed | ((a >> shift & 0xff) + (b >> shift & 0xff)).div_ceil(2) << shift
            })
        };
        let straight = |a: u32, b: u32, m: u32| {
            (value.of(a) + value.of(b) - 2.0 * value.of(m)).abs() <= 4.0 / 255.0
        };
        self.add_stops(&mut faded, middle, straight);
        let strength = f64::from(color & 0xff) * f64::from(shape.opacity * shape.node.fill_opacity);
        for stop in &mut faded.colors {
            let alpha = (value.of(*stop) * strength).round();
            *stop = color & 0xffff_ff00 | max(0.0, min(255.0, alpha)) as u32;
        }
        if self.c.gradients.len() >= self.limits.max_gradients {
            return error(format!("more than {} gradients", self.limits.max_gradients));
        }
        self.c.gradients.push(faded);
        let paint = Paint::Gradient(self.c.gradients.len() as i32 - 1);
        let node = &mut self.c.nodes[drawn.index];
        if drawn.node.fill.is_none() {
            node.stroke = paint;
        } else {
            node.fill = paint;
        }
        self.cut(start, &[shape], 1.0)?;
        Ok(Some(true))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Limits, compile};

    fn compile_mask(mask: &str) -> (bool, Vec<String>) {
        let svg = format!(
            concat!(
                r#"<svg viewBox="0 0 20 20"><defs>"#,
                r#"<mask id="m)1"><rect width="20" height="20" fill="white" fill-opacity="0.5"/></mask>"#,
                r#"<mask id="m(1"><rect width="20" height="20" fill="white" fill-opacity="0.5"/></mask>"#,
                r#"<mask id="m1"><rect width="20" height="20" fill="white" fill-opacity="0.5"/></mask>"#,
                r#"</defs><rect width="10" height="10" fill="red" mask={}/></svg>"#
            ),
            mask
        );
        let compiled = compile(&svg, &Limits::APP).unwrap();
        let masked = compiled.vector.nodes.iter().any(|n| n.group && n.clip >= 0);
        (masked, compiled.warnings)
    }

    #[test]
    fn quoted_mask_urls_resolve_with_parentheses() {
        for mask in [
            r##"'url("#m)1")'"##,
            r##""url('#m)1')""##,
            r##"'url(  "#m)1"  )'"##,
            r##"'url("#m(1")'"##,
            r##""url('#m(1')""##,
            r##"'URL("#m)1")'"##,
        ] {
            let (masked, warnings) = compile_mask(mask);
            assert!(masked, "{mask}: {warnings:?}");
            assert!(warnings.is_empty(), "{mask}: {warnings:?}");
        }
    }

    #[test]
    fn malformed_and_trailing_mask_urls_are_rejected() {
        for mask in [
            r##"'url("#m)1") extra'"##,
            r##"'url("#m1") extra'"##,
            r##"'url("#m1)'"##,
            r##"'url(#m(1))'"##,
        ] {
            let (masked, warnings) = compile_mask(mask);
            assert!(!masked, "{mask}: {warnings:?}");
            assert!(!warnings.is_empty(), "{mask}");
        }
    }
}
