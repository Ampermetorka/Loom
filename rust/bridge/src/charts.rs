#![forbid(unsafe_code)]

use loom_charts::Span;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LoomChartPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

pub(crate) const LAST: LoomChartPoint = LoomChartPoint { x: -1.0, y: 0.0 };

impl From<Span> for LoomChartPoint {
    fn from(range: Span) -> Self {
        Self {
            x: range.lower,
            y: range.upper,
        }
    }
}
