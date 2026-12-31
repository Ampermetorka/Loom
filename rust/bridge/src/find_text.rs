use crate::scroll::ControlRect;
use loom_render::selection_shape;

pub fn unit(clicks: isize, whole: bool) -> u8 {
    if clicks < 2 {
        0
    } else if clicks == 3 {
        2
    } else if whole {
        3
    } else {
        1
    }
}

pub fn pressed(x: f64, y: f64, px: f64, py: f64) -> bool {
    (x.ceil() - px.ceil()).abs() <= 1. && (y.ceil() - py.ceil()).abs() <= 1.
}

pub fn supports(code: u8, pager: bool, width: f64, height: f64) -> bool {
    use loom_runtime::layout::tree::Kind::{self, *};
    match Kind::from_code(code) {
        Some(
            List | HList | Group | Bind | Conditional | ForEach | VStack | HStack | ZStack | Spacer
            | Rect | Circle | Divider | Text | Button | Svg | Slider | RadialProgress,
        ) => true,
        Some(HScroll) => !pager,
        Some(Image | Media) => width.is_finite() && height.is_finite(),
        _ => false,
    }
}

pub fn select_piece(
    selected: (isize, isize),
    line: isize,
    range: (isize, isize),
    anchor: (isize, isize),
    cursor: (isize, isize),
) -> Option<(isize, isize)> {
    let (first, last) = if cursor.0 < anchor.0 {
        (cursor, anchor)
    } else {
        (anchor, cursor)
    };
    let start = if line == first.0 { first.1 } else { range.0 };
    let end = if line == last.0 { last.1 } else { range.1 };
    if start == end {
        return Some(selected);
    }
    let total = selected
        .1
        .checked_sub(selected.0)?
        .checked_add(end.max(start).checked_sub(end.min(start))?)?;
    let lower = selected.0.min(start.min(end));
    Some((lower, lower.checked_add(total)?))
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    #[test]
    fn backwards_multi_line_drag_counts_only_shown_characters() {
        let empty = (isize::MAX, isize::MAX);
        let first = select_piece(empty, 1, (6, 10), (1, 9), (0, 2)).unwrap();
        assert_eq!(first, (6, 9));
        assert_eq!(select_piece(first, 0, (0, 5), (1, 9), (0, 2)), Some((2, 8)));
        assert_eq!(select_piece(empty, 0, (0, 5), (0, 2), (0, 2)), Some(empty));
        assert_eq!(select_piece(empty, 0, (0, 5), (0, 4), (0, 1)), Some((1, 4)));
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Mark {
    pub(crate) rect: ControlRect,
    pub(crate) radius: f64,
    pub(crate) kind: u64,
}
pub fn selection_band(baseline: f64, height: f64, descent: f64, leading: f64) -> ControlRect {
    let (y, height) = selection_shape::band(baseline, height, descent - leading);
    ControlRect { y, height, ..ControlRect::default() }
}

pub fn menu_kind(text: bool, hidden: bool, local: bool, parent: bool, selectable: bool) -> u8 {
    if !text || hidden {
        0
    } else if local || parent {
        1
    } else if selectable {
        2
    } else {
        0
    }
}

pub fn block_corners(rects: &[ControlRect], outer: f64, inner: f64) -> Vec<Mark> {
    let mut result = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        let before = rects.get(i.wrapping_sub(1));
        let after = rects.get(i + 1);
        let gap = match (before, after) {
            (Some(a), Some(b)) => inner.min(((b.y - (a.y + a.height)) / 2.).floor()),
            _ => inner,
        };
        for corner in 0..4 {
            let left = corner % 2 == 0;
            let top = corner < 2;
            let x = if left { r.x } else { r.x + r.width };
            let y = if top { r.y } else { r.y + r.height };
            let dx = if left { 1. } else { -1. };
            let dy = if top { 1. } else { -1. };
            let adjacent = if top { before } else { after };
            let probe = if left { x } else { x - 1. };
            let (inside, point_y, center_x, center_y) = if let Some(n) = adjacent
                .filter(|n| probe >= n.x && probe < n.x + n.width && y >= n.y && y < n.y + n.height)
            {
                let difference = if left && top {
                    r.x - n.x
                } else {
                    r.x + r.width - (n.x + n.width)
                };
                if difference.abs() < inner || gap <= 0. {
                    continue;
                }
                let y = if top { n.y + n.height } else { n.y };
                (true, y, x - dx * gap, y + dy * gap)
            } else if outer > 0. {
                (false, y, x + dx * outer, y + dy * outer)
            } else {
                continue;
            };
            result.push(Mark {
                rect: ControlRect {
                    x,
                    y: point_y,
                    width: center_x,
                    height: center_y,
                },
                radius: (center_x - x).abs(),
                kind: (i as u64) << 3
                    | u64::from(left)
                    | u64::from(top) << 1
                    | u64::from(inside) << 2,
            });
        }
    }
    result
}

#[test]
fn selection_block_uses_neighbor_for_the_inside_turn() {
    let rows = [
        ControlRect {
            x: 0.,
            y: 0.,
            width: 80.,
            height: 20.,
        },
        ControlRect {
            x: 10.,
            y: 16.,
            width: 50.,
            height: 20.,
        },
    ];
    let marks = block_corners(&rows, 8., 4.);
    let left = marks.iter().find(|m| m.kind == 15).unwrap();
    assert_eq!(
        (left.rect.x, left.rect.y, left.rect.width, left.rect.height),
        (10., 20., 6., 24.)
    );
}

#[cfg(test)]
mod supported_kind_tests {
    use super::*;
    #[test]
    fn supports_kind_handles_scroll_media_and_unsupported_kinds() {
        assert!(supports(13, false, f64::NAN, f64::NAN));
        assert!(supports(33, true, f64::NAN, f64::NAN));
        assert!(supports(30, false, f64::NAN, f64::NAN));
        assert!(!supports(30, true, f64::NAN, f64::NAN));
        assert!(supports(4, false, 120., 80.));
        assert!(!supports(4, false, f64::NAN, 80.));
        assert!(!supports(23, false, f64::INFINITY, 80.));
        assert!(!supports(23, false, 40., f64::NAN));
        assert!(!supports(12, false, f64::NAN, f64::NAN));
        assert!(!supports(8, false, f64::NAN, f64::NAN));
    }
}
