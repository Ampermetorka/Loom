use super::{
    shaping::{HOST, estimated, readings, scalar},
    source::{Attachment, Style, Text},
};
use crate::text::{
    line_fit::{Reading, Scalar, Shaped, index_at, line_range, prepare, resolve_tabs_from},
    line_geometry::{Laid, Placed, lay},
    stack::{FITS, clip, last_line},
};
use loom_text_tools::composed_sequence;
use std::{borrow::Cow, ops::Range, sync::Arc};

pub(super) struct Shown {
    pub glyphs: Vec<Placed>,
    pub kept: usize,
    pub laid: Laid,
    clusters: Vec<Shaped>,
    levels: Vec<isize>,
    rtl: bool,
}

impl Shown {
    pub fn ink(&self) -> f64 {
        self.laid.width - self.laid.trailing
    }

    fn new(
        clusters: Cow<'_, [Shaped]>,
        mut levels: Vec<isize>,
        rtl: bool,
        tabs: Option<f64>,
    ) -> Option<Self> {
        let mut clusters = clusters.into_owned();
        if let Some(from) = tabs {
            resolve_tabs_from(&mut clusters, rtl, from);
        }
        let mut glyphs = vec![Placed::default(); clusters.len()];
        let laid = lay(&clusters, rtl, &mut levels, &mut [], &mut glyphs)?;
        if !laid.ordered {
            levels.clear();
        }
        Some(Self {
            glyphs,
            kept: laid.kept as usize,
            laid,
            clusters,
            levels,
            rtl,
        })
    }

    fn cut(self, width: f64, mark: &Self) -> Self {
        if last_line(self.ink(), width, width, 0.) == FITS {
            return self;
        }
        let clip = clip(
            &self.clusters,
            &self.levels,
            width - mark.laid.width,
            0,
            self.rtl,
        );
        let token = mark.clusters.iter().map(|cluster| Shaped {
            token: 1,
            style: -1,
            ..*cluster
        });
        let count = token.len();
        let clusters: Vec<_> = self.clusters[..clip.head]
            .iter()
            .copied()
            .chain(token)
            .chain(self.clusters[clip.tail..].iter().copied())
            .collect();
        let levels = if self.levels.is_empty() {
            Vec::new()
        } else {
            [
                &self.levels[..clip.head],
                &vec![clip.level; count],
                &self.levels[clip.tail..],
            ]
            .concat()
        };
        Self::new(Cow::Owned(clusters), levels, self.rtl, None).unwrap_or(self)
    }
}

pub(super) struct Passage {
    units: Vec<u16>,
    pub offset: usize,
    runs: Vec<(usize, Arc<Style>)>,
    clusters: Vec<Shaped>,
    readings: Vec<Reading>,
    tabs: bool,
    pub items: Vec<(usize, Attachment)>,
}

impl Passage {
    pub fn new(text: &Text, range: Range<usize>, opens: bool, rtl: bool) -> Self {
        let context = if opens || range.is_empty() {
            None
        } else {
            Some(if rtl { 0x5d0 } else { 0x61 })
        };
        let offset = usize::from(context.is_some());
        let mut passage = Self {
            units: context
                .into_iter()
                .chain(text.units()[range.clone()].iter().copied())
                .collect(),
            offset,
            runs: Vec::new(),
            clusters: Vec::new(),
            readings: Vec::new(),
            tabs: false,
            items: Vec::new(),
        };
        for (part, style) in text.runs(range.clone()) {
            if offset > 0 && passage.runs.is_empty() {
                passage.runs.push((offset, Arc::new(style.letters())));
            }
            if let Some(item) = style.attachment {
                passage.items.extend(
                    (part.start - range.start..part.end - range.start).map(|unit| (unit, item)),
                );
            }
            passage
                .runs
                .push((part.end - range.start + offset, style.clone()));
        }
        let string = String::from_utf16_lossy(&passage.units);
        passage.clusters = passage.shape(0..passage.units.len());
        let (breaks, fallback, parts) = match HOST.get() {
            Some(host) => ((host.breaks)(&string), Vec::new(), (host.readings)(&string)),
            None => (Vec::new(), passage.scalars(), readings(&string)),
        };
        passage.readings = parts;
        passage.tabs = prepare(
            &mut passage.clusters,
            0,
            &passage.units,
            0,
            &breaks,
            &fallback,
        )
        .is_some_and(|breaks| breaks.tabs);
        passage
    }

    pub fn unit(&self, at: usize) -> u16 {
        self.units[at + self.offset]
    }

    pub fn ink_end(&self, visible: &Range<usize>) -> usize {
        visible.start + ink_end(&self.units[visible.start + self.offset..visible.end + self.offset])
    }

    pub fn style(&self, index: isize) -> Option<&Arc<Style>> {
        self.runs
            .get(usize::try_from(index).ok()?)
            .map(|run| &run.1)
    }

    fn scalars(&self) -> Vec<Scalar> {
        self.clusters
            .iter()
            .map(|cluster| {
                let end = (cluster.location + cluster.length) as usize;
                let is_pair = end > 1
                    && self.units[end - 1] & 0xfc00 == 0xdc00
                    && self.units[end - 2] & 0xfc00 == 0xd800;
                match char::decode_utf16(
                    self.units[end - 1 - usize::from(is_pair)..end]
                        .iter()
                        .copied(),
                )
                .next()
                {
                    Some(Ok(letter)) => scalar(letter),
                    _ => Scalar {
                        value: self.units[end - 1].into(),
                        ..Scalar::default()
                    },
                }
            })
            .collect()
    }

    fn shape(&self, range: Range<usize>) -> Vec<Shaped> {
        let start_of = |run: usize| run.checked_sub(1).map_or(0, |before| self.runs[before].0);
        let mut clusters = Vec::with_capacity(range.len());
        let mut push = |place: Range<usize>, advance: f64, color: bool, style: usize| {
            let units = &self.units[place.clone()];
            clusters.push(Shaped {
                location: place.start as isize,
                length: place.len() as isize,
                style: style as isize,
                advance,
                whitespace: units
                    .iter()
                    .all(|&unit| char::from_u32(unit.into()).is_some_and(char::is_whitespace))
                    .into(),
                tab: (units == [9]).into(),
                color: color.into(),
                ..Shaped::default()
            });
        };
        let mut first = self.runs.partition_point(|run| run.0 <= range.start);
        while first < self.runs.len() && start_of(first) < range.end {
            let style = &self.runs[first].1;
            let start = range.start.max(start_of(first));
            if let Some(item) = style.attachment {
                push(
                    start..range.end.min(self.runs[first].0),
                    item.width.floor(),
                    false,
                    first,
                );
                first += 1;
                continue;
            }
            let mut last = first;
            while last + 1 < self.runs.len()
                && self.runs[last].0 < range.end
                && self.runs[last + 1].1.shapes_like(style)
            {
                last += 1;
            }
            let part = start..range.end.min(self.runs[last].0);
            let text = String::from_utf16_lossy(&self.units[part.clone()]);
            let letters = match HOST.get() {
                Some(host) if !style.font.face.is_empty() => {
                    (host.letters)(&text, &style.font, style.kern)
                }
                _ => estimated(&text, &style.font, style.kern),
            };
            for letter in letters {
                let place = part.start + letter.start..part.start + letter.start + letter.length;
                if place.is_empty() || place.end > part.end {
                    continue;
                }
                while first < last && self.runs[first].0 <= place.start {
                    first += 1;
                }
                let advance = if self.units[place.start] == 9 {
                    0.
                } else {
                    letter.advance
                };
                push(place, advance, letter.color, first);
            }
            first = last + 1;
        }
        clusters
    }

    fn splits(&self, index: usize) -> bool {
        let Some([before, after]) = index
            .checked_sub(1)
            .and_then(|start| self.clusters.get(start..start + 2))
        else {
            return false;
        };
        let alike = || match (self.style(before.style), self.style(after.style)) {
            (Some(one), Some(other)) => one.shapes_like(other),
            _ => false,
        };
        before.allowed == 0 && before.whitespace == 0 && after.whitespace == 0 && alike()
    }

    fn part(&self, start: usize, count: usize, from: f64) -> Option<Shown> {
        let end = self.units.len().min(start + count);
        let (first, last) = (
            index_at(&self.clusters, start as isize),
            index_at(&self.clusters, end as isize),
        );
        let clusters = if self.splits(first) || self.splits(last) {
            Cow::Owned(self.shape(start..end))
        } else {
            Cow::Borrowed(&self.clusters[first..last.max(first)])
        };
        let mut levels = Vec::new();
        if !self.readings.is_empty() {
            levels.resize(clusters.len(), 0);
            if !Reading::levels(&self.readings, &clusters, &mut levels) {
                levels.clear();
            }
        }
        Shown::new(
            clusters,
            levels,
            Reading::right_to_left(&self.readings, start as isize),
            self.tabs.then_some(from),
        )
    }

    fn inked(&self, start: usize, count: usize, from: f64) -> f64 {
        let end = ink_end(&self.units[start..start + count]);
        self.part(start, end, from)
            .filter(|_| end > 0)
            .map_or(0., |line| line.laid.width)
    }

    fn suggested(&self, start: usize, width: f64, from: f64) -> usize {
        let shifted = self.tabs && from != 0.;
        let fit = |limit| {
            line_range(
                &self.clusters,
                &self.readings,
                self.units.len() as isize,
                start as isize,
                if shifted { width + 28. } else { width },
                true,
                limit,
            )
        };
        let mut line = fit(self.clusters.len());
        while line.end > line.first + 1
            && (shifted || line.check_tabs || self.splits(line.first) || self.splits(line.end))
        {
            let length = line.length as usize;
            let fits = if shifted {
                self.inked(start, length, from) <= width
            } else {
                self.part(start, length, from)
                    .is_none_or(|part| part.ink() <= width)
            };
            if fits {
                break;
            }
            line = fit(line.end - 1);
        }
        line.length as usize
    }

    pub fn line(&self, at: usize, count: usize, cut: Option<f64>, from: f64) -> Option<Shown> {
        if count == 0 {
            return None;
        }
        let line = self.part(at + self.offset, count, from)?;
        let Some(width) = cut else { return Some(line) };
        let style = &self.runs[self.runs.partition_point(|run| run.0 <= at + self.offset)].1;
        let mut mark = Text::default();
        mark.replace(0..0, &[0x2026], [(1, Arc::new(style.letters()))]);
        Some(line.cut(width, &Self::new(&mark, 0..1, true, false).part(0, 1, 0.)?))
    }

    pub fn count(&self, at: usize, width: f64, from: f64) -> usize {
        if self.units.len() <= self.offset {
            return 0;
        }
        let start = at + self.offset;
        let least = composed_sequence(&self.units, start).len();
        let mut count = self
            .suggested(start, width, from)
            .max(least)
            .min(self.units.len() - start);
        if count == least {
            count += self.units[start + count..]
                .iter()
                .take_while(|&&unit| is_space(unit))
                .count();
        }
        if !self.units[start..start + count].contains(&9) {
            return count;
        }
        let end = start + ink_end(&self.units[start..start + count]);
        let tab = self.part(start, count, from).and_then(|line| {
            line.glyphs
                .iter()
                .filter(|glyph| {
                    let at = glyph.location as usize;
                    at > start
                        && self.units[at] == 9
                        && (glyph.advance < 0.01
                            || at >= end && glyph.x + glyph.advance - glyph.x.min(0.) > width)
                })
                .map(|glyph| glyph.location as usize)
                .min()
        });
        tab.map_or(count, |tab| least.max(tab - start))
    }
}

pub(super) fn is_space(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x3000 | 0x2000..=0x2006 | 0x2008..=0x200a)
}

fn ink_end(units: &[u16]) -> usize {
    units
        .iter()
        .rposition(|&unit| !is_space(unit) && unit != 9)
        .map_or(0, |last| last + 1)
}
