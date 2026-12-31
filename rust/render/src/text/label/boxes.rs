use super::flow::{FlowSource, Paragraph};
use crate::{inline::Band, text::line_geometry::Run};

const JOINS: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    pub location: isize,
    pub length: isize,
}

impl Range {
    pub fn end(self) -> isize {
        self.location + self.length
    }

    pub fn shared(self, other: Range) -> Range {
        let location = self.location.max(other.location);
        let length = self.end().min(other.end()) - location;
        if length > 0 { Range { location, length } } else { Range::default() }
    }

    fn holds(self, location: isize) -> bool {
        self.location <= location && location < self.end()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub want: usize,
    pub line: usize,
    pub rect: [f64; 4],
}

#[derive(Clone, Copy)]
pub struct Placed<'a, L> {
    pub line: &'a L,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy)]
pub struct Drawing {
    pub width: f64,
    pub line_height: f64,
    pub box_width: f64,
    pub right_to_left_inset: f64,
    pub top_trailing: Option<[f64; 2]>,
}

#[derive(Clone, Copy)]
pub struct Styled {
    pub range: Range,
    pub strikethrough: bool,
    pub underline: bool,
    pub cap_height: f64,
}

#[derive(Clone, Copy)]
pub struct Marks<'a> {
    pub runs: &'a [Styled],
    pub embedded: &'a [Range],
    pub underlined: &'a [Range],
    pub undecorated: &'a [Range],
    pub width: f64,
    pub line_height: f64,
    pub scale: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    pub strikethrough: bool,
    pub run: usize,
    pub line: usize,
    pub range: Range,
    pub rect: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Embedded {
    pub index: usize,
    pub line: usize,
    pub range: Range,
    pub rect: [f64; 4],
}

#[derive(Default, Debug)]
pub struct Decorations {
    pub rules: Vec<Rule>,
    pub embedded: Vec<Embedded>,
}

fn range_of<S: FlowSource>(source: &S, line: &S::Line) -> Range {
    let measure = source.measure(line);
    Range { location: measure.start, length: measure.length }
}

fn pen<S: FlowSource>(source: &S, line: &S::Line, flush: f64, width: f64) -> f64 {
    ((width - source.measure(line).ink()) * flush).max(0.)
}

fn joined(mut spans: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut found: Vec<[f64; 2]> = Vec::with_capacity(spans.len());
    for span in spans {
        match found.last_mut() {
            Some(last) if span[0] <= last[1] + JOINS => last[1] = last[1].max(span[1]),
            _ => found.push(span),
        }
    }
    found
}

fn mixed<S: FlowSource>(source: &mut S, line: &S::Line) -> Option<Vec<Run>> {
    if !source.direction(line)[1] {
        return None;
    }
    let runs = source.runs(line);
    runs.iter().any(|run| !run.rtl).then_some(runs)
}

fn run_range(run: &Run) -> Range {
    Range { location: run.location, length: run.length }
}

fn leading(run: &Run) -> (f64, f64) {
    if run.rtl { (run.max, run.min) } else { (run.min, run.max) }
}

pub fn spans<S: FlowSource>(
    source: &mut S,
    line: &S::Line,
    range: Range,
    skips_tokens: bool,
) -> Vec<[f64; 2]> {
    let mut found = Vec::new();
    for run in mixed(source, line).unwrap_or_default() {
        let part = range.shared(run_range(&run));
        if part.length <= 0 || skips_tokens && run.token {
            continue;
        }
        let (first, last) = leading(&run);
        let start = if part.location == run.location {
            first
        } else {
            source.caret(line, part.location).primary
        };
        let end = if part.end() == run_range(&run).end() {
            last
        } else {
            source.caret(line, part.end()).primary
        };
        if start != end {
            found.push([start.min(end), start.max(end)]);
        }
    }
    if found.is_empty() {
        let start = source.caret(line, range.location).primary;
        let end = source.caret(line, range.end()).primary;
        return vec![[start.min(end), start.max(end)]];
    }
    joined(found)
}

pub fn segments<S: FlowSource>(source: &mut S, line: &S::Line, ranges: &[Range]) -> Vec<[f64; 2]> {
    ranges
        .iter()
        .map(|&range| {
            let found = spans(source, line, range, false);
            let start = found.first().map_or(0., |span| span[0]);
            [start, found.last().map_or(0., |span| span[1]) - start]
        })
        .collect()
}

pub fn frames<S: FlowSource>(
    source: &mut S,
    lines: &[Placed<S::Line>],
    ranges: &[Range],
) -> Vec<Area> {
    let mut found = Vec::new();
    for (line, at) in lines.iter().enumerate() {
        let shown = range_of(source, at.line);
        if ranges.iter().all(|range| range.shared(shown).length <= 0) {
            continue;
        }
        let [ascent, descent, _] = source.heights(at.line);
        let runs = mixed(source, at.line);
        for (want, &range) in ranges.iter().enumerate() {
            if range.shared(shown).length <= 0 {
                continue;
            }
            let found_spans = match &runs {
                Some(runs) => joined(
                    runs.iter()
                        .filter(|run| !run.token)
                        .filter_map(|run| {
                            let part = range.shared(run_range(run));
                            if part.length <= 0 {
                                return None;
                            }
                            let ink = if part == run_range(run) {
                                [run.min, run.max]
                            } else {
                                let ink = source.extent(at.line, part.location, part.length);
                                ink.found.then_some([ink.min, ink.max])?
                            };
                            (ink[0] != ink[1]).then_some(ink)
                        })
                        .collect(),
                ),
                None => {
                    let ink = source.extent(at.line, range.location, range.length);
                    if ink.found { vec![[ink.min, ink.max]] } else { Vec::new() }
                }
            };
            found.extend(found_spans.into_iter().map(|[start, end]| Area {
                want,
                line,
                rect: [at.x + start, at.y - ascent, end - start, ascent + descent],
            }));
        }
    }
    found
}

pub fn media<S: FlowSource>(
    source: &mut S,
    lines: &[Placed<S::Line>],
    ranges: &[Range],
    truncated: bool,
) -> Vec<Option<[f64; 4]>> {
    let mut found = vec![None; ranges.len()];
    for at in lines {
        let shown = range_of(source, at.line);
        let [ascent, descent, _] = source.heights(at.line);
        for (&range, slot) in ranges.iter().zip(&mut found) {
            if slot.is_some() || shown.shared(range) != range {
                continue;
            }
            let ink = source.extent(at.line, range.location, range.length);
            let shifted = shown.location != range.location;
            let mut secondary = 0.;
            if (!ink.found || shifted) && (truncated || !ink.found || ink.min <= 0.) {
                let caret = source.caret(at.line, range.location);
                if shifted && caret.primary == 0. {
                    continue;
                }
                secondary = caret.secondary;
            }
            let (left, right) = if ink.found {
                (ink.min.floor(), ink.max.ceil())
            } else {
                (secondary.floor(), source.caret(at.line, range.end()).secondary.ceil())
            };
            if (right - left).abs() >= 200. {
                continue;
            }
            let band = Band { origin: [0., 0.], ascent, descent };
            let rect = band.placement(left.min(right), left.max(right), true, None, 0.);
            *slot = Some([rect.x + at.x.floor(), rect.y + at.y, rect.width, rect.height]);
        }
    }
    found
}

pub fn widest<S: FlowSource>(source: &mut S, lines: &[&S::Line]) -> Result<f64, S::Stop> {
    let mut widest = 0f64;
    for line in lines {
        let start = source.measure(line).start;
        let (contents_end, _) = source.paragraph(start)?;
        let ink = source.extent(line, start, contents_end - start);
        if ink.found {
            widest = widest.max(ink.max - ink.min);
        }
    }
    Ok(widest)
}

pub fn carets<S: FlowSource>(source: &mut S, line: &S::Line) -> Vec<[f64; 2]> {
    let shown = range_of(source, line);
    (shown.location..=shown.end())
        .map(|index| {
            let caret = source.caret(line, index);
            [caret.primary, caret.secondary]
        })
        .collect()
}

fn areas<S: FlowSource>(
    paragraph: &Paragraph<S::Line>,
    source: &mut S,
    drawing: &Drawing,
    ranges: &[Range],
    origin: impl Fn(&S, usize) -> f64,
    mut measure: impl FnMut(&mut S, &S::Line, Range) -> Vec<[f64; 2]>,
) -> Vec<Area> {
    let mut found = vec![Vec::new(); ranges.len()];
    for (line, row) in paragraph.rows.iter().enumerate() {
        let shown = Range { location: row.start, length: row.length };
        for (want, range) in ranges.iter().enumerate() {
            let part = range.shared(shown);
            if part.length <= 0 {
                continue;
            }
            let [_, descent, leading] = source.heights(&row.line);
            let x = origin(source, line);
            let y = row.y - drawing.line_height + 2.;
            let height = drawing.line_height + (descent - leading).ceil();
            for [start, end] in measure(source, &row.line, part) {
                found[want].push(Area { want, line, rect: [start + x, y, end - start, height] });
            }
        }
    }
    found.concat()
}

pub fn text_areas<S: FlowSource>(
    source: &mut S,
    paragraph: &Paragraph<S::Line>,
    drawing: &Drawing,
    ranges: &[Range],
) -> Vec<Area> {
    let origin = |_: &S, line: usize| paragraph.rows[line].x;
    areas(paragraph, source, drawing, ranges, origin, |source, line, part| {
        let start = source.caret(line, part.location);
        let end = source.caret(line, part.end());
        if start.primary != end.primary {
            return vec![[start.primary.min(end.primary), start.primary.max(end.primary)]];
        }
        let edges = [start.secondary, end.secondary];
        let low = edges.iter().fold(start.primary, |low, &edge| low.min(edge));
        let high = edges.iter().fold(start.primary, |high, &edge| high.max(edge));
        vec![[low, high]]
    })
}

fn drawn_x<S: FlowSource>(
    source: &S,
    paragraph: &Paragraph<S::Line>,
    drawing: &Drawing,
    line: usize,
) -> f64 {
    let row = &paragraph.rows[line];
    let mut x = pen(source, &row.line, row.flush, drawing.width);
    if row.flush == 1.
        && let Some([width, height]) = drawing.top_trailing
        && row.y + drawing.line_height <= height
    {
        x -= width;
    }
    let holds = |y: f64, height: f64| {
        row.x >= 0. && row.x < drawing.box_width && row.y >= y && row.y < y + height
    };
    if row.rtl && paragraph.boxes.iter().any(|block| holds(block.y, block.height)) {
        x -= drawing.right_to_left_inset;
    }
    x + row.x
}

pub fn cover_areas<S: FlowSource>(
    source: &mut S,
    paragraph: &Paragraph<S::Line>,
    drawing: &Drawing,
    ranges: &[Range],
) -> Vec<Area> {
    let origin = |source: &S, line: usize| drawn_x(source, paragraph, drawing, line);
    areas(paragraph, source, drawing, ranges, origin, |source, line, part| {
        let found = spans(source, line, part, true);
        let ink = source.extent(line, part.location, part.length);
        let (Some(first), Some(last)) = (found.first(), found.last()) else { return found };
        let (left, right) = (first[0], last[1]);
        if !ink.found || ink.min >= left - JOINS && ink.max <= right + JOINS {
            return found;
        }
        vec![[left.min(ink.min), right.max(ink.max)]]
    })
}

fn after(ranges: &[Range], location: isize) -> usize {
    ranges.partition_point(|range| range.end() <= location)
}

fn within(ranges: &[Range], location: isize) -> bool {
    ranges.get(after(ranges, location)).is_some_and(|range| range.holds(location))
}

fn rule<S: FlowSource>(
    source: &mut S,
    line: &S::Line,
    last: bool,
    frame_width: f64,
    range: Range,
    height: f64,
) -> Option<[f64; 4]> {
    let lower = source.caret(line, range.location).primary.floor();
    let mut upper = source.caret(line, range.end()).primary.ceil();
    if last {
        if lower > 0. && upper == 0. {
            let ink = source.extent(line, range.location, range.length);
            if !(ink.found && ink.min + ink.max < lower * 2.) {
                upper = frame_width;
            }
        }
        if lower == 0. && !range.holds(source.character(line, lower)) {
            return None;
        }
    }
    Some([lower.min(upper), 0., (upper - lower).abs(), height])
}

fn picture<S: FlowSource>(source: &mut S, line: &S::Line, range: Range) -> Option<[f64; 4]> {
    let shown = range_of(source, line);
    let start = source.caret(line, range.location);
    if range.location < shown.location
        || range.end() > shown.end()
        || shown.location != range.location && start.primary == 0.
    {
        return None;
    }
    let ink = source.extent(line, range.location, range.length);
    let (left, right) = if ink.found {
        (ink.min.floor(), ink.max.ceil())
    } else {
        (start.secondary.floor(), source.caret(line, range.end()).secondary.ceil())
    };
    if (right - left).abs() >= 200. {
        return None;
    }
    let mut width = (right - left).abs().floor();
    if width as i64 % 2 != 0 {
        width += 1.;
    }
    let [ascent, descent, _] = source.heights(line);
    let height = ascent + descent;
    let y = (descent - height).floor();
    Some([left.min(right) + 1. - 2., y - 2., width + 4., height.ceil() + 4.])
}

pub fn decorations<S: FlowSource>(
    source: &mut S,
    paragraph: &Paragraph<S::Line>,
    marks: &Marks,
) -> Decorations {
    let mut found = Decorations::default();
    for (line, row) in paragraph.rows.iter().enumerate() {
        let shown = Range { location: row.start, length: row.length };
        let first = marks.runs.partition_point(|run| run.range.end() <= shown.location);
        for (number, run) in marks.runs.iter().enumerate().skip(first) {
            if run.range.location >= shown.end() {
                break;
            }
            let range = run.range.shared(shown);
            if range.length <= 0 {
                continue;
            }
            let mut pictured = Vec::new();
            let mut index = after(marks.embedded, range.location);
            while let Some(&embedded) = marks.embedded.get(index)
                && embedded.location < range.end()
            {
                pictured.push((index, embedded.shared(range)));
                index += 1;
            }
            if !row.last && within(marks.undecorated, range.location) {
                continue;
            }
            for &(index, part) in &pictured {
                if let Some([x, y, width, height]) = picture(source, &row.line, part) {
                    let pen = pen(source, &row.line, row.flush, marks.width).floor();
                    let mut rect = [x + row.x + pen, y + row.y, width, height];
                    if let Some(scale) = marks.scale {
                        rect = rect.map(|side| (side * scale).floor() / scale);
                    }
                    found.embedded.push(Embedded { index, line, range: part, rect });
                }
            }
            let under = run.underline || within(marks.underlined, range.location);
            let strike = pictured.is_empty() && run.strikethrough;
            let wanted = [
                strike.then_some((true, run.cap_height)),
                under.then_some((false, marks.line_height)),
            ];
            for (strikethrough, height) in wanted.into_iter().flatten() {
                if let Some(rect) = rule(source, &row.line, row.last, row.width, range, height) {
                    found.rules.push(Rule { strikethrough, run: number, line, range, rect });
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
