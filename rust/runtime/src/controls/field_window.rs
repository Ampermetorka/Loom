use super::{
    editing::Caret,
    field_drag::FieldRoom,
    field_geometry::Placement,
    field_viewport::FieldViewport,
    typing::Rows,
};
use crate::{identity::InstanceId, model::Frame};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct FieldWindow {
    pub identity: InstanceId,
    pub scroll: f64,
    pub overflow: f64,
    pub area: Frame,
    pub asked: Option<[f64; 2]>,
    pub text: Range<usize>,
    pub mark: Option<char>,
}

impl FieldWindow {
    pub fn room(&self) -> FieldRoom {
        let area = self.area;
        FieldRoom {
            view: [0., self.scroll],
            asked: self.asked,
            placement: Placement {
                area,
                clip: area,
                left: area.x,
                top: area.y - self.scroll,
                hang: 0.,
                text_width: area.width,
                overflow: self.overflow,
            },
        }
    }
}

pub struct ShownRows {
    pub rows: Range<usize>,
    pub scroll: f64,
    pub overflow: f64,
}

pub fn show_rows(rows: &mut Rows, band: Frame, centered: bool, caret: Caret, asked: Option<[f64; 2]>, kept: f64) -> Option<ShownRows> {
    let first_y = rows.rows.first()?.y;
    let tops: Vec<f64> = rows.rows.iter().map(|row| row.y - first_y).collect();
    let bottoms: Vec<f64> = rows.rows.iter().map(|row| row.y + row.height - first_y).collect();
    let count = bottoms.iter().take_while(|&&bottom| bottom <= band.height + 0.5).count().max(1);
    if count >= rows.rows.len() {
        return None;
    }
    let height = bottoms[count - 1];
    let overflow = tops[rows.rows.len() - count];
    let scroll = match asked {
        Some([_, scroll]) => scroll.min(overflow).max(0.),
        None => {
            let (at, _) = rows.row(caret)?;
            let kept = kept.min(overflow);
            FieldViewport::follow(kept, tops[at] - kept, bottoms[at] - kept - height, overflow)
        }
    };
    let first = (0..=rows.rows.len() - count)
        .min_by(|&a, &b| (tops[a] - scroll).abs().total_cmp(&(tops[b] - scroll).abs()))?;
    let top = band.y + if centered { ((band.height - height) / 2.).max(0.) } else { 0. };
    for (row, from_first) in rows.rows.iter_mut().zip(&tops) {
        let y = top + from_first - tops[first];
        row.band = row.band.map(|[at, high]| [at + y - row.y, high]);
        row.y = y;
    }
    rows.area.y = top;
    rows.area.height = bottoms[first + count - 1] - tops[first];
    Some(ShownRows { rows: first..first + count, scroll, overflow })
}
