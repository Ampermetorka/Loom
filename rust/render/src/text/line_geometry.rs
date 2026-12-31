use super::line_fit::{LineRange, Reading, Shaped, Widths, index_at, line_range, resolve_tabs, splits, widths};
use super::line_metrics::{measure, settle};
use super::stack::{self, Clip};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub location: isize,
    pub length: isize,
    pub style: isize,
    pub logical: isize,
    pub x: f64,
    pub advance: f64,
    pub rtl: bool,
    pub token: bool,
    pub color: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caret {
    pub primary: f64,
    pub secondary: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub min: f64,
    pub max: f64,
    pub found: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub location: isize,
    pub length: isize,
    pub min: f64,
    pub max: f64,
    pub rtl: bool,
    pub token: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    pub character: isize,
    pub location: isize,
    pub found: bool,
}

fn lower(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

fn upper(a: f64, b: f64) -> f64 {
    if b >= a { b } else { a }
}

fn holds(index: isize, location: isize, length: isize) -> bool {
    index >= location && index.wrapping_sub(location) < length
}

impl Placed {
    fn end(self) -> isize {
        self.location.wrapping_add(self.length)
    }

    fn right(self) -> f64 {
        self.x + self.advance
    }

    fn leading(self) -> f64 {
        if self.rtl { self.right() } else { self.x }
    }

    fn trailing(self) -> f64 {
        if self.rtl { self.x } else { self.right() }
    }
}

pub fn place(cs: &[Shaped], rtl: bool, levels: &[isize], order: &[usize], start: f64, out: &mut [Placed]) -> Option<usize> {
    let count = cs.len();
    if out.len() != count || !levels.is_empty() && levels.len() != count || order.len() != levels.len() {
        return None;
    }
    if order.is_empty() {
        let mut x = start;
        let mut kept = 0;
        if !rtl {
            for i in 0..count {
                let c = cs[i];
                let token = c.token != 0;
                out[i] = Placed {
                    location: c.location,
                    length: c.length,
                    style: c.style,
                    logical: -1,
                    x,
                    advance: c.advance,
                    rtl: false,
                    token,
                    color: c.color != 0,
                };
                x += c.advance;
                if !token {
                    out[kept].logical = i as isize;
                    kept += 1;
                }
            }
            return Some(kept);
        }
        for position in 0..count {
            let c = cs[count - 1 - position];
            out[position] = Placed {
                location: c.location,
                length: c.length,
                style: c.style,
                logical: -1,
                x,
                advance: c.advance,
                rtl: true,
                token: c.token != 0,
                color: c.color != 0,
            };
            x += c.advance;
        }
        for position in 0..count {
            if !out[position].token {
                out[count - 1 - position].logical = position as isize;
            }
        }
        for index in 0..count {
            let position = out[index].logical;
            out[index].logical = -1;
            if position >= 0 {
                out[kept].logical = position;
                kept += 1;
            }
        }
        return Some(kept);
    }
    let mut x = start;
    for (position, slot) in out.iter_mut().enumerate() {
        let index = *order.get(position)?;
        let c = cs.get(index)?;
        *slot = Placed {
            location: c.location,
            length: c.length,
            style: c.style,
            logical: -1,
            x,
            advance: c.advance,
            rtl: levels[index] % 2 == 1,
            token: c.token != 0,
            color: c.color != 0,
        };
        x += c.advance;
    }
    for position in 0..count {
        if !out[position].token {
            out[*order.get(position)?].logical = position as isize;
        }
    }
    let mut kept = 0;
    for index in 0..count {
        let position = out[index].logical;
        out[index].logical = -1;
        if position >= 0 {
            out[kept].logical = position;
            kept += 1;
        }
    }
    Some(kept)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Laid {
    pub width: f64,
    pub trailing: f64,
    pub kept: isize,
    pub contains_rtl: bool,
    pub starts_rtl: bool,
    pub ordered: bool,
    pub reads_rtl: bool,
}

pub fn lay(cs: &[Shaped], rtl: bool, levels: &mut [isize], moved: &mut [Shaped], placed: &mut [Placed]) -> Option<Laid> {
    if [levels.len(), moved.len(), placed.len()].iter().any(|&length| length != 0 && length != cs.len()) {
        return None;
    }
    let cs = if moved.is_empty() {
        cs
    } else {
        resolve_tabs(moved, rtl);
        &*moved
    };
    let ordered = !levels.is_empty() && settle(cs, rtl, levels);
    let levels = if ordered { &*levels } else { &[] };
    let mut stack = [0usize; 128];
    let mut heap = Vec::new();
    let order = if levels.len() <= stack.len() {
        &mut stack[..levels.len()]
    } else {
        heap.resize(levels.len(), 0);
        heap.as_mut_slice()
    };
    let metrics = measure(cs, rtl, levels, order)?;
    let kept = if placed.is_empty() { 0 } else { place(cs, rtl, levels, order, metrics.start, placed)? as isize };
    Some(Laid {
        width: metrics.width,
        trailing: metrics.trailing,
        kept,
        contains_rtl: metrics.contains_rtl,
        starts_rtl: metrics.starts_rtl,
        ordered,
        reads_rtl: rtl,
    })
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    pub line: Laid,
    pub first: usize,
    pub count: usize,
    pub splits_run: bool,
}

pub fn read(cs: &[Shaped], parts: &[Reading], location: isize, length: isize,
            levels: &mut [isize], moved: &mut [Shaped], placed: &mut [Placed]) -> Measured {
    let first = index_at(cs, location);
    let end = index_at(cs, location.saturating_add(length)).max(first);
    read_range(cs, parts, first, end, location, levels, moved, placed, false)
}

pub(super) fn read_range(
    cs: &[Shaped],
    parts: &[Reading],
    first: usize,
    end: usize,
    location: isize,
    levels: &mut [isize],
    moved: &mut [Shaped],
    placed: &mut [Placed],
    copied: bool,
) -> Measured {
    let rtl = Reading::right_to_left(parts, location);
    let refused = Laid { kept: -1, reads_rtl: rtl, ..Default::default() };
    if splits(cs, first) || splits(cs, end) {
        return Measured { line: refused, first, count: 0, splits_run: true };
    }
    let line = &cs[first..end];
    let count = line.len();
    let laid = || {
        let levels = if levels.is_empty() { levels } else { levels.get_mut(..count)? };
        let levels = if !levels.is_empty() && Reading::levels(parts, line, levels) { levels } else { &mut [] };
        let moved = if moved.is_empty() {
            moved
        } else {
            let moved = moved.get_mut(..count)?;
            if !copied {
                moved.copy_from_slice(line);
            }
            moved
        };
        let placed = if placed.is_empty() { placed } else { placed.get_mut(..count)? };
        lay(line, rtl, levels, moved, placed)
    };
    Measured { line: laid().unwrap_or(refused), first, count, splits_run: false }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    pub line: Laid,
    pub first: usize,
    pub count: usize,
    pub length: isize,
    pub end: usize,
    pub reshape: bool,
    pub keeps: Widths,
}

pub struct Paragraph<'a> {
    pub clusters: &'a [Shaped],
    pub parts: &'a [Reading],
    pub length: isize,
    pub shaped: &'a [Shaped],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Question {
    pub start: isize,
    pub width: f64,
    pub count: isize,
    pub covered: isize,
    pub limit: usize,
    pub wraps: bool,
    pub exact: bool,
    pub reshaped: bool,
}

pub fn found(text: Paragraph, asked: Question, levels: &mut [isize], moved: &mut [Shaped], placed: &mut [Placed]) -> Found {
    let Paragraph { clusters, parts, length, shaped } = text;
    let Question { start, width, count, covered, wraps, exact, reshaped, .. } = asked;
    if exact {
        let taken = count.min(length.saturating_sub(start)).max(0);
        let Measured { line, first, count, splits_run } = read(clusters, parts, start, taken, levels, moved, placed);
        let ends = [start.saturating_add(taken)];
        let keeps = Some(width).filter(|&width| width != 0.).and_then(|width| widths(clusters, first, &ends, width));
        return Found { line, first, count, length: taken, end: 0, reshape: splits_run, keeps: keeps.unwrap_or_default() };
    }
    let mut limit = if reshaped { asked.limit } else { clusters.len() };
    loop {
        let LineRange { first, end, length: taken, recheck } = line_range(clusters, parts, length, start, width, wraps, limit);
        let unread = Laid { kept: -1, ..Default::default() };
        let answer = Found { line: unread, first, count: end.saturating_sub(first), length: taken, end, reshape: false, keeps: Widths::default() };
        if !(wraps && recheck && end > first + 1 && width != f64::INFINITY) {
            return answer;
        }
        let measure = |source: &[Shaped]| {
            let first = index_at(source, start);
            let end = first + index_at(&source[first..], start.saturating_add(taken));
            let line = &source[first..end];
            let mut level_stack = [0isize; 128];
            let mut level_heap = Vec::new();
            let levels = if parts.is_empty() {
                &mut [][..]
            } else if line.len() <= level_stack.len() {
                &mut level_stack[..line.len()]
            } else {
                level_heap.resize(line.len(), 0);
                level_heap.as_mut_slice()
            };
            let mut moved = if line.iter().any(|cluster| cluster.tab != 0) { line.to_vec() } else { Vec::new() };
            read_range(source, parts, first, end, start, levels, &mut moved, &mut [], true)
        };
        let mut measured = measure(clusters);
        if measured.splits_run {
            if !(reshaped && covered == taken) {
                return Found { reshape: true, ..answer };
            }
            measured = measure(shaped);
        }
        if !(measured.line.width - measured.line.trailing <= width) {
            limit = end - 1;
            continue;
        }
        return Found { line: measured.line, ..answer };
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clipped {
    pub line: Laid,
    pub count: usize,
    pub start: isize,
    pub end: isize,
}

pub struct Line<'a> {
    pub clusters: &'a [Shaped],
    pub levels: &'a [isize],
    pub rtl: bool,
    pub location: isize,
    pub length: isize,
}

pub struct Mark<'a> {
    pub clusters: &'a [Shaped],
    pub styles: isize,
}

pub struct Kept<'a> {
    pub clusters: &'a mut [Shaped],
    pub levels: &'a mut [isize],
    pub placed: &'a mut [Placed],
}

pub fn cut(line: Line, mark: Mark, room: f64, truncation: u8, kept: Kept) -> Option<Clipped> {
    let cs = line.clusters;
    if !line.levels.is_empty() && line.levels.len() != cs.len() {
        return None;
    }
    let Clip { head, tail, level } = stack::clip(cs, line.levels, room, truncation, line.rtl);
    let after = head + mark.clusters.len();
    let count = after + cs.len() - tail;
    let clusters = kept.clusters.get_mut(..count)?;
    clusters[..head].copy_from_slice(&cs[..head]);
    for (slot, &cluster) in clusters[head..after].iter_mut().zip(mark.clusters) {
        *slot = Shaped { token: 1, style: cluster.style.wrapping_add(mark.styles), ..cluster };
    }
    clusters[after..].copy_from_slice(&cs[tail..]);
    let levels: &mut [isize] = if line.levels.is_empty() {
        &mut []
    } else {
        let levels = kept.levels.get_mut(..count)?;
        levels[..head].copy_from_slice(&line.levels[..head]);
        levels[head..after].fill(level);
        levels[after..].copy_from_slice(&line.levels[tail..]);
        levels
    };
    let placed = if kept.placed.is_empty() { &mut [] } else { kept.placed.get_mut(..count)? };
    let laid = lay(clusters, line.rtl, levels, &mut [], placed)?;
    let ends = |c: &Shaped| c.location.wrapping_add(c.length);
    let start = cs[..head].last().map_or(line.location, ends);
    let end = cs.get(tail).map_or(line.location.wrapping_add(line.length), |c| c.location).max(start);
    Some(Clipped { line: laid, count, start, end })
}

pub fn caret(gs: &[Placed], count: usize, location: isize, length: isize, index: isize) -> Caret {
    let at = |i: usize| gs.get(i).filter(|_| i < count).and_then(|g| gs.get(usize::try_from(g.logical).ok()?)).copied();
    let both = |edge| Caret { primary: edge, secondary: edge };
    let (Some(first), Some(last)) = (at(0), count.checked_sub(1).and_then(at)) else {
        return Caret::default();
    };
    if index <= location {
        return both(if first.location == location { first.leading() } else { 0. });
    }
    let end = location.wrapping_add(length);
    if index >= last.end() {
        return both(if index == last.end() || index >= end && last.end() == end { last.trailing() } else { 0. });
    }
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if at(middle).is_some_and(|g| g.end() <= index) { low = middle + 1 } else { high = middle }
    }
    let Some(glyph) = at(low).filter(|g| g.location <= index) else {
        return Caret::default();
    };
    let before = low.checked_sub(1).and_then(at).filter(|_| glyph.location == index);
    Caret { primary: glyph.leading(), secondary: before.map_or(glyph.leading(), Placed::trailing) }
}

pub fn hit(gs: &[Placed], x: f64, fallback: isize) -> Hit {
    let visible = || gs.iter().filter(|g| !g.token);
    let after = visible().find(|g| x < g.right());
    let Some(nearest) = after.or_else(|| visible().last()) else {
        return Hit { character: fallback, ..Default::default() };
    };
    let character = if (x >= nearest.x + nearest.advance / 2.) != nearest.rtl { nearest.end() } else { nearest.location };
    let under = after.and_then(|first| Some(first).filter(|g| x >= g.x).or_else(|| visible().find(|g| x >= g.x && x < g.right())));
    Hit { character, location: under.map_or(0, |g| g.location), found: under.is_some() }
}

pub fn extent(gs: &[Placed], location: isize, length: isize) -> Extent {
    gs.iter().filter(|g| !g.token && holds(g.location, location, length)).fold(Extent::default(), |all, g| {
        if all.found {
            Extent { min: lower(all.min, g.x), max: upper(all.max, g.right()), found: true }
        } else {
            Extent { min: g.x, max: g.right(), found: true }
        }
    })
}

pub fn runs(gs: &[Placed], out: &mut [Run]) -> Option<usize> {
    let mut count = 0usize;
    for g in gs {
        let run = Run { location: g.location, length: g.length, min: g.x, max: g.right(), rtl: g.rtl, token: g.token };
        let joined = count.checked_sub(1).map(|i| out[i]).filter(|last: &Run| {
            let end = last.location.wrapping_add(last.length);
            last.rtl == g.rtl && last.token == g.token && (end == g.location || g.end() == last.location)
        });
        if let Some(last) = joined {
            let location = last.location.min(g.location);
            let end = last.location.wrapping_add(last.length).max(g.end());
            out[count - 1] = Run { location, length: end.wrapping_sub(location), min: lower(last.min, run.min), max: upper(last.max, run.max), ..last };
        } else {
            *out.get_mut(count)? = run;
            count += 1;
        }
    }
    Some(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::line_fit::line_range;

    fn character(gs: &[Placed], x: f64, fallback: isize) -> isize {
        hit(gs, x, fallback).character
    }

    fn glyph(gs: &[Placed], x: f64) -> Hit {
        Hit { character: 0, ..hit(gs, x, 0) }
    }

    fn cluster(location: isize, length: isize, advance: f64) -> Shaped {
        Shaped { location, length, advance, ..Default::default() }
    }

    fn line(cs: &[Shaped], rtl: bool, levels: &[isize]) -> (Vec<Placed>, usize) {
        let mut order = vec![0; levels.len()];
        let start = measure(cs, rtl, levels, &mut order).unwrap().start;
        let mut out = vec![Placed::default(); cs.len()];
        let count = place(cs, rtl, levels, &order, start, &mut out).unwrap();
        (out, count)
    }

    fn word(advances: &[f64]) -> Vec<Shaped> {
        advances.iter().enumerate().map(|(i, &advance)| cluster(i as isize, 1, advance)).collect()
    }

    fn primary(gs: &[Placed], count: usize, length: isize, index: isize) -> (f64, f64) {
        let c = caret(gs, count, 0, length, index);
        (c.primary, c.secondary)
    }

    #[test]
    fn a_line_that_cuts_a_run_is_measured_shaped_alone_and_retreats_until_it_fits() {
        let glyphs = |count: isize, advance| (0..count)
            .map(|location| Shaped { location, length: 1, advance, joins: u8::from(location + 1 < count), ..Default::default() })
            .collect::<Vec<_>>();
        let cs = glyphs(3, 10.);
        let ask = |shaped: &[Shaped], resumed: Option<(isize, usize)>| {
            let text = Paragraph { clusters: &cs, parts: &[], length: 3, shaped };
            let (covered, limit) = resumed.unwrap_or_default();
            let asked = Question { width: 20., wraps: true, reshaped: resumed.is_some(), covered, limit, ..Default::default() };
            found(text, asked, &mut [], &mut [], &mut [])
        };
        let first = ask(&[], None);
        assert_eq!((first.reshape, first.length, first.end), (true, 2, 2));
        let second = ask(&glyphs(2, 10.), Some((first.length, first.end)));
        assert_eq!((second.reshape, second.length, second.line.width), (false, 2, 20.));
        let wider = ask(&glyphs(2, 11.), Some((first.length, first.end)));
        assert_eq!((wider.reshape, wider.length, wider.line.kept), (false, 1, -1));
    }

    #[test]
    fn one_direction_lines_place_clusters_from_their_own_side() {
        let cs = word(&[4., 6., 10.]);
        let (ltr, count) = line(&cs, false, &[]);
        assert_eq!(ltr.iter().map(|g| (g.location, g.x, g.rtl)).collect::<Vec<_>>(), [(0, 0., false), (1, 4., false), (2, 10., false)]);
        assert_eq!((count, ltr[0].logical, ltr[2].logical), (3, 0, 2));
        let (rtl, count) = line(&cs, true, &[]);
        assert_eq!(rtl.iter().map(|g| (g.location, g.x, g.rtl)).collect::<Vec<_>>(), [(2, 0., true), (1, 10., true), (0, 16., true)]);
        assert_eq!((count, rtl[0].logical, rtl[1].logical, rtl[2].logical), (3, 2, 1, 0));
        assert_eq!(primary(&rtl, 3, 3, 0), (20., 20.));
        assert_eq!(primary(&rtl, 3, 3, 1), (16., 16.));
        assert_eq!(primary(&rtl, 3, 3, 3), (0., 0.));
    }

    #[test]
    fn hanging_blanks_of_a_right_to_left_line_start_left_of_zero() {
        let mut cs = word(&[5., 5., 3.]);
        cs[2].whitespace = 1;
        cs[2].blank = 1;
        let (gs, _) = line(&cs, true, &[]);
        assert_eq!(gs.iter().map(|g| g.x).collect::<Vec<_>>(), [-3., 0., 5.]);
    }

    #[test]
    fn a_boundary_between_directions_has_two_carets() {
        let cs = word(&[2., 2., 3., 3., 2.]);
        let (gs, count) = line(&cs, false, &[0, 0, 1, 1, 0]);
        assert_eq!(gs.iter().map(|g| (g.location, g.x)).collect::<Vec<_>>(), [(0, 0.), (1, 2.), (3, 4.), (2, 7.), (4, 10.)]);
        assert_eq!(primary(&gs, count, 5, 2), (10., 4.));
        assert_eq!(primary(&gs, count, 5, 3), (7., 7.));
        assert_eq!(primary(&gs, count, 5, 4), (10., 4.));
        assert_eq!(primary(&gs, count, 5, 5), (12., 12.));
        assert_eq!(primary(&gs, count, 5, 9), (12., 12.));
        assert_eq!(primary(&gs, count, 5, -4), (0., 0.));
    }

    #[test]
    fn a_point_snaps_at_the_middle_of_a_cluster_and_mirrors_for_right_to_left() {
        let cs = word(&[2., 2., 4., 4., 2.]);
        let (gs, _) = line(&cs, false, &[0, 0, 1, 1, 0]);
        assert_eq!(character(&gs, 0.99, -1), 0);
        assert_eq!(character(&gs, 1., -1), 1);
        assert_eq!(character(&gs, 5.99, -1), 4);
        assert_eq!(character(&gs, 6., -1), 3);
        assert_eq!(character(&gs, 9.99, -1), 3);
        assert_eq!(character(&gs, 10., -1), 2);
        assert_eq!(character(&gs, -50., -1), 0);
        assert_eq!(character(&gs, 50., -1), 5);
        assert_eq!(character(&[], 3., 7), 7);
        assert_eq!(glyph(&gs, 4.), Hit { character: 0, location: 3, found: true });
        assert_eq!(glyph(&gs, 14.), Hit::default());
        assert_eq!(glyph(&gs, -0.1), Hit::default());
    }

    #[test]
    fn tokens_take_room_but_no_carets_hits_or_extents() {
        let mut cs = vec![cluster(0, 1, 4.), cluster(1, 1, 4.), cluster(0, 1, 6.), cluster(7, 1, 4.)];
        cs[2].token = 1;
        let (gs, count) = line(&cs, false, &[]);
        assert_eq!((count, gs[0].logical, gs[1].logical, gs[2].logical, gs[3].logical), (3, 0, 1, 3, -1));
        assert_eq!(character(&gs, 10., -1), 7);
        assert_eq!(glyph(&gs, 10.), Hit::default());
        assert_eq!(extent(&gs, 0, 8), Extent { min: 0., max: 18., found: true });
        assert_eq!(extent(&gs, 0, 1), Extent { min: 0., max: 4., found: true });
        assert_eq!(extent(&gs, 2, 5), Extent::default());
        assert_eq!(primary(&gs, count, 8, 1), (4., 4.));
        assert_eq!(primary(&gs, count, 8, 2), (0., 0.));
        assert_eq!(primary(&gs, count, 8, 4), (0., 0.));
        assert_eq!(primary(&gs, count, 8, 7), (14., 8.));
        assert_eq!(primary(&gs, count, 8, 8), (18., 18.));
        let mut all = word(&[3., 3.]);
        all.iter_mut().for_each(|c| c.token = 1);
        let (gs, count) = line(&all, false, &[]);
        assert_eq!((count, caret(&gs, count, 0, 2, 1), character(&gs, 1., 9)), (0, Caret::default(), 9));
    }

    #[test]
    fn a_line_cut_at_its_start_has_no_caret_before_the_kept_text() {
        let mut cs = vec![cluster(0, 1, 6.), cluster(5, 1, 4.), cluster(6, 1, 4.)];
        cs[0].token = 1;
        let (gs, count) = line(&cs, false, &[]);
        assert_eq!(primary(&gs, count, 7, 0), (0., 0.));
        assert_eq!(primary(&gs, count, 7, 5), (6., 6.));
        assert_eq!(primary(&gs, count, 7, 7), (14., 14.));
        let end = vec![cluster(0, 1, 4.), cluster(1, 1, 4.)];
        let (gs, count) = line(&end, false, &[]);
        assert_eq!(primary(&gs, count, 7, 2), (8., 8.));
        assert_eq!(primary(&gs, count, 7, 5), (0., 0.));
        assert_eq!(primary(&gs, count, 7, 7), (0., 0.));
    }

    #[test]
    fn surrogate_pairs_and_marks_of_no_width_keep_their_whole_range() {
        let cs = [cluster(0, 2, 10.), cluster(2, 3, 0.), cluster(5, 1, 4.)];
        let (gs, count) = line(&cs, false, &[]);
        assert_eq!(primary(&gs, count, 6, 1), (0., 0.));
        assert_eq!(primary(&gs, count, 6, 2), (10., 10.));
        assert_eq!(primary(&gs, count, 6, 4), (10., 10.));
        assert_eq!(primary(&gs, count, 6, 5), (10., 10.));
        assert_eq!(character(&gs, 4.99, -1), 0);
        assert_eq!(character(&gs, 5., -1), 2);
        assert_eq!(character(&gs, 10., -1), 5);
        assert_eq!(glyph(&gs, 10.), Hit { character: 0, location: 5, found: true });
        assert_eq!(extent(&gs, 2, 3), Extent { min: 10., max: 10., found: true });
    }

    #[test]
    fn runs_join_neighbours_of_one_direction_read_either_way() {
        let cs = word(&[2., 2., 3., 3., 2.]);
        let (gs, _) = line(&cs, false, &[0, 0, 1, 1, 0]);
        let mut out = [Run::default(); 5];
        assert_eq!(runs(&gs, &mut out), Some(3));
        assert_eq!(out[0], Run { location: 0, length: 2, min: 0., max: 4., rtl: false, token: false });
        assert_eq!(out[1], Run { location: 2, length: 2, min: 4., max: 10., rtl: true, token: false });
        assert_eq!(out[2], Run { location: 4, length: 1, min: 10., max: 12., rtl: false, token: false });
        let mut cut = vec![cluster(0, 1, 4.), cluster(0, 1, 6.), cluster(1, 1, 4.)];
        cut[1].token = 1;
        let (gs, _) = line(&cut, false, &[]);
        assert_eq!(runs(&gs, &mut out), Some(3));
        assert!(out[1].token && !out[2].token);
        assert_eq!(runs(&gs, &mut out[..2]), None);
        assert_eq!(runs(&[], &mut []), Some(0));
    }

    #[test]
    fn moved_lines_answer_in_their_own_offsets() {
        let cs = [cluster(40, 1, 4.), cluster(41, 1, 6.)];
        let (gs, count) = line(&cs, false, &[]);
        let c = caret(&gs, count, 40, 2, 41);
        assert_eq!((c.primary, c.secondary), (4., 4.));
        assert_eq!(caret(&gs, count, 40, 2, 40), Caret::default());
        assert_eq!(character(&gs, 9., -1), 42);
        assert_eq!(extent(&gs, 41, 1), Extent { min: 4., max: 10., found: true });
    }

    #[test]
    fn only_a_line_of_mixed_directions_is_ordered_to_measure_it() {
        let cases: [(&str, bool, &[isize], bool); 5] = [
            ("plain words, 12 ", false, &[], false),
            ("\u{05D0}\u{05D1} \u{05D2}. ", true, &[1, 1, 1, 1, 1, 1], false),
            ("one \u{05D0}", false, &[0, 0, 0, 0, 1], true),
            ("\u{05D0} 12", true, &[1, 1, 2, 2], true),
            ("\u{05D0} one", true, &[1, 1, 2, 2, 2], true),
        ];
        for (text, rtl, levels, ordered) in cases {
            let cs: Vec<_> = text.chars().enumerate()
                .map(|(i, ch)| Shaped { whitespace: ch.is_whitespace() as u8, ..cluster(i as isize, 1, 10.) })
                .collect();
            let (mut line, mut placed) = (cs.clone(), vec![Placed::default(); cs.len()]);
            let drawn = lay(&cs, rtl, &mut levels.to_vec(), &mut line, &mut placed).unwrap();
            let measured = lay(&cs, rtl, &mut levels.to_vec(), &mut [], &mut []).unwrap();
            assert_eq!((drawn.ordered, measured.ordered), (ordered, ordered), "{text}");
            assert_eq!(Laid { kept: 0, ..drawn }, measured, "{text}");
            assert_eq!(drawn.kept, cs.len() as isize, "{text}");
        }
    }

    #[test]
    fn a_laid_line_moves_the_tabs_of_its_copy_to_their_stops() {
        let cs = [cluster(0, 1, 15.), Shaped { tab: 1, whitespace: 1, ..cluster(1, 1, 0.) }, cluster(2, 1, 15.)];
        let (mut moved, mut placed) = (cs, [Placed::default(); 3]);
        let drawn = lay(&cs, false, &mut [], &mut moved, &mut placed).unwrap();
        assert_eq!((drawn.width, moved[1].advance, placed[2].x), (43., 13., 28.));
        let measured = lay(&cs, false, &mut [], &mut cs.clone(), &mut []).unwrap();
        assert_eq!((measured.width, measured.kept, cs[1].advance), (43., 0, 0.));
        assert_eq!(lay(&cs, false, &mut [0], &mut [], &mut []), None);
    }

    #[test]
    fn wrong_sizes_place_nothing() {
        let cs = word(&[1., 1.]);
        let mut out = [Placed::default(); 2];
        assert_eq!(place(&cs, false, &[], &[], 0., &mut out[..1]), None);
        assert_eq!(place(&cs, false, &[0, 1], &[0], 0., &mut out), None);
        assert_eq!(place(&cs, false, &[0, 1], &[0, 5], 0., &mut out), None);
        assert_eq!(place(&[], false, &[], &[], 0., &mut []), Some(0));
        assert_eq!(caret(&out, 9, 0, 2, 1), Caret::default());
    }

    fn random(state: &mut u64, bound: usize) -> usize {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        (*state % bound as u64) as usize
    }

    fn paragraph(state: &mut u64) -> (Vec<Shaped>, Vec<Reading>) {
        let mut location = 0;
        let clusters: Vec<_> = (0..random(state, 14)).map(|_| {
            let length = 1 + random(state, 2) as isize;
            let (tab, space) = (random(state, 9) == 0, random(state, 4) == 0);
            let shaped = Shaped {
                location, length, style: random(state, 3) as isize,
                advance: if tab { 0. } else { random(state, 7) as f64 * 2.3 },
                tab: tab as u8, whitespace: (tab || space) as u8, color: random(state, 2) as u8, ..Default::default()
            };
            location += length;
            shaped
        }).collect();
        let rtl = random(state, 2) as isize;
        let mut parts = Vec::new();
        for end in 1..=location {
            if random(state, 8) != 0 {
                parts.push(Reading { end, level: random(state, 3) as isize, paragraph: rtl });
            }
        }
        (clusters, if random(state, 3) == 0 { Vec::new() } else { parts })
    }

    type Laying = (Laid, Vec<isize>, Vec<Shaped>, Vec<Placed>);

    fn separately(cs: &[Shaped], rtl: bool, mut levels: Vec<isize>, tabs: bool, draws: bool) -> Laying {
        let mut moved = if tabs { cs.to_vec() } else { Vec::new() };
        let mut placed = vec![Placed::default(); if draws { cs.len() } else { 0 }];
        let laid = lay(cs, rtl, &mut levels, &mut moved, &mut placed).unwrap();
        if !laid.ordered {
            levels.clear();
        }
        (laid, levels, moved, placed)
    }

    fn same(cs: &[Shaped]) -> Vec<(isize, isize, isize, u64, u8)> {
        cs.iter().map(|c| (c.location, c.length, c.style, c.advance.to_bits(), c.token)).collect()
    }

    #[test]
    fn one_step_lays_what_the_separate_steps_laid() {
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..4000 {
            let (cs, parts) = paragraph(&mut state);
            let first = random(&mut state, cs.len() + 1);
            let line = &cs[first..first + random(&mut state, cs.len() - first + 1)];
            let location = line.first().map_or(0, |c| c.location);
            let (tabs, draws) = (random(&mut state, 2) == 0, random(&mut state, 2) == 0);
            let rtl = Reading::right_to_left(&parts, location);
            let mut known = vec![0; if parts.is_empty() { 0 } else { line.len() }];
            if !Reading::levels(&parts, line, &mut known) {
                known.clear();
            }
            let old = separately(line, rtl, known, tabs, draws);
            let mut levels = vec![0; if parts.is_empty() { 0 } else { line.len() }];
            let mut moved = if tabs { vec![Shaped::default(); line.len()] } else { Vec::new() };
            let mut placed = vec![Placed::default(); if draws { line.len() } else { 0 }];
            let length = line.iter().map(|c| c.length).sum();
            let measured = read(&cs, &parts, location, length, &mut levels, &mut moved, &mut placed);
            assert_eq!((measured.count, measured.splits_run), (line.len(), false));
            let laid = measured.line;
            if !laid.ordered {
                levels.clear();
            }
            assert_eq!((laid, &levels, same(&moved), &placed), (old.0, &old.1, same(&old.2), &old.3));

            let mark: Vec<_> = (0..random(&mut state, 4))
                .map(|i| Shaped { location: i as isize, length: 1, advance: random(&mut state, 5) as f64, style: 1, ..Default::default() })
                .collect();
            let (room, truncation) = (random(&mut state, 40) as f64 - 4., random(&mut state, 3) as u8);
            let clip = stack::clip(line, &levels, room, truncation, rtl);
            let tokens = mark.iter().map(|&c| Shaped { token: 1, style: c.style + 3, ..c });
            let joined: Vec<_> = line[..clip.head].iter().copied().chain(tokens).chain(line[clip.tail..].iter().copied()).collect();
            let mut order = Vec::new();
            if !levels.is_empty() {
                order.extend_from_slice(&levels[..clip.head]);
                order.resize(clip.head + mark.len(), clip.level);
                order.extend_from_slice(&levels[clip.tail..]);
            }
            let old = separately(&joined, rtl, order, false, draws);
            let capacity = line.len() + mark.len();
            let mut clusters = vec![Shaped::default(); capacity];
            let mut order = vec![0; if levels.is_empty() { 0 } else { capacity }];
            let mut placed = vec![Placed::default(); if draws { capacity } else { 0 }];
            let new = cut(
                Line { clusters: line, levels: &levels, rtl, location, length },
                Mark { clusters: &mark, styles: 3 }, room, truncation,
                Kept { clusters: &mut clusters, levels: &mut order, placed: &mut placed },
            ).unwrap();
            clusters.truncate(new.count);
            order.truncate(if new.line.ordered { new.count } else { 0 });
            placed.truncate(new.count);
            let start = line[..clip.head].last().map_or(location, |c| c.location + c.length);
            let end = line.get(clip.tail).map_or(location + length, |c| c.location).max(start);
            assert_eq!((new.line, &order, same(&clusters), &placed), (old.0, &old.1, same(&joined), &old.3));
            assert_eq!((new.start, new.end), (start, end));
        }
    }

    #[test]
    fn a_line_that_starts_or_ends_inside_a_joined_word_is_not_laid() {
        let word = [0, 1, 2].map(|location| Shaped { location, length: 1, advance: 4., joins: 1, ..Default::default() });
        let measured = |cs: &[Shaped], location, length| {
            let found = read(cs, &[], location, length, &mut [], &mut [], &mut []);
            (found.first, found.count, found.splits_run, found.line.width)
        };
        assert_eq!(measured(&word, 0, 3), (0, 3, false, 12.));
        assert_eq!(measured(&word, 1, 2), (1, 0, true, 0.));
        assert_eq!(measured(&word, 0, 2), (0, 0, true, 0.));
        assert_eq!(measured(&word, 3, 5), (3, 0, false, 0.));
        for change in [|c: &mut Shaped| c.joins = 0, |c: &mut Shaped| c.allowed = 1, |c: &mut Shaped| c.whitespace = 1] {
            let mut cs = word;
            change(&mut cs[0]);
            assert!(!measured(&cs, 1, 2).2);
            assert!(!line_range(&cs, &[], 1, 0, 100., true, 1).recheck);
        }
        assert!(line_range(&word, &[], 3, 0, 4., true, 3).recheck);
    }
}
