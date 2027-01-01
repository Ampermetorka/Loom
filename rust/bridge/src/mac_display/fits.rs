use super::Style;
use loom_render::picture::PictureBitmap;
use loom_runtime::{display::Pattern, model::Frame};

#[repr(C)]
#[derive(Debug, Default, PartialEq)]
pub(crate) struct PictureFit {
    count: usize,
    place: [f64; 4],
    stretches: bool,
}

pub(crate) fn picture_fit(page: u64, style: &Style, size: [usize; 2]) -> Option<PictureFit> {
    if page == 0 || size.contains(&0) {
        return None;
    }
    PictureBitmap::byte_count(size).ok()?;
    let array = |r: Frame| [r.x, r.y, r.width, r.height];
    if style.kind == 18 {
        let [width, height] = size;
        let center = crate::with_page_snapshot(page, |s| s.layout.mask_operand(style.args[0] as u32)?.slice_center(width, height));
        let center = center.flatten();
        return Some(PictureFit { count: 1, place: center.map_or([0., 0., 1., 1.], array), stretches: center.is_some() });
    }
    if style.flags & 128 == 0 {
        return Some(PictureFit { count: 1, ..PictureFit::default() });
    }
    let [_, _, x, y, width, height] = style.args;
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return None;
    }
    let pattern = Pattern {
        name: None, size: None, tiled: style.flags & 256 != 0, blends: false, opacity: 1., from_bottom: style.flags & 512 != 0,
    };
    let tiles = pattern.tiles(size.map(|v| v as f64), Frame { x, y, width, height });
    Some(PictureFit { count: tiles.len(), place: array(*tiles.first()?), stretches: false })
}

#[test]
fn native_mask_requires_a_page_and_bounded_image() {
    let mask = Style { kind: 18, ..Style::default() };
    for (page, w, h) in [(0, 20, 20), (1, 0, 1), (1, 1, 0), (1, 8193, 1), (1, 1, usize::MAX)] {
        assert!(picture_fit(page, &mask, [w, h]).is_none());
    }
    assert_eq!(picture_fit(1, &mask, [20, 10]), Some(PictureFit { count: 1, place: [0., 0., 1., 1.], stretches: false }));
}

#[test]
fn wallpaper_fits_the_delivered_image() {
    let fit = |flags, x, y, height, image| {
        picture_fit(1, &Style { kind: 42, flags, args: [1., 0., x, y, 300., height], ..Style::default() }, image)
    };
    let placed = |count, place| Some(PictureFit { count, place, stretches: false });
    assert_eq!(fit(128 | 256 | 512, 0., 0., 600., [100, 300]), placed(2, [0., 0., 200., 600.]));
    assert_eq!(fit(128, 0., 0., 200., [100, 200]), placed(1, [0., -50., 300., 600.]));
    assert_eq!(fit(128, 7., -3., 200., [100, 200]), placed(1, [7., -53., 300., 600.]));
    assert!(fit(128, 0., 0., 600., [0, 20]).is_none());
    assert!(fit(128, 0., 0., 0., [100, 200]).is_none());
    assert_eq!(fit(0, 0., 0., 600., [100, 200]), placed(1, [0.; 4]));
    assert!(fit(0, 0., 0., 600., [8193, 20]).is_none());
}
