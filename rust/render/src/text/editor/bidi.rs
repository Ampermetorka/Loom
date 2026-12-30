use crate::text::line_geometry::Caret;
use loom_runtime::controls::editing::Caret as Place;
use std::ops::Range;

pub(super) struct Bidi {
    pub range: Range<usize>,
    pub full: Range<usize>,
    pub base: bool,
    pub runs: Vec<Range<usize>>,
    pub stops: Vec<(usize, Caret)>,
}

impl Bidi {
    pub fn holds(&self, index: usize) -> bool {
        (self.range.start..=self.range.end).contains(&index)
    }

    fn caret(&self, index: usize) -> Caret {
        self.stops
            .iter()
            .rfind(|stop| stop.0 <= index)
            .map_or(Caret::default(), |stop| stop.1)
    }

    pub fn step(&self, from: f64, right: bool, length: usize) -> Option<Place> {
        let wraps = self.range.end == self.full.end && self.full.end < length;
        let leading = self.stops.iter().map(|&(index, caret)| {
            (
                Place {
                    index,
                    upstream: wraps && index == self.range.end,
                },
                caret.primary,
            )
        });
        let trailing = self.stops.iter().map(|&(index, caret)| {
            (
                Place {
                    index,
                    upstream: true,
                },
                caret.secondary,
            )
        });
        let ahead = |x: f64, other: f64| {
            if right {
                x > other + 0.5
            } else {
                x < other - 0.5
            }
        };
        leading
            .chain(trailing)
            .filter(|place| ahead(place.1, from))
            .reduce(|best, place| if ahead(best.1, place.1) { place } else { best })
            .map(|best| best.0)
    }

    pub fn target(&self, from: Place, right: bool, units: &[u16]) -> Place {
        let caret = self.caret(from.index);
        if let Some(next) = self.step(
            if from.upstream {
                caret.secondary
            } else {
                caret.primary
            },
            right,
            units.len(),
        ) {
            return next;
        }
        if right != self.base {
            let end = self.full.end;
            return if end < units.len() || end > self.range.end {
                Place {
                    index: end,
                    upstream: false,
                }
            } else {
                from
            };
        }
        match self.full.start.checked_sub(1) {
            Some(before) if units[before] == 0x0a => Place {
                index: before,
                upstream: false,
            },
            Some(before) => Place {
                index: before + 1,
                upstream: true,
            },
            None => from,
        }
    }

    pub fn index(
        &self,
        x: f64,
        left: f64,
        right: f64,
        mut frame: impl FnMut(&Range<usize>) -> Option<(f64, f64)>,
    ) -> Option<usize> {
        let (first, last) = if self.base {
            (self.range.end, self.range.start)
        } else {
            (self.range.start, self.range.end)
        };
        if x >= right {
            return Some(last);
        }
        if x < left {
            return Some(first);
        }
        let mut nearest: Option<(f64, usize)> = None;
        for pair in self.stops.windows(2) {
            let letter = pair[0].0..pair[1].0;
            let Some((min, max)) = frame(&letter) else {
                continue;
            };
            let rtl = self.runs.iter().any(|run| run.contains(&letter.start));
            let (before, after) = if rtl {
                (letter.end, letter.start)
            } else {
                (letter.start, letter.end)
            };
            if x >= min && x < max {
                return Some(if x < (min + max) / 2. { before } else { after });
            }
            for (edge, index) in [(min, before), (max, after)] {
                if nearest.is_none_or(|nearest| (x - edge).abs() < nearest.0) {
                    nearest = Some(((x - edge).abs(), index));
                }
            }
        }
        nearest.map(|nearest| nearest.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARETS: [f64; 7] = [0., 10., 40., 30., 40., 50., 60.];

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn text() -> Vec<u16> {
        units("ab\u{5d0}\u{5d1}cd")
    }

    fn line(base: bool, full: Range<usize>) -> Bidi {
        let stops = CARETS
            .iter()
            .enumerate()
            .map(|(index, &x)| {
                (
                    index,
                    Caret {
                        primary: x,
                        secondary: x,
                    },
                )
            })
            .collect();
        Bidi {
            range: 0..6,
            full,
            base,
            runs: vec![2..4],
            stops,
        }
    }

    fn frame(letter: &Range<usize>) -> Option<(f64, f64)> {
        let left = [0., 10., 30., 20., 40., 50.][letter.start];
        Some((left, left + 10.))
    }

    fn index(x: f64, base: bool) -> Option<usize> {
        line(base, 0..6).index(x, 0., 60., frame)
    }

    #[test]
    fn a_click_in_a_right_to_left_run_picks_the_mirrored_edge() {
        assert_eq!(
            [2., 8., 22., 28., 38.].map(|x| index(x, false)),
            [0, 1, 4, 3, 2].map(Some)
        );
    }

    #[test]
    fn a_click_outside_the_line_follows_the_paragraph_direction() {
        assert_eq!([index(70., false), index(-5., false)], [Some(6), Some(0)]);
        assert_eq!([index(70., true), index(-5., true)], [Some(0), Some(6)]);
    }

    #[test]
    fn a_click_between_glyphs_picks_the_nearest_edge() {
        let found = line(false, 0..6).index(25., 0., 60., |letter| match letter.start {
            0 | 1 => frame(letter),
            4 => Some((28., 38.)),
            _ => None,
        });
        assert_eq!(found, Some(4));
    }

    #[test]
    fn arrows_move_by_what_is_shown() {
        let target = |index, right| {
            line(false, 0..6)
                .target(
                    Place {
                        index,
                        upstream: false,
                    },
                    right,
                    &text(),
                )
                .index
        };
        assert_eq!(
            [target(3, true), target(3, false), target(1, true)],
            [2, 1, 3]
        );
    }

    #[test]
    fn arrows_leave_the_line_at_its_ends() {
        let target = |right, index, base, full, text: &[u16]| {
            let place = line(base, full).target(
                Place {
                    index,
                    upstream: false,
                },
                right,
                text,
            );
            (place.index, place.upstream)
        };
        assert_eq!(target(true, 6, false, 0..6, &text()), (6, false));
        assert_eq!(target(false, 0, false, 0..6, &text()), (0, false));
        assert_eq!(target(false, 0, false, 1..6, &text()), (1, true));
        assert_eq!(
            target(false, 0, false, 1..6, &units("\nb\u{5d0}\u{5d1}cd")),
            (0, false)
        );
        assert_eq!(target(false, 0, true, 0..6, &text()), (0, false));
    }
}
