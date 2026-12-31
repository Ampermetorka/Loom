use super::{VectorEffectBudget, VectorNode, VectorPicture, VectorStroke, VectorTransform, affine, coordinate_count};
use crate::{Frame, drawing::Join, geometry::Affine, list::{Error, MAX_GROUP_DEPTH}};

pub fn effect_transform(t: Affine) -> VectorTransform {
    VectorTransform {
        a: t.a,
        b: t.b,
        c: t.c,
        d: t.d,
        tx: 0.,
        ty: 0.,
    }
}

pub fn union_frame(a: Option<Frame>, b: Option<Frame>) -> Option<Frame> {
    let (Some(a), Some(b)) = (a, b) else {
        return a.or(b);
    };
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Some(Frame {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    })
}

fn expand_frame(frame: Frame, by: f64) -> Frame {
    Frame {
        x: frame.x - by,
        y: frame.y - by,
        width: frame.width + 2. * by,
        height: frame.height + 2. * by,
    }
}

fn stroke_reach(n: &VectorNode, t: Affine, stroke: Option<VectorStroke<'_>>, unit: f64) -> f64 {
    if !n.is_stroked() {
        return 0.;
    }
    let mitered = stroke.and_then(|s| s.join).map_or(n.join == 0, |j| j == Join::Miter);
    let width = stroke
        .and_then(|s| s.width)
        .map_or(f64::from(n.stroke_width) * t.magnitude(), |w| w * unit);
    let limit = if mitered { f64::from(n.miter) } else { 1. }.max(std::f64::consts::SQRT_2);
    width / 2. * limit
}

pub fn node_verbs_points<'a>(
    source: &'a VectorPicture<'_>,
    points: &'a [f32],
    node: &VectorNode,
) -> Result<(&'a [u8], &'a [f32]), Error> {
    let start = node.verb_start as usize;
    let count = node.verb_count as usize;
    let verbs = source.verbs.get(start..start + count).ok_or(Error::Index)?;
    let pstart = node.point_start as usize;
    let pcount = coordinate_count(verbs)?;
    let pts = points.get(pstart..pstart + pcount).ok_or(Error::Index)?;
    Ok((verbs, pts))
}

pub fn painted_area(
    source: &VectorPicture<'_>,
    index: usize,
    t: Affine,
    stroke: Option<VectorStroke<'_>>,
    unit: f64,
    depth: usize,
) -> Result<Option<Frame>, Error> {
    if depth > MAX_GROUP_DEPTH {
        return Err(Error::Limit);
    }
    let n = source.nodes.get(index).ok_or(Error::Index)?;
    if !n.is_group {
        let verbs = source.verbs.get(n.verb_start as usize..)
            .and_then(|v| v.get(..n.verb_count as usize)).ok_or(Error::Index)?;
        let values = source.points.range(n.point_start as usize, coordinate_count(verbs)?).ok_or(Error::Index)?;
        let pairs = values.clone().step_by(2).zip(values.skip(1).step_by(2)).map(|(x, y)| [x, y]);
        let Some(bounds) = crate::extent::transformed_bounds(verbs, pairs, t, false)? else {
            return Ok(None);
        };
        let edge = stroke_reach(n, t, stroke, unit);
        return Ok(Some(expand_frame(bounds, edge)));
    }
    let mut area = None;
    let mut child = index + 1;
    let end = (n.end as usize).min(source.nodes.len());
    while child < end {
        let next = source.nodes[child];
        let local = affine(source, next.transform).then(t);
        area = union_frame(
            area,
            painted_area(source, child, local, stroke, unit, depth + 1)?,
        );
        child = (child + 1).max(next.end as usize);
    }
    let Some(area) = area else {
        return Ok(None);
    };
    if n.effect >= 0 {
        let effect = source.effects.get(n.effect as usize).ok_or(Error::Index)?;
        let reach = f64::from(effect.reach(&effect_transform(t)));
        return Ok(Some(expand_frame(area, reach)));
    }
    Ok(Some(area))
}

fn effect_reach(source: &VectorPicture<'_>, index: usize, t: Affine, depth: usize) -> Result<f64, Error> {
    if depth > MAX_GROUP_DEPTH {
        return Err(Error::Limit);
    }
    let n = source.nodes.get(index).ok_or(Error::Index)?;
    if !n.is_group {
        return Ok(0.);
    }
    let mut inner = 0.0_f64;
    let mut child = index + 1;
    let end = (n.end as usize).min(source.nodes.len());
    while child < end {
        let next = source.nodes[child];
        let local = affine(source, next.transform).then(t);
        inner = inner.max(effect_reach(source, child, local, depth + 1)?);
        child = (child + 1).max(next.end as usize);
    }
    let own = if n.effect >= 0 {
        f64::from(source.effects.get(n.effect as usize).ok_or(Error::Index)?.reach(&effect_transform(t)))
    } else {
        0.
    };
    Ok(inner + own)
}

fn clamp_margin(wanted: f64, width: u32, height: u32) -> u32 {
    let w = f64::from(width);
    let h = f64::from(height);
    let longer = w.max(h);
    let half = (w + h) / 2.;
    let room = VectorEffectBudget::LARGEST_GROUP as f64 - w * h;
    if wanted <= 0. || room <= 0. || !wanted.is_finite() {
        return 0;
    }
    let fitting = ((half * half + room).sqrt() - half) / 2.;
    wanted
        .ceil()
        .min(longer.max(64.))
        .min(fitting)
        .min((4096. - longer) / 2.)
        .max(0.) as u32
}

pub fn effect_margin(
    source: &VectorPicture<'_>,
    width: u32,
    height: u32,
    inside: Affine,
) -> Result<u32, Error> {
    if source.effects.is_empty() {
        return Ok(0);
    }
    let frame_w = f64::from(width);
    let frame_h = f64::from(height);
    let mut margin = 0.0_f64;
    fn visit(
        source: &VectorPicture<'_>,
            index: usize,
        at: Affine,
        frame_w: f64,
        frame_h: f64,
        margin: &mut f64,
        depth: usize,
    ) -> Result<(), Error> {
        if depth > MAX_GROUP_DEPTH {
            return Err(Error::Limit);
        }
        let n = source.nodes.get(index).ok_or(Error::Index)?;
        if !n.is_group {
            return Ok(());
        }
        if n.effect >= 0 {
            if let Some(area) = painted_area(source, index, at, None, 1., depth)? {
                let across = (-area.x).max(area.x + area.width - frame_w);
                let down = (-area.y).max(area.y + area.height - frame_h);
                let reach = effect_reach(source, index, at, depth)?;
                *margin = margin.max(reach.min(across.max(down)));
            }
            return Ok(());
        }
        let mut child = index + 1;
        let end = (n.end as usize).min(source.nodes.len());
        while child < end {
            let next = source.nodes[child];
            visit(
                source,
                child,
                affine(source, next.transform).then(at),
                frame_w,
                frame_h,
                margin,
                depth + 1,
            )?;
            child = (child + 1).max(next.end as usize);
        }
        Ok(())
    }
    let mut child = 0;
    while child < source.nodes.len() {
        let next = source.nodes[child];
        visit(
            source,
            child,
            affine(source, next.transform).then(inside),
            frame_w,
            frame_h,
            &mut margin,
            0,
        )?;
        child = (child + 1).max(next.end as usize);
    }
    Ok(clamp_margin(margin, width, height))
}

#[test]
fn effect_margin_fits_the_picture_and_group_limits() {
    assert_eq!(clamp_margin(1024., 40, 40), 64);
    assert_eq!(clamp_margin(130.2, 192, 177), 131);
    assert_eq!(clamp_margin(0., 40, 40), 0);
    assert_eq!(clamp_margin(9., 2900, 2900), 0);
    let limit = VectorEffectBudget::LARGEST_GROUP as u32;
    for (w, h) in [(1500, 1500), (1700, 1700), (2000, 2000), (4000, 900), (4096, 10), (2048, 2047)] {
        let m = clamp_margin(1024., w, h);
        assert!((w + 2 * m) * (h + 2 * m) <= limit.max(w * h));
        if w * h > limit {
            assert_eq!(m, 0);
        }
        assert!(w.max(h) + 2 * m <= 4096);
    }
}

#[test]
fn stroke_reach_uses_miter_limit_and_diagonal_minimum() {
    use crate::vector::VectorPaint;

    let diagonal = 2.0_f64.sqrt();
    for (stroke_width, miter, join, expected) in [
        (6., 5., Join::Miter, 15.),
        (6., 5., Join::Round, 3. * diagonal),
        (4., 1., Join::Miter, 2. * diagonal),
    ] {
        let node = VectorNode {
            stroke: VectorPaint::Current,
            stroke_width,
            join: join as u8,
            miter,
            ..VectorNode::default()
        };
        let reach = stroke_reach(&node, Affine::IDENTITY, None, 1.);
        assert!((reach - expected).abs() <= 1e-12, "{reach} != {expected}");
    }
}
