use super::{Line, Row};
use crate::text::line_geometry::{self, Caret, Extent, Placed};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub from: Caret,
    pub to: Caret,
    pub extent: Extent,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    pub location: isize,
    pub length: isize,
    pub ink: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WantedSpot {
    pub line: usize,
    pub want: usize,
    pub spot: Spot,
}

fn spot(placed: &[Placed], logical: usize, start: isize, held: isize, want: Want) -> Spot {
    let Want { location, length, ink } = want;
    let at = |index| line_geometry::caret(placed, logical, start, held, index);
    let from = at(location);
    let to = if length == 0 { from } else { at(location.wrapping_add(length)) };
    let extent = if ink { line_geometry::extent(placed, location, length) } else { Extent::default() };
    Spot { from, to, extent }
}

impl Line {
    pub fn spots(&self, line: usize, wants: &[Want], out: &mut Vec<WantedSpot>) {
        let Row { location, length, logical, .. } = self.row;
        for (want, &asked) in wants.iter().enumerate() {
            let start = asked.location.max(location);
            let end = asked.location.saturating_add(asked.length).min(location + length);
            if start < end && !self.row.marked {
                let part = Want { location: start, length: end - start, ..asked };
                let spot = spot(&self.placed, logical.max(0) as usize, location, length, part);
                out.push(WantedSpot { line, want, spot });
            }
        }
    }

    pub fn edge(&self) -> isize {
        line_geometry::hit(&self.placed, 0., self.row.location).character
    }
}
