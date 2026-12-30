#![forbid(unsafe_code)]

use crate::{DONE, FAILED, LoomBridgeAnswer, REFUSED_ANSWER, bytes, find, keep, with};
use loom_vectors::{
    effect_pixels::apply,
    geometry::Transform,
    table::{self, Entry, MAX_ENTRIES, Scaling, TableIndex, is_valid_name, scaling_of_svg},
    text_path::{Cluster, TextPath},
    vector::{Clip, Floats, Gradient, Limits, Node, Paint, Picture, word_digest},
    vector_effect::{VectorEffect, VectorEffectBudget, VectorShadow},
};

use loom_render::stroke::{Stroke, StrokeOutlines, Trim};
use std::{ops::Range, sync::Mutex};

#[repr(C)]
pub struct StrokePart {
    verb: usize,
    count: usize,
    point: usize,
    start: f64,
    end: f64,
    phase: f64,
    scale: f64,
}

#[repr(C)]
#[derive(Default)]
pub struct StrokeSize {
    verbs: usize,
    points: usize,
    cached: usize,
    complete: bool,
}

#[derive(Default)]
struct Tracer {
    outlines: StrokeOutlines,
    path: Stroke,
}

pub(crate) fn new_tracer() -> LoomBridgeAnswer {
    keep(|_| StrokeOutlines::CAPACITY, || Some(Mutex::new(Tracer::default())))
}

pub(crate) fn stroke_box(id: u64, frame: loom_render::Frame, inset: f64, corners: [f64; 4], verbs: &mut [u8], points: &mut [f32]) -> Option<usize> {
    let tracer = find::<Mutex<Tracer>>(id)?;
    let path = &mut tracer.lock().ok()?.path;
    path.verbs.clear();
    path.points.clear();
    loom_render::border::stroke_contour(path, frame, corners, inset);
    verbs.get_mut(..path.verbs.len())?.copy_from_slice(&path.verbs);
    points.get_mut(..path.points.len())?.copy_from_slice(&path.points);
    Some(path.verbs.len())
}

pub(crate) fn trace(
    id: u64,
    part: StrokePart,
    verbs: &[u8],
    points: &[f32],
    dash: &[f64],
    commands: &mut [u8],
    coordinates: &mut [f32],
) -> Option<StrokeSize> {
    let verbs = verbs.get(part.verb..)?.get(..part.count)?;
    let points = points.get(part.point..)?;
    let trim = Trim { start: part.start, end: part.end, phase: part.phase, scale: part.scale, dash };
    let tracer = find::<Mutex<Tracer>>(id)?;
    let Tracer { outlines, path } = &mut *tracer.lock().ok()?;
    let complete = outlines.trace_part(verbs, points, trim, path).ok()?;
    let (v, p) = (path.verbs.len(), path.points.len());
    if let (Some(verbs), Some(points)) = (commands.get_mut(..v), coordinates.get_mut(..p)) {
        verbs.copy_from_slice(&path.verbs);
        points.copy_from_slice(&path.points);
    }
    Some(StrokeSize { verbs: v, points: p, cached: outlines.count(), complete })
}

pub(crate) fn effect(source: &[u8], numbers: &[f64], output: &mut [u8]) -> bool {
    let Some(([width, height, a, b, c, d, blur, kind], shadows)) = numbers.split_first_chunk()
    else {
        return false;
    };
    let (shadows, rest) = shadows.as_chunks();
    let has = |kind: f64, flag| kind as u32 & flag != 0;
    let shadow = |&[dx, dy, blur, color, kind]: &[f64; 5]| VectorShadow {
        dx: dx as f32,
        dy: dy as f32,
        blur: blur as f32,
        color: color as u32,
        is_inner: has(kind, 1),
        is_solid: has(kind, 2),
        is_cut_out: has(kind, 4),
    };
    let effect = VectorEffect {
        blur: *blur as f32,
        is_linear: has(*kind, 1),
        draws_source: has(*kind, 2),
        shadows: shadows.iter().map(shadow).collect(),
    };
    let mut budget = VectorEffectBudget::new(VectorEffectBudget::WHOLE);
    let is_allowed = rest.is_empty()
        && effect.is_valid()
        && budget.spend(&effect, *width as i64, *height as i64, 0);
    let place = Transform {
        a: *a,
        b: *b,
        c: *c,
        d: *d,
        ..Transform::IDENTITY
    };
    let size = [*width as usize, *height as usize];
    is_allowed && apply(source, output, size, &effect, &place)
}

pub(crate) fn scaling(text: &[u8], output: &mut [u8]) -> bool {
    let scaling = str::from_utf8(text).ok().and_then(scaling_of_svg);
    if let Some(scaling) = scaling {
        output.fill(scaling as u8);
    }
    scaling.is_some()
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomVectorSample {
    point: [f64; 2],
    angle: f64,
    time: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomVectorPlan {
    pub(crate) carried: f64,
    pub(crate) duration: f64,
    pub(crate) state: u32,
}

pub(crate) fn plan(
    path: TextPath,
    clusters: &[Cluster],
    animate: bool,
    carried: f64,
    output: &mut [LoomVectorSample],
) -> Option<LoomVectorPlan> {
    let (places, steps) = output.split_at_mut_checked(clusters.len())?;
    let plan = path.plan(clusters, animate, carried);
    if steps.len() != plan.animation.as_ref().map_or(0, |a| a.steps.len()) {
        return None;
    }
    for (out, place) in places.iter_mut().zip(plan.places) {
        out.point = place.point;
        out.angle = place.angle;
    }
    let mut result = LoomVectorPlan {
        carried: plan.carried,
        ..Default::default()
    };
    if let Some(animation) = plan.animation {
        result.duration = animation.duration;
        for (out, time) in places.iter_mut().zip(animation.offsets) {
            out.time = time;
        }
        let count = (steps.len() - 1) as f64;
        for (i, (out, step)) in steps.iter_mut().zip(animation.steps).enumerate() {
            *out = LoomVectorSample {
                point: step.point,
                angle: step.angle,
                time: i as f64 / count,
            };
        }
    }
    Some(result)
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct LoomVectorPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LoomVectorTableEntry {
    pub(crate) index: u32,
    pub(crate) start: u32,
    pub(crate) length: u32,
    pub(crate) scaling: u8,
    pub(crate) found: bool,
}

const EMPTY_ANSWER: LoomBridgeAnswer = LoomBridgeAnswer::empty(DONE);

fn error(message: String) -> LoomBridgeAnswer {
    let mut answer = bytes(|| Some(message.into_bytes()));
    if answer.state == DONE {
        answer.reason = 1;
    }
    answer
}

pub(crate) fn table_open(input: Option<&[u8]>) -> LoomBridgeAnswer {
    let Some(input) = input else {
        return REFUSED_ANSWER;
    };
    match TableIndex::open(input) {
        Ok(index) => keep(TableIndex::len, || Some(index)),
        Err(message) => error(message),
    }
}

pub(crate) fn table_names(id: u64, input: Option<&[u8]>) -> LoomBridgeAnswer {
    let Some(input) = input else {
        return REFUSED_ANSWER;
    };
    let Some(table) = find::<TableIndex>(id) else {
        return REFUSED_ANSWER;
    };
    let names = table.names(input);
    if names.is_empty() {
        return EMPTY_ANSWER;
    }
    let mut out = Vec::with_capacity(names.iter().map(|name| 1 + name.len()).sum());
    for name in names {
        out.push(name.len() as u8);
        out.extend_from_slice(name.as_bytes());
    }
    bytes(|| Some(out))
}

pub(crate) fn table_lookup(
    id: u64,
    input: Option<&[u8]>,
    name: Option<&[u8]>,
) -> LoomVectorTableEntry {
    let Some((input, name)) = input.zip(name) else {
        return LoomVectorTableEntry::default();
    };
    with::<TableIndex, _>(id, |table| {
        let place = table.find_bytes(input, name)?;
        let (scaling, start, length) = table.entry_span(input, place)?;
        Some(LoomVectorTableEntry {
            index: place as u32,
            start,
            length,
            scaling,
            found: true,
        })
    })
    .flatten()
    .unwrap_or_default()
}

pub(crate) fn table_is_valid_name(name: Option<&[u8]>) -> bool {
    name.and_then(|bytes| std::str::from_utf8(bytes).ok())
        .is_some_and(is_valid_name)
}

pub(crate) fn table_encode(input: Option<&[u8]>) -> LoomBridgeAnswer {
    let Some(mut rest) = input else {
        return REFUSED_ANSWER;
    };
    let Some((count, tail)) = rest.split_first_chunk::<4>() else {
        return REFUSED_ANSWER;
    };
    rest = tail;
    let count = u32::from_le_bytes(*count) as usize;
    if count > MAX_ENTRIES {
        return error(format!("more than {MAX_ENTRIES} vectors"));
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let Some((name_len, tail)) = rest.split_first_chunk::<4>() else {
            return REFUSED_ANSWER;
        };
        let Some((name_bytes, tail)) =
            tail.split_at_checked(u32::from_le_bytes(*name_len) as usize)
        else {
            return REFUSED_ANSWER;
        };
        let Ok(name) = std::str::from_utf8(name_bytes) else {
            return REFUSED_ANSWER;
        };
        let Some((&scaling_byte, tail)) = tail.split_first() else {
            return REFUSED_ANSWER;
        };
        let scaling = match scaling_byte {
            0 => Scaling::Vector,
            1 => Scaling::Raster,
            _ => return REFUSED_ANSWER,
        };
        let Some((body_len, tail)) = tail.split_first_chunk::<4>() else {
            return REFUSED_ANSWER;
        };
        let Some((picture, tail)) = tail.split_at_checked(u32::from_le_bytes(*body_len) as usize)
        else {
            return REFUSED_ANSWER;
        };
        entries.push(Entry {
            name,
            picture,
            scaling,
        });
        rest = tail;
    }
    if !rest.is_empty() {
        return REFUSED_ANSWER;
    }
    match table::encode(&entries) {
        Ok(encoded) => bytes(|| Some(encoded)),
        Err(message) => error(message),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomVectorHead {
    pub(crate) verbs: usize,
    pub(crate) points: usize,
    pub(crate) transforms: usize,
    pub(crate) dashes: usize,
    pub(crate) clip_nodes: usize,
    pub(crate) nodes: usize,
    pub(crate) gradients: usize,
    pub(crate) clips: usize,
    pub(crate) effects: usize,
    pub(crate) words: usize,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) view_box: [f32; 4],
    pub(crate) align: u8,
    pub(crate) is_slice: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomVectorEncoded {
    length: usize,
    digest: u64,
    pub(crate) state: u32,
}

impl LoomVectorEncoded {
    pub(crate) fn failed() -> Self {
        Self {
            state: FAILED,
            ..Self::default()
        }
    }
}

fn paint_parts(paint: Paint) -> (u8, u32) {
    match paint {
        Paint::None => (0, 0),
        Paint::Color(color) => (1, color),
        Paint::Current => (2, 0),
        Paint::Gradient(index) => (3, index as u32),
    }
}

fn paint_of(kind: u8, value: u32) -> Paint {
    match kind {
        0 => Paint::None,
        1 => Paint::Color(value),
        2 => Paint::Current,
        _ => Paint::Gradient(value as i32),
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomVectorNode {
    is_group: bool,
    is_even_odd: bool,
    cap: u8,
    join: u8,
    fill_kind: u8,
    stroke_kind: u8,
    end: i32,
    transform: i32,
    clip: i32,
    verb_start: i32,
    verb_count: i32,
    point_start: i32,
    dash_start: i32,
    dash_count: i32,
    effect: i32,
    fill: u32,
    stroke: u32,
    opacity: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    stroke_width: f32,
    miter: f32,
    dash_offset: f32,
}

impl From<&LoomVectorNode> for Node {
    #[inline]
    fn from(node: &LoomVectorNode) -> Self {
        Self {
            fill: paint_of(node.fill_kind, node.fill),
            stroke: paint_of(node.stroke_kind, node.stroke),
            is_group: node.is_group,
            is_even_odd: node.is_even_odd,
            cap: node.cap,
            join: node.join,
            end: node.end,
            transform: node.transform,
            clip: node.clip,
            verb_start: node.verb_start,
            verb_count: node.verb_count,
            point_start: node.point_start,
            dash_start: node.dash_start,
            dash_count: node.dash_count,
            effect: node.effect,
            opacity: node.opacity,
            fill_opacity: node.fill_opacity,
            stroke_opacity: node.stroke_opacity,
            stroke_width: node.stroke_width,
            miter: node.miter,
            dash_offset: node.dash_offset,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LoomVectorRead {
    pub(crate) count: usize,
    pub(crate) offset: usize,
    pub(crate) state: u32,
}

impl LoomVectorRead {
    pub(crate) fn failed() -> Self {
        Self {
            state: FAILED,
            ..Self::default()
        }
    }
}

pub(crate) fn open(
    bytes: &[u8],
    start: usize,
    limits: &Limits,
    is_checked: bool,
    output: &mut [u32],
) -> LoomVectorRead {
    let mut end = start;
    let read = if is_checked {
        Picture::read(bytes, &mut end, limits)
    } else {
        Picture::read_unchecked(bytes, &mut end, limits)
    };
    match read {
        Ok(picture) => {
            let count = word_count(&picture);
            if let Some(output) = output.get_mut(..count) {
                finish(&picture, bytes, start..end, output);
            }
            LoomVectorRead {
                count,
                offset: 0,
                state: DONE,
            }
        }
        Err(refusal) => {
            let message = refusal.message.as_bytes();
            for (place, part) in output.iter_mut().zip(message.chunks(4)) {
                let mut word = [0; 4];
                word[..part.len()].copy_from_slice(part);
                *place = u32::from_le_bytes(word);
            }
            LoomVectorRead {
                count: message.len(),
                offset: refusal.offset,
                state: crate::REFUSED,
            }
        }
    }
}

const HEADER_WORDS: usize = 23;
const NODE_WORDS: usize = 23;

fn word_count(picture: &Picture) -> usize {
    let nodes = picture.clip_nodes.len() + picture.nodes.len();
    let floats = picture.points.len() + picture.transforms.len() + picture.dashes.len();
    let gradient =
        |gradient: &Gradient| 3 + gradient.coordinates().len() + gradient.stops.len() * 2;
    let effect = |effect: &VectorEffect| 3 + effect.shadows.len() * 5;
    HEADER_WORDS
        + nodes * NODE_WORDS
        + floats
        + picture.gradients.iter().map(gradient).sum::<usize>()
        + picture.clips.len() * 4
        + picture.effects.iter().map(effect).sum::<usize>()
}

fn finish(picture: &Picture, bytes: &[u8], range: Range<usize>, output: &mut [u32]) {
    let floats = [&picture.points, &picture.transforms, &picture.dashes];
    let nodes = picture.clip_nodes.len() + picture.nodes.len();
    let Some((head, rest)) = output.split_first_chunk_mut::<HEADER_WORDS>() else {
        return;
    };
    let Some((node_places, mut rest)) = rest.split_at_mut_checked(nodes * NODE_WORDS) else {
        return;
    };
    let verbs = picture.verbs.as_ptr().addr() - bytes.as_ptr().addr();
    let digest = word_digest(&bytes[range.clone()]);
    let [left, top, width, height] = picture.view_box.map(f32::to_bits);
    *head = [
        range.end as u32,
        ((range.end as u64) >> 32) as u32,
        digest as u32,
        (digest >> 32) as u32,
        verbs as u32,
        ((verbs as u64) >> 32) as u32,
        picture.width.to_bits(),
        picture.height.to_bits(),
        left,
        top,
        width,
        height,
        picture.align.into(),
        picture.is_slice.into(),
        picture.verbs.len() as u32,
        floats[0].len() as u32,
        floats[1].len() as u32,
        floats[2].len() as u32,
        picture.clip_nodes.len() as u32,
        picture.nodes.len() as u32,
        picture.gradients.len() as u32,
        picture.clips.len() as u32,
        picture.effects.len() as u32,
    ];
    let all_nodes = picture.clip_nodes.iter().chain(picture.nodes.iter());
    for (places, node) in node_places.as_chunks_mut().0.iter_mut().zip(all_nodes) {
        *places = node_words(node);
    }
    for list in floats {
        let Some((places, after)) = rest.split_at_mut_checked(list.len()) else {
            return;
        };
        for (place, value) in places.iter_mut().zip(list.bytes().as_chunks().0) {
            *place = u32::from_le_bytes(*value);
        }
        rest = after;
    }
    let gradients = picture.gradients.iter().flat_map(|gradient| {
        let flags = u32::from(gradient.is_radial) | u32::from(gradient.is_user_space) << 1;
        [
            flags | u32::from(gradient.spread) << 2,
            gradient.transform as u32,
            gradient.stops.len() as u32,
        ]
        .into_iter()
        .chain(gradient.coordinates().iter().map(|value| value.to_bits()))
        .chain(
            gradient
                .stops
                .iter()
                .flat_map(|(offset, color)| [offset.to_bits(), *color]),
        )
    });
    let clips = picture.clips.iter().flat_map(|clip| {
        [
            clip.is_user_space.into(),
            clip.transform as u32,
            clip.start as u32,
            clip.end as u32,
        ]
    });
    let tail = gradients.chain(clips).chain(effect_words(&picture.effects));
    for (place, word) in rest.iter_mut().zip(tail) {
        *place = word;
    }
}

fn node_words(node: &Node) -> [u32; NODE_WORDS] {
    let (fill_kind, fill) = paint_parts(node.fill);
    let (stroke_kind, stroke) = paint_parts(node.stroke);
    [
        node.is_group.into(),
        node.is_even_odd.into(),
        node.cap.into(),
        node.join.into(),
        fill_kind.into(),
        fill,
        stroke_kind.into(),
        stroke,
        node.end as u32,
        node.transform as u32,
        node.clip as u32,
        node.effect as u32,
        node.verb_start as u32,
        node.verb_count as u32,
        node.point_start as u32,
        node.dash_start as u32,
        node.dash_count as u32,
        node.opacity.to_bits(),
        node.fill_opacity.to_bits(),
        node.stroke_opacity.to_bits(),
        node.stroke_width.to_bits(),
        node.miter.to_bits(),
        node.dash_offset.to_bits(),
    ]
}

fn effect_words(effects: &[VectorEffect]) -> impl Iterator<Item = u32> {
    effects.iter().flat_map(|effect| {
        let flags = u32::from(effect.is_linear) | u32::from(effect.draws_source) << 1;
        [effect.blur.to_bits(), flags, effect.shadows.len() as u32]
            .into_iter()
            .chain(effect.shadows.iter().flat_map(|shadow| {
                [
                    shadow.dx.to_bits(),
                    shadow.dy.to_bits(),
                    shadow.blur.to_bits(),
                    shadow.color,
                    u32::from(shadow.is_inner)
                        | u32::from(shadow.is_solid) << 1
                        | u32::from(shadow.is_cut_out) << 2,
                ]
            }))
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Parts<'a> {
    pub(crate) head: &'a LoomVectorHead,
    pub(crate) verbs: &'a [u8],
    pub(crate) points: &'a [[u8; 4]],
    pub(crate) transforms: &'a [[u8; 4]],
    pub(crate) dashes: &'a [[u8; 4]],
    pub(crate) nodes: &'a [LoomVectorNode],
    pub(crate) words: &'a [u32],
}

impl<'a> Parts<'a> {
    fn picture(self) -> Option<Picture<'a>> {
        let mut picture = Picture {
            width: self.head.width,
            height: self.head.height,
            view_box: self.head.view_box,
            align: self.head.align,
            is_slice: self.head.is_slice,
            verbs: self.verbs.into(),
            points: Floats::from_values(self.points),
            transforms: Floats::from_values(self.transforms),
            dashes: Floats::from_values(self.dashes),
            ..Default::default()
        };
        read_words(self.head, self.words, &mut picture)?;
        Some(picture)
    }

    pub(crate) fn encode(self, output: &mut [u8]) -> Option<LoomVectorEncoded> {
        let picture = self.picture()?;
        let (clip_nodes, nodes) = self.nodes.split_at_checked(self.head.clip_nodes)?;
        let [clip_nodes, nodes] = [clip_nodes, nodes].map(|list| list.iter().map(Node::from));
        let (length, digest) = if output.is_empty() {
            picture.measure_nodes(clip_nodes, nodes)
        } else {
            (picture.encode_nodes(clip_nodes, nodes, output), 0)
        };
        Some(LoomVectorEncoded {
            length,
            digest,
            state: DONE,
        })
    }
}

fn read_words(head: &LoomVectorHead, words: &[u32], picture: &mut Picture) -> Option<()> {
    let mut words = words.iter().copied();
    let mut next = || words.next();
    for _ in 0..head.gradients {
        let (flags, transform, stops) = (next()?, next()? as i32, next()?);
        let mut gradient = Gradient {
            is_radial: flags & 1 != 0,
            is_user_space: flags & 2 != 0,
            spread: (flags >> 2) as u8,
            transform,
            coordinates: [0.0; 6],
            stops: Vec::new(),
        };
        for place in 0..gradient.coordinates().len() {
            gradient.coordinates[place] = f32::from_bits(next()?);
        }
        for _ in 0..stops {
            gradient.stops.push((f32::from_bits(next()?), next()?));
        }
        picture.gradients.to_mut().push(gradient);
    }
    for _ in 0..head.clips {
        picture.clips.to_mut().push(Clip {
            is_user_space: next()? != 0,
            transform: next()? as i32,
            start: next()? as i32,
            end: next()? as i32,
        });
    }
    for _ in 0..head.effects {
        let (blur, flags, shadows) = (f32::from_bits(next()?), next()?, next()?);
        let mut effect = VectorEffect {
            blur,
            is_linear: flags & 1 != 0,
            draws_source: flags & 2 != 0,
            shadows: Vec::new(),
        };
        for _ in 0..shadows {
            let (dx, dy, blur) = (next()?, next()?, next()?);
            let (color, kind) = (next()?, next()?);
            effect.shadows.push(VectorShadow {
                dx: f32::from_bits(dx),
                dy: f32::from_bits(dy),
                blur: f32::from_bits(blur),
                color,
                is_inner: kind & 1 != 0,
                is_solid: kind & 2 != 0,
                is_cut_out: kind & 4 != 0,
            });
        }
        picture.effects.to_mut().push(effect);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_buffer_holds_the_letters_then_the_whole_turn() {
        let path = TextPath {
            rect: loom_vectors::geometry::Rect {
                x: 0.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
            radius: 0.0,
            offset: 0.0,
            speed: 2.0,
            inset: 0.0,
            copies: 8,
        };
        let letters = [Cluster {
            distance: 0.0,
            copy: 7,
        }];
        let mut output = [LoomVectorSample::default(); 10];
        assert!(plan(path, &letters, true, 0.0, &mut output[..9]).is_none());
        let result = plan(path, &letters, true, 0.0, &mut output).unwrap();
        assert_eq!(result.duration, 8.0);
        assert_eq!((output[0].point[1], output[0].time), (2.0, 7.0));
        assert_eq!((output[1].time, output[9].time), (0.0, 1.0));
    }

    fn drawing() -> Picture<'static> {
        let shape = Node {
            end: 1,
            verb_count: 2,
            stroke: Paint::Gradient(0),
            clip: 0,
            ..Node::default()
        };
        let group = Node {
            is_group: true,
            end: 2,
            effect: 0,
            ..Node::default()
        };
        Picture {
            width: 24.0,
            height: 24.0,
            view_box: [0.0, 0.0, 24.0, 24.0],
            verbs: vec![0, 1].into(),
            points: [1.0, 2.0, 20.0, 2.0].into_iter().collect(),
            transforms: [1.0, 0.0, 0.0, 1.0, 3.0, 4.0].into_iter().collect(),
            gradients: vec![Gradient {
                is_radial: false,
                is_user_space: true,
                spread: 1,
                transform: 0,
                coordinates: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                stops: vec![(0.0, 0xff), (1.0, 0xff00_00ff)],
            }]
            .into(),
            clips: vec![Clip {
                is_user_space: true,
                transform: -1,
                start: 0,
                end: 1,
            }]
            .into(),
            effects: vec![VectorEffect {
                blur: 1.5,
                shadows: vec![VectorShadow {
                    dx: -2.0,
                    is_inner: true,
                    ..VectorShadow::default()
                }],
                ..VectorEffect::default()
            }]
            .into(),
            clip_nodes: vec![Node {
                stroke: Paint::None,
                clip: -1,
                ..shape
            }]
            .into(),
            nodes: vec![group, Node { end: 2, ..shape }].into(),
            ..Picture::default()
        }
    }

    fn words_of(bytes: &[u8], start: usize) -> Vec<u32> {
        let mut words = vec![0; 4096];
        let read = open(bytes, start, &Limits::APP, true, &mut words);
        assert_eq!(read.state, DONE);
        words.truncate(read.count);
        words
    }

    const HEAD: usize = 23;

    fn node_of(words: &[u32]) -> LoomVectorNode {
        let byte = |place: usize| words[place] as u8;
        let int = |place: usize| words[place] as i32;
        let float = |place: usize| f32::from_bits(words[place]);
        LoomVectorNode {
            is_group: words[0] != 0,
            is_even_odd: words[1] != 0,
            cap: byte(2),
            join: byte(3),
            fill_kind: byte(4),
            fill: words[5],
            stroke_kind: byte(6),
            stroke: words[7],
            end: int(8),
            transform: int(9),
            clip: int(10),
            effect: int(11),
            verb_start: int(12),
            verb_count: int(13),
            point_start: int(14),
            dash_start: int(15),
            dash_count: int(16),
            opacity: float(17),
            fill_opacity: float(18),
            stroke_opacity: float(19),
            stroke_width: float(20),
            miter: float(21),
            dash_offset: float(22),
        }
    }

    fn with_parts<R>(bytes: &[u8], start: usize, work: impl FnOnce(Parts, u64) -> R) -> R {
        let words = words_of(bytes, start);
        let long = |place: usize| u64::from(words[place]) | u64::from(words[place + 1]) << 32;
        assert_eq!(long(0), bytes.len() as u64);
        let [
            verbs,
            points,
            transforms,
            dashes,
            clip_nodes,
            nodes,
            gradients,
            clips,
            effects,
        ] = std::array::from_fn(|place| words[14 + place] as usize);
        let (list, rest) = words[HEAD..].split_at((clip_nodes + nodes) * 23);
        let list: Vec<_> = list.chunks(23).map(node_of).collect();
        let (floats, rest) = rest.split_at(points + transforms + dashes);
        let floats: Vec<_> = floats.iter().map(|word| word.to_le_bytes()).collect();
        let (points_list, floats) = floats.split_at(points);
        let (transforms_list, dashes_list) = floats.split_at(transforms);
        let head = LoomVectorHead {
            verbs,
            points,
            transforms,
            dashes,
            clip_nodes,
            nodes,
            gradients,
            clips,
            effects,
            words: rest.len(),
            width: f32::from_bits(words[6]),
            height: f32::from_bits(words[7]),
            view_box: std::array::from_fn(|place| f32::from_bits(words[8 + place])),
            align: words[12] as u8,
            is_slice: words[13] != 0,
        };
        let parts = Parts {
            head: &head,
            verbs: &bytes[long(4) as usize..][..verbs],
            points: points_list,
            transforms: transforms_list,
            dashes: dashes_list,
            nodes: &list,
            words: rest,
        };
        work(parts, long(2))
    }

    #[test]
    fn the_parts_of_a_picture_give_the_same_bytes_again() {
        let bytes = [&[7; 3][..], &drawing().encode()].concat();
        with_parts(&bytes, 3, |parts, digest| {
            let mut output = vec![0; bytes.len() - 3];
            let measured = parts.encode(&mut []).unwrap();
            assert_eq!(measured.length, output.len());
            assert_eq!(measured.digest, digest);
            assert_eq!(parts.encode(&mut output).unwrap().length, output.len());
            assert_eq!(output, bytes[3..]);
            assert_eq!(
                parts.encode(&mut output[..9]).unwrap().length,
                bytes.len() - 3
            );
            let words = &parts.words[..parts.words.len() - 1];
            assert!(Parts { words, ..parts }.encode(&mut []).is_none());
        });
    }

    #[test]
    fn a_refused_picture_says_where_and_why() {
        let bytes = drawing().encode();
        let end = bytes.len() - 1;
        let refusal = |bytes: &[u8], limits: &Limits| {
            let mut words = [0; 64];
            let read = open(bytes, 0, limits, true, &mut words);
            assert_eq!(read.state, crate::REFUSED);
            let message: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            (
                read.offset,
                String::from_utf8(message[..read.count].to_vec()).unwrap(),
            )
        };
        let (offset, message) = refusal(&bytes[..end], &Limits::APP);
        assert_eq!(message, "unexpected end");
        assert!(offset <= end);
        let few = Limits {
            max_nodes: 2,
            ..Limits::APP
        };
        assert_eq!(refusal(&bytes, &few).0, bytes.len());
        let read = open(&bytes, 0, &Limits::APP, true, &mut []);
        assert_eq!(read.state, DONE);
        let mut words = vec![0; read.count];
        assert_eq!(
            open(&bytes, 0, &Limits::APP, true, &mut words).count,
            read.count
        );
        assert!(words.iter().any(|word| *word != 0));
    }

    const PLAIN: [f64; 8] = [2.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0, 2.0];
    const SOURCE: [u8; 8] = [10, 20, 30, 40, 0, 0, 0, 0];

    fn ask(numbers: &[f64]) -> Option<[u8; 8]> {
        let mut output = [0; 8];
        effect(&SOURCE, numbers, &mut output).then_some(output)
    }

    #[test]
    fn an_effect_reads_its_numbers() {
        assert_eq!(ask(&PLAIN), Some(SOURCE));
        let shadow = [1.0, 0.0, 0.0, f64::from(0xff00_00ff_u32), 2.0];
        let shown = [10, 20, 30, 40, 0, 0, 255, 255];
        assert_eq!(ask(&[&PLAIN[..], &shadow].concat()), Some(shown));
    }

    #[test]
    fn an_effect_that_swift_never_sends_is_refused() {
        let with = |place, number| {
            let mut numbers = PLAIN;
            numbers[place] = number;
            ask(&numbers)
        };
        for (place, number) in [
            (0, 0.0),
            (0, 3.0),
            (0, f64::NAN),
            (0, f64::INFINITY),
            (1, -1.0),
            (6, -1.0),
            (6, 1e5),
            (6, f64::NAN),
        ] {
            assert_eq!(with(place, number), None, "{place} {number}");
        }
        assert_eq!(ask(&PLAIN[..7]), None);
        assert_eq!(ask(&[&PLAIN[..], &[0.0; 4]].concat()), None);
        assert_eq!(ask(&[&PLAIN[..], &[0.0; 45]].concat()), None);
        assert!(ask(&[&PLAIN[..], &[0.0; 40]].concat()).is_some());
    }

    #[test]
    fn an_effect_on_too_many_pixels_is_refused() {
        let mut large = vec![0; 2048 * 1537 * 4];
        let source = large.clone();
        let mut numbers = PLAIN;
        numbers[..2].copy_from_slice(&[2048.0, 1537.0]);
        assert!(!effect(&source, &numbers, &mut large));
        numbers[1] = 1536.0;
        let length = 2048 * 1536 * 4;
        assert!(effect(&source[..length], &numbers, &mut large[..length]));
    }

    fn take_answer(answer: LoomBridgeAnswer) -> Vec<u8> {
        assert_eq!(answer.state, DONE);
        if answer.id == 0 {
            assert_eq!(answer.length, 0);
            return Vec::new();
        }
        let kept = find::<Vec<u8>>(answer.id).unwrap();
        let data = kept.as_slice().to_vec();
        assert_eq!(data.len(), answer.length);
        assert!(crate::free(answer.id));
        data
    }

    fn pack_encode_input(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for &(name, scaling, body) in entries {
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.push(scaling);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(body);
        }
        out
    }

    #[test]
    fn vector_table_bridge_round_trips_and_refuses_bad_inputs() {
        assert!(table_is_valid_name(Some(b"Icon_Check-1.a")));
        assert!(!table_is_valid_name(Some(b"")));
        assert!(!table_is_valid_name(Some(b"../a")));
        assert!(!table_is_valid_name(Some(&[0xff])));
        assert!(!table_is_valid_name(None));

        let body_a = [1u8, 2, 3, 4];
        let body_b = [5u8, 6, 7];
        let encoded_answer = table_encode(Some(&pack_encode_input(&[
            ("z.icon", 1, &body_b),
            ("K", 0, &body_a),
        ])));
        assert_eq!((encoded_answer.state, encoded_answer.reason), (DONE, 0));
        let encoded = take_answer(encoded_answer);

        let opened = table_open(Some(&encoded));
        assert_eq!((opened.state, opened.reason, opened.length), (DONE, 0, 2));

        let names_raw = take_answer(table_names(opened.id, Some(&encoded)));
        assert_eq!(names_raw, b"\x01K\x06z.icon");

        let hit_k = table_lookup(opened.id, Some(&encoded), Some(b"K"));
        assert!(hit_k.found);
        assert_eq!(hit_k.scaling, 0);
        assert_eq!(
            &encoded[hit_k.start as usize..hit_k.start as usize + hit_k.length as usize],
            &body_a
        );
        let hit_kelvin = table_lookup(opened.id, Some(&encoded), Some("\u{212a}".as_bytes()));
        assert_eq!(hit_kelvin, hit_k);

        let hit_z = table_lookup(opened.id, Some(&encoded), Some(b"z.icon"));
        assert!(hit_z.found);
        assert_eq!(hit_z.scaling, 1);
        assert_eq!(
            &encoded[hit_z.start as usize..hit_z.start as usize + hit_z.length as usize],
            &body_b
        );
        assert!(!table_lookup(opened.id, Some(&encoded), Some(b"missing")).found);
        assert!(!table_lookup(opened.id, Some(&encoded), Some(b"")).found);
        assert!(!table_lookup(opened.id, None, Some(b"K")).found);
        assert!(!table_lookup(opened.id, Some(&[]), Some(b"K")).found);
        assert!(!table_lookup(opened.id, Some(&encoded), Some(&[0xff])).found);

        std::thread::scope(|scope| {
            for _ in 0..4 {
                let id = opened.id;
                let data = &encoded;
                scope.spawn(move || {
                    for _ in 0..50 {
                        assert_eq!(table_lookup(id, Some(data), Some(b"K")), hit_k);
                        assert_eq!(table_lookup(id, Some(data), Some(b"z.icon")), hit_z);
                    }
                });
            }
        });

        assert!(crate::free(opened.id));
        assert!(!table_lookup(opened.id, Some(&encoded), Some(b"K")).found);
        assert_eq!(table_names(opened.id, Some(&encoded)).state, crate::REFUSED);

        let empty_encoded = take_answer(table_encode(Some(&pack_encode_input(&[]))));
        let empty_open = table_open(Some(&empty_encoded));
        assert_eq!(
            (empty_open.state, empty_open.reason, empty_open.length),
            (DONE, 0, 0)
        );
        assert!(take_answer(table_names(empty_open.id, Some(&empty_encoded))).is_empty());
        assert!(crate::free(empty_open.id));

        let dup = table_encode(Some(&pack_encode_input(&[
            ("a", 0, &body_a),
            ("a", 0, &body_a),
        ])));
        assert_eq!((dup.state, dup.reason), (DONE, 1));
        assert_eq!(take_answer(dup), b"duplicate vector name a");

        let too_many = table_encode(Some(&(MAX_ENTRIES as u32 + 1).to_le_bytes()));
        assert_eq!((too_many.state, too_many.reason), (DONE, 1));
        assert_eq!(
            take_answer(too_many),
            format!("more than {MAX_ENTRIES} vectors").into_bytes()
        );

        let bad_open = table_open(Some(b"LVT0\0\0\0\0"));
        assert_eq!((bad_open.state, bad_open.reason), (DONE, 1));
        assert_eq!(take_answer(bad_open), b"not a vector table");

        assert_eq!(table_open(None).state, crate::REFUSED);
        assert_eq!(table_encode(None).state, crate::REFUSED);
        assert_eq!(table_encode(Some(&[1, 0, 0])).state, crate::REFUSED);
    }
}
