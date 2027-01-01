pub const ARC_INSET: f32 = 0.3;

pub fn inside_exact(bounds: [f32; 4], radii: [f32; 4], circular: bool, clip: [f32; 4], scale: f32, exact_edges: bool) -> Option<[f32; 4]> {
    let radius = radii[0].max(radii[1]).max(radii[2]).max(radii[3]);
    let corner = if circular { radius * ARC_INSET } else { radius };
    let pad = 1. / scale;
    let near = |at: f32| (at * scale).ceil() / scale;
    let far = |at: f32| (at * scale).floor() / scale;
    let (left, top, right, bottom) = if exact_edges && radius <= 0. {
        let whole = |at: f32| { let p = at * scale; (p - p.round()).abs() < 1e-4 };
        let low = |b: f32, c: f32| if b <= c && (b <= c - pad || whole(b)) { c } else { (b + pad).max(c) };
        let high = |b: f32, c: f32| if b >= c && (b >= c + pad || whole(b)) { c } else { (b - pad).min(c) };
        (near(low(bounds[0], clip[0])), near(low(bounds[1], clip[1])), far(high(bounds[2], clip[2])), far(high(bounds[3], clip[3])))
    } else {
        let inset = corner + pad;
        (near((bounds[0] + inset).max(clip[0])), near((bounds[1] + inset).max(clip[1])), far((bounds[2] - inset).min(clip[2])), far((bounds[3] - inset).min(clip[3])))
    };
    (right > left && bottom > top).then_some([left, top, right, bottom])
}

pub fn around(whole: [f32; 4], hidden: [f32; 4]) -> impl Iterator<Item = [f32; 4]> {
    let [left, top, right, bottom] = whole;
    [[left, top, right, hidden[1]], [left, hidden[1], hidden[0], hidden[3]], [hidden[2], hidden[1], right, hidden[3]], [left, hidden[3], right, bottom]]
        .into_iter()
        .filter(|r| r[2] > r[0] && r[3] > r[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_exact_and_around_partition_without_overlap() {
        let whole = [0., 0., 180., 150.];
        for scale in [1., 1.25, 1.5, 2.] {
            let bounds = [20.3, 16.7, 160.3, 126.7];
            let hidden = inside_exact(bounds, [12.; 4], true, whole, scale, true).unwrap();
            assert!(hidden[0] > bounds[0] && hidden[2] < bounds[2] && hidden[1] > bounds[1] && hidden[3] < bounds[3]);
            let (w, h) = ((whole[2] * scale).round() as i32, (whole[3] * scale).round() as i32);
            let mut seen = vec![0u8; (w * h) as usize];
            for r in around(whole, hidden).chain([hidden]) {
                for y in (r[1] * scale).round() as i32..(r[3] * scale).round() as i32 {
                    for x in (r[0] * scale).round() as i32..(r[2] * scale).round() as i32 {
                        seen[(y * w + x) as usize] += 1;
                    }
                }
            }
            assert!(seen.iter().all(|&c| c == 1), "scale={scale}");
        }
        assert_eq!(inside_exact(whole, [0.; 4], true, whole, 1., true), Some(whole));
        assert_eq!(around(whole, whole).count(), 0);
        let smooth = inside_exact([20., 16., 160., 126.], [12.; 4], false, whole, 1., true).unwrap();
        let circular = inside_exact([20., 16., 160., 126.], [12.; 4], true, whole, 1., true).unwrap();
        assert!(smooth[0] > circular[0] && smooth[1] > circular[1]);
        assert!(inside_exact([20., 16., 30., 26.], [12.; 4], false, whole, 1., true).is_none());
    }
}
