use crate::curve::{Curve, CurveKind, Preset, SpringCurve};
use std::sync::LazyLock;

const DURATION: f64 = 0.2;
const TOP: f64 = 7.0;
const RISE: f64 = 5.0;
const SMALLEST: f64 = 0.1;
const LEAST: f64 = 0.01;
const CELL_SIDE: f64 = 40.0;

static GROWTH: LazyLock<SpringCurve> =
    LazyLock::new(|| SpringCurve::settling_in(5.0, 900.0, 88.0, DURATION));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeDigitPose {
    pub rise: f64,
    pub scale: f64,
    pub opacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeDigit {
    pub digit: u8,
    pub pose: CodeDigitPose,
}

pub struct CodeDigitMotion;

impl CodeDigitMotion {
    pub const EASE: Curve = Curve::new(CurveKind::Preset(Preset::EaseOut), DURATION, 0.0);

    pub fn frame(width: f64, height: f64) -> [f64; 4] {
        [((CELL_SIDE - width) / 2.0).round(), TOP, width, height]
    }

    pub fn entering(elapsed: f64) -> CodeDigitPose {
        if elapsed >= DURATION {
            return CodeDigitPose { rise: 0.0, scale: 1.0, opacity: 1.0 };
        }
        let shown = Self::EASE.progress(elapsed);
        let left = GROWTH.remaining(elapsed.max(0.0));
        CodeDigitPose {
            rise: RISE * (1.0 - shown),
            scale: 1.0 - (1.0 - SMALLEST) * left,
            opacity: shown,
        }
    }

    pub fn leaving(elapsed: f64, from_opacity: f64) -> CodeDigitPose {
        let left = 1.0 - Self::EASE.progress(elapsed);
        CodeDigitPose { rise: 0.0, scale: LEAST + (1.0 - LEAST) * left, opacity: from_opacity * left }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeDigitPlay {
    pub digit: u8,
    pub turn: u8,
    pub start: f64,
    entered: Option<f64>,
}

impl CodeDigitPlay {
    pub const DURATION: f64 = DURATION;

    pub fn is_playing(&self, time: f64) -> bool {
        time < self.start + DURATION
    }

    pub fn is_leaving(&self) -> bool {
        self.entered.is_some()
    }

    pub fn pose(&self, elapsed: f64) -> CodeDigitPose {
        let Some(entered) = self.entered else { return CodeDigitMotion::entering(elapsed) };
        let before = self.start - entered;
        if before >= DURATION {
            return CodeDigitMotion::leaving(elapsed, 1.0);
        }
        let from = CodeDigitMotion::entering(before);
        let left = 1.0 - CodeDigitMotion::EASE.progress(elapsed);
        CodeDigitPose {
            rise: CodeDigitMotion::entering(before + elapsed).rise,
            scale: LEAST + (from.scale - LEAST) * left,
            opacity: from.opacity * left,
        }
    }
}

#[derive(Clone, Debug)]
struct Cell {
    digit: Option<u8>,
    turn: u8,
    start: f64,
    leaving: Vec<CodeDigitPlay>,
}

impl Default for Cell {
    fn default() -> Self {
        Self { digit: None, turn: 0, start: f64::NEG_INFINITY, leaving: Vec::new() }
    }
}

impl Cell {
    fn show(&mut self, next: Option<u8>, time: f64) {
        self.leaving.retain(|item| CodeDigitCells::is_window(item.start, time));
        if self.digit == next {
            return;
        }
        if let Some(digit) = self.digit {
            self.leaving.push(CodeDigitPlay { digit, turn: self.turn, entered: Some(self.start), start: time });
        }
        self.digit = next;
        self.turn = self.turn.wrapping_add(1);
        self.start = time;
    }
}

#[derive(Clone, Debug, Default)]
pub struct CodeDigitCells {
    cells: Vec<Cell>,
}

impl CodeDigitCells {
    pub fn reset(&mut self) {
        self.cells.clear();
    }

    fn is_window(start: f64, time: f64) -> bool {
        time - start < DURATION
    }

    pub fn show(&mut self, digits: &[Option<u8>], time: f64) {
        let is_new = self.cells.is_empty();
        self.cells.resize_with(digits.len(), Cell::default);
        for (cell, &next) in self.cells.iter_mut().zip(digits) {
            if is_new {
                cell.digit = next;
            } else {
                cell.show(next, time);
            }
        }
    }

    pub fn differs(&self, digits: &[Option<u8>]) -> bool {
        !self.cells.is_empty() && !self.cells.iter().map(|cell| cell.digit).eq(digits.iter().copied())
    }

    pub fn digits(&self, cell: usize, time: f64) -> Vec<CodeDigit> {
        self.plays(cell).map(|play| CodeDigit { digit: play.digit, pose: play.pose(time - play.start) }).collect()
    }

    pub fn plays(&self, cell: usize) -> impl Iterator<Item = CodeDigitPlay> + '_ {
        self.cells.get(cell).into_iter().flat_map(|cell| {
            let leaving = cell.leaving.iter().copied();
            leaving.chain(cell.digit.map(|digit| CodeDigitPlay { digit, turn: cell.turn, start: cell.start, entered: None }))
        })
    }

    pub fn is_moving(&self, time: f64) -> bool {
        self.cells.iter().any(|cell| {
            !cell.leaving.is_empty()
                || (cell.digit.is_some() && Self::is_window(cell.start, time))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entering_and_leaving_match_swift_endpoints() {
        assert_eq!(CodeDigitMotion::frame(15.0, 31.0), [13.0, 7.0, 15.0, 31.0]);

        let start = CodeDigitMotion::entering(0.0);
        assert!((start.rise - 5.0).abs() < 1e-9);
        assert!((start.scale - 0.1).abs() < 1e-9);
        assert!((start.opacity - 0.0).abs() < 1e-9);

        let end = CodeDigitMotion::entering(0.2);
        assert_eq!(end, CodeDigitPose { rise: 0.0, scale: 1.0, opacity: 1.0 });

        assert!((CodeDigitMotion::entering(0.199).scale - 1.0).abs() < 0.002);

        let mid = CodeDigitMotion::entering(0.1);
        assert!(mid.rise > 0.0 && mid.rise < 5.0);
        assert!(mid.scale > 0.1);
        assert!(mid.opacity > 0.5 && mid.opacity < 1.0);

        assert!((CodeDigitMotion::leaving(0.0, 0.5).opacity - 0.5).abs() < 1e-9);

        let leave_mid = CodeDigitMotion::leaving(0.1, 1.0);
        assert_eq!(leave_mid.rise, 0.0);
        assert!(leave_mid.scale > 0.01 && leave_mid.scale < 1.0);
        assert!(leave_mid.opacity > 0.0 && leave_mid.opacity < 1.0);

        let leave_end = CodeDigitMotion::leaving(0.2, 0.8);
        assert!((leave_end.scale - 0.01).abs() < 1e-9);
        assert!(leave_end.opacity.abs() < 1e-9);
    }

    #[test]
    fn poses_follow_the_values_core_animation_showed() {
        let at = |opacity: f64| (0..20_000).map(|i| f64::from(i) * 1e-5).find(|&t| CodeDigitMotion::EASE.progress(t) >= opacity).unwrap();
        for (opacity, scale, rise) in [(0.0515, 0.1486, 4.742), (0.2469, 0.7103, 3.765), (0.5373, 1.0583, 2.314), (0.7731, 1.0047, 1.134), (0.9104, 0.9964, 0.448)] {
            let pose = CodeDigitMotion::entering(at(opacity));
            assert!((pose.scale - scale).abs() < 2e-3 && (pose.rise - rise).abs() < 2e-3, "{opacity} {pose:?}");
        }
        for (opacity, scale) in [(0.8772, 0.8784), (0.4892, 0.4943), (0.0954, 0.1044)] {
            let pose = CodeDigitMotion::leaving(at(1.0 - opacity), 1.0);
            assert!((pose.scale - scale).abs() < 1e-3 && (pose.opacity - opacity).abs() < 1e-3, "{opacity} {pose:?}");
        }
    }

    #[test]
    fn initial_digits_are_settled_and_changes_produce_leaving_and_entering() {
        let mut cells = CodeDigitCells::default();
        cells.show(&[Some(4), None], 0.0);
        assert!(!cells.is_moving(0.0));
        assert_eq!(
            cells.digits(0, 0.0),
            vec![CodeDigit {
                digit: 4,
                pose: CodeDigitPose { rise: 0.0, scale: 1.0, opacity: 1.0 },
            }]
        );

        cells.show(&[Some(7), None], 1.0);
        assert!(cells.is_moving(1.1));
        let shown = cells.digits(0, 1.1);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].digit, 4);
        assert_eq!(shown[0].pose, CodeDigitMotion::leaving(1.1 - 1.0, 1.0));
        assert_eq!(shown[1].digit, 7);
        assert_eq!(shown[1].pose, CodeDigitMotion::entering(1.1 - 1.0));

        cells.show(&[Some(7), None], 1.25);
        assert!(!cells.is_moving(1.25));
        assert_eq!(cells.digits(0, 1.25).len(), 1);
    }

    #[test]
    fn a_digit_interrupted_while_entering_leaves_from_its_shown_pose() {
        for next in [None, Some(8)] {
            let mut cells = CodeDigitCells::default();
            cells.show(&[None], 0.);
            cells.show(&[Some(7)], 1.);
            let shown = cells.digits(0, 1.1)[0];
            assert!((shown.pose.rise - 1.576784062862694).abs() < 1e-6);
            assert!((shown.pose.scale - 1.0244930882278218).abs() < 1e-6);
            assert!((shown.pose.opacity - 0.6846431874274612).abs() < 1e-6);
            cells.show(&[next], 1.1);
            assert_eq!(cells.digits(0, 1.1)[0], shown);

            let leaving = cells.digits(0, 1.15)[0].pose;
            assert_eq!(leaving.rise, CodeDigitMotion::entering(1.15 - 1.).rise);
            assert!(leaving.scale < shown.pose.scale && leaving.opacity < shown.pose.opacity);
        }
    }

    #[test]
    fn a_replaced_digit_leaves_while_the_next_one_comes() {
        let mut cells = CodeDigitCells::default();
        let resting = CodeDigitPose { rise: 0.0, scale: 1.0, opacity: 1.0 };
        cells.show(&[Some(5), None], 1.0);
        assert!(!cells.is_moving(1.0));
        assert_eq!(cells.digits(0, 1.0), [CodeDigit { digit: 5, pose: resting }]);
        cells.show(&[Some(9), None], 2.0);
        assert!(cells.is_moving(2.05));
        let digits = |cells: &CodeDigitCells, time| cells.digits(0, time).iter().map(|shown| shown.digit).collect::<Vec<_>>();
        assert_eq!(digits(&cells, 2.05), [5, 9]);
        cells.show(&[Some(9), None], 2.5);
        assert!(!cells.is_moving(2.5));
        assert_eq!(digits(&cells, 2.5), [9]);
    }
}
