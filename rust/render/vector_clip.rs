use super::{Affine, Batch, Error, TextClip, host, packed, placement, stage};
use host::drawing::{
    loom_drawing_begin, loom_drawing_clip, loom_drawing_close_group, loom_drawing_end,
    loom_drawing_fill, loom_drawing_open_group, loom_drawing_paint,
};
use loom_render::{
    Frame,
    vector::{VectorDrawing, VectorNode, VectorPaint, VectorPicture, VectorStroke, affine, fit},
};
use std::hash::{Hash, Hasher};

pub(super) fn push(frame: Frame, exact: Option<Affine>) -> Option<TextClip> {
    let t = exact.unwrap_or(Affine::IDENTITY);
    if !t.straight() {
        return None;
    }
    let [x, y, width, height] = placement(t.bounds(frame));
    host::loom_clip_push(x, y, width, height);
    Some(TextClip)
}

pub(super) fn prepare<'a>(
    batch: &mut Batch<'_>,
    sources: &'a [VectorPicture<'_>],
    trust: loom_render::list::Trust,
    op: super::Op,
    stroke: VectorStroke,
    opacity: f64,
    exact: Option<Affine>,
) -> Result<Option<VectorDrawing<'a>>, Error> {
    let super::Op::Vector { frame, picture, color, tint } = op else {
        return Err(Error::Resource);
    };
    let build = || VectorDrawing::stroked(sources, op, trust, stroke);
    let source = sources.get(picture as usize).ok_or(Error::Index)?;
    let outer = exact.unwrap_or(Affine::IDENTITY);
    let area = outer.bounds(frame);
    if !outer.straight() || !outer.is_finite() || area.width <= 0. || area.height <= 0. {
        return build().map(Some);
    }
    let scale = stage(|s| f64::from(s.scale));
    let k = scale
        .min(4095. / area.width.max(area.height))
        .min(((1 << 23) as f64 / (area.width * area.height)).sqrt());
    let axis = |start: f64, length: f64| {
        let start = (start * k * 4.).round() / 4.;
        let size = (start - start.floor() + length * k - 0.01).ceil().max(1.) as u32;
        ((start.floor() / k) as f32, (size as f64 / k) as f32, size, start - start.floor())
    };
    let (x, w, width, dx) = axis(area.x, area.width);
    let (y, h, height, dy) = axis(area.y, area.height);
    let at = fit(source, frame).then(outer).then(Affine {
        a: k, d: k, tx: dx - area.x * k, ty: dy - area.y * k, ..Affine::IDENTITY
    });
    let tint = tint.map(|v| packed(v, 1.));
    let mut key = std::hash::DefaultHasher::new();
    if let Some(revision) = batch.vector_revision {
        (revision, std::ptr::from_ref(source), picture, trust as u8).hash(&mut key);
    } else {
        source.encode().hash(&mut key);
    }
    [at.a, at.b, at.c, at.d, at.tx, at.ty].map(f64::to_bits).hash(&mut key);
    (width, height, packed(color, 1.), tint).hash(&mut key);
    let key = key.finish();
    let paint = || loom_drawing_paint(key, x, y, w, h, x, y, w, h, 0., 0., 0., 0., opacity as f32);
    if paint() {
        batch.spend(source.nodes.len())?;
        return Ok(None);
    }
    let plan = build();
    let needs_picture = match &plan {
        Ok(v) => v.list().layers.iter().any(|l| matches!(l, loom_render::list::Layer::Opacity(_))),
        Err(Error::Effect) => true,
        _ => false,
    };
    if !needs_picture
        || source.nodes.iter().any(|n| {
            n.effect >= 0 || n.is_stroked() || matches!(n.fill, VectorPaint::Gradient(_))
        })
        || source.clips.iter().any(|clip| !clip.is_user_space)
    {
        return plan.map(Some);
    }
    batch.spend(source.nodes.len())?;
    for n in source.nodes.iter().filter(|n| n.clip >= 0) {
        let clip = source.clips[n.clip as usize];
        for shape in &source.clip_nodes[clip.start as usize..clip.end as usize] {
            batch.spend(1 + shape.verb_count as usize)?;
        }
    }
    if !loom_drawing_begin(width, height) {
        return plan.map(Some);
    }
    let points: Vec<_> = source.points.iter().collect();
    let trace = |n: &VectorNode, t: Affine| {
        let start = n.verb_start as usize;
        host::loom_path_begin();
        host::loom_path_trace(
            (&source.verbs[start..start + n.verb_count as usize]).into(),
            (&points[n.point_start as usize..]).into(),
            host::LoomPathPlace { a: t.a, b: t.b, c: t.c, d: t.d, tx: t.tx, ty: t.ty },
        );
    };
    let mut stack: Vec<(usize, Affine, bool)> = Vec::new();
    for (i, n) in source.nodes.iter().enumerate() {
        let parent = stack.last().map_or(at, |&(_, t, _)| t);
        let t = affine(source, n.transform).then(parent);
        let clipped = n.clip >= 0;
        if clipped {
            let clip = source.clips[n.clip as usize];
            let place = affine(source, clip.transform).then(t);
            let shapes = &source.clip_nodes[clip.start as usize..clip.end as usize];
            for shape in shapes {
                trace(shape, affine(source, shape.transform).then(place));
                loom_drawing_clip(shape.is_even_odd);
            }
        }
        let fades = n.is_group && n.opacity < 1.;
        if fades || clipped {
            loom_drawing_open_group(if fades { n.opacity } else { 1. }, clipped);
        }
        stack.push((n.end as usize, t, fades || clipped));
        if !n.is_group && n.fill != VectorPaint::None {
            let ink = match n.fill {
                VectorPaint::Color(c) => c.to_be_bytes().map(|v| f64::from(v) / 255.),
                _ => color,
            };
            trace(n, t);
            loom_drawing_fill(packed(ink, f64::from(n.opacity) * f64::from(n.fill_opacity)), n.is_even_odd);
        }
        while stack.last().is_some_and(|&(end, _, _)| end == i + 1) {
            if let Some((_, _, true)) = stack.pop() {
                loom_drawing_close_group();
            }
        }
    }
    if loom_drawing_end(key, tint.unwrap_or(0)) && paint() {
        Ok(None)
    } else {
        plan.map(Some)
    }
}
