#![forbid(unsafe_code)]

use loom_runtime::display::{PinBounds, PinLayer, PinPlacement};

fn offsets(heights: &[f64]) -> Vec<f64> {
    let mut y = 0.0;
    heights
        .iter()
        .map(|height| {
            let top = y;
            y += height;
            top
        })
        .collect()
}

fn held_away(placement: PinPlacement) -> Option<bool> {
    placement.held.then_some(placement.away)
}

fn none() -> std::iter::Empty<PinBounds> {
    std::iter::empty()
}

#[test]
fn native_tracks_match_both_sides_of_clip_and_leader_changes() {
    let leaders = [0., 100., 200.].map(|start| PinBounds { start, end: start + 100., height: 20., line: 8. });
    for (pin, above) in [
        (PinBounds { start: 2., end: 300., height: 20., line: 8. }, &leaders[..]),
        (PinBounds { start: 20.25, end: 232.75, height: 15.5, line: 56.25 }, &leaders[..]),
        (PinBounds { start: 50., end: 220., height: 31., line: 0. }, &leaders[..]),
        (PinBounds { start: 520.5, end: 700., height: 31., line: 0.25 }, &[][..]),
        (PinBounds { start: 100., end: 500., height: 20., line: 8.5 }, &[][..]),
    ] {
        for scale in [1., 1.5, 2.] {
            let mut steps = Vec::new();
            pin.native_track(80., scale, above, |at, y, fixed, clip| steps.push((at, y, fixed, clip)));
            for offset in (-160..=2480).map(|i| f64::from(i) / 8.).chain([91.499, 91.5, 91.505, 91.51, 91.511, 520.249, 520.25, 520.251, 520.26, 520.261]) {
                let placement = pin.placement(offset, scale, 80., above.iter().copied());
                let &(_, y, fixed, clip) = steps.iter().rev().find(|&&(at, ..)| at <= offset).unwrap();
                let snap = |v: f64| (v * scale).round() / scale;
                let shown = if fixed { y } else if clip { snap(y - offset) } else { y - snap(offset) };
                assert_eq!(fixed, !placement.span.content, "{pin:?} at {offset}");
                assert!((shown - placement.shift).abs() < 1e-10, "{pin:?} at {offset} scale {scale}");
            }
        }
    }
}

#[test]
fn placement_along_a_path_keeps_both_host_formulas() {
    let heights = [20.3, 20.0, 100.0, 45.0, 45.0];
    let tops = offsets(&heights);
    let rule = PinBounds { start: 0.0, end: 0.0, height: 10.0, line: 0.3 };
    let layer = PinLayer::resolve(tops[1], tops[2], heights[2], 0.0, 80.0, 1, 2, false, false, 0, rule).unwrap();
    let mut leaders = [0usize; 1];
    assert_eq!(layer.leaders(&[layer], &mut leaders), 0);
    let pin = layer.bounds;
    let glides: [&[f64]; 5] = [&[], &[0.0], &[0.0, 30.0], &[12.0, -8.0, 0.0], &[400.0]];
    for offset in [-20.0, 0.0, 8.0, 30.3, 70.0, 150.0] {
        let base = pin.along(offset, 2.0, 80.0, none(), &[], true, offset);
        for glide in glides {
            let old = pin.along(offset, 2.0, 80.0, none(), glide, true, offset);
            let mut path = vec![offset];
            path.extend(glide.iter().map(|step| offset + step));
            let along = pin.along(offset, 2.0, 80.0, none(), &path, false, offset);
            assert_eq!(along.top, old.top);
            assert_eq!(along.shift, old.shift);
            assert_eq!(along.leader, old.leader);
            assert_eq!(held_away(along), held_away(old));
        }
        let ways: [Vec<f64>; 3] = [vec![], vec![offset], vec![offset, offset + 20.0, offset + 80.0]];
        for way in ways {
            let end = way.last().copied().unwrap_or(offset);
            let old = if way.is_empty() {
                base
            } else {
                let glide: Vec<f64> = way.iter().map(|y| y - end).collect();
                pin.along(end, 2.0, 80.0, none(), &glide, true, end)
            };
            let path = if way.is_empty() { vec![offset] } else { way };
            let along = pin.along(offset, 2.0, 80.0, none(), &path, false, end);
            assert_eq!(along.top, base.top);
            assert_eq!(along.shift, base.shift);
            assert_eq!(along.leader, base.leader);
            assert_eq!(held_away(along), held_away(old));
        }
    }
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0, 70.0], false, 0.0)), Some(false));
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0, 70.0], false, 70.0)), Some(true));
    assert_eq!(held_away(pin.along(0.0, 2.0, 80.0, none(), &[0.0], false, 0.0)), None);
    assert_eq!(pin.along(0.0, 2.0, 80.0, none(), &[], true, 0.0).leader, -1);
}

#[test]
fn a_scroll_counts_only_reader_movement() {
    assert!(PinLayer::moved(0.0, 1700.0, 50.0, 1700.0, true));
    assert!(PinLayer::moved(50.0, 1700.0, 90.0, 1700.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 0.0, 2200.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 50.0, 1750.0, true));
    assert!(PinLayer::moved(0.0, 1750.0, 50.0, 1750.0, true));
    assert!(PinLayer::moved(50.0, 1750.0, 80.0, 1750.0, true));
    assert!(!PinLayer::moved(0.0, 1700.0, 100.0, 1700.0, false));
    assert!(!PinLayer::moved(100.0, 1700.0, 100.0, 1700.0, true));
    assert!(PinLayer::moved(100.0, 1700.0, 150.0, 1700.0, true));
}

#[test]
fn rows_added_above_keep_the_rows_the_reader_saw() {
    let base = offsets(&[50.0; 40]);
    let prepended = offsets(&[50.0; 41]);
    let seen = PinBounds::rows(&base, &[50.0; 40], 0.0, 0.0, 300.0, None);
    assert_eq!(seen.start, 0);
    assert!(seen.end >= 6);
    for row in seen {
        assert!(PinLayer::keeps(0.0, prepended[row + 1], 0.0, base[row], 50.0));
    }
    let later = PinBounds::rows(&prepended, &[50.0; 41], 0.0, 50.0, 350.0, None);
    assert!(later.start >= 1);
    assert!(later.end > later.start);
    for row in later {
        assert!(!PinLayer::keeps(0.0, base[row - 1], 0.0, prepended[row], 30.0));
    }
}

struct Rng(u64);

impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next_f64()
    }
}

#[derive(Clone, Copy)]
struct Header {
    top: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct Placed {
    start: f64,
    end: f64,
    height: f64,
    y: f64,
}

fn header_pins(headers: &[Header], bottom: f64, line: f64) -> Vec<PinBounds> {
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| PinBounds {
            start: header.top,
            end: if index + 1 < headers.len() { headers[index + 1].top } else { bottom },
            height: header.height,
            line,
        })
        .collect()
}

fn placed_headers(headers: &[Header], bottom: f64, offset: f64, viewport: f64, line: f64) -> Vec<Option<Placed>> {
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let start = header.top - offset;
            let end = (if index + 1 < headers.len() { headers[index + 1].top } else { bottom }) - offset;
            if start < viewport && end > 0.0 {
                Some(Placed { start, end, height: header.height, y: line.max(start).min(end - header.height) })
            } else {
                None
            }
        })
        .collect()
}

fn stacked_y(mut header: Placed, leading: &[Placed]) -> f64 {
    if let Some(next) = leading.iter().find(|other| other.start > header.start && other.start < header.end && (other.start + other.height - header.end).abs() < 1.0) {
        header.end = next.start;
        header.y = header.y.min(header.end - header.height);
    }
    for _ in 0..2 {
        let bottom = leading
            .iter()
            .filter(|other| other.y < header.y + header.height && other.y + other.height > header.y)
            .map(|other| other.y + other.height)
            .reduce(f64::max);
        let Some(bottom) = bottom else { break };
        header.y = header.y.max(bottom).min(header.end - header.height);
    }
    header.y
}

fn random_headers(count: usize, height: f64, rng: &mut Rng) -> Vec<Header> {
    let mut top = rng.range(0.0, 80.0);
    (0..count)
        .map(|_| {
            let header = Header { top, height };
            top += height + rng.range(0.0, 600.0);
            header
        })
        .collect()
}

#[test]
fn one_header_matches_the_chat_header_rule() {
    let mut rng = Rng(7);
    for _ in 0..400 {
        let rows = random_headers(6, 30.0, &mut rng);
        let bottom = rows[5].top + rng.range(30.0, 900.0);
        let offset = rng.range(-200.0, bottom);
        let line = rng.range(0.0, 90.0);
        for (pin, old) in header_pins(&rows, bottom, line)
            .into_iter()
            .zip(placed_headers(&rows, bottom, offset, 600.0, line))
        {
            let Some(old) = old else { continue };
            let got = pin.placement(offset, 1.0, 0.0, none()).top - offset;
            assert!((got - old.y).abs() < 0.0001, "{got} vs {}", old.y);
        }
    }
}

#[test]
fn stacked_headers_match_the_chat_header_rule() {
    let mut rng = Rng(21);
    for _ in 0..600 {
        let dates = random_headers(5, 30.0, &mut rng);
        let topics = random_headers(7, 24.0, &mut rng);
        let bottom = dates[4].top.max(topics[6].top) + rng.range(30.0, 500.0);
        let offset = rng.range(-100.0, bottom);
        let line = rng.range(0.0, 60.0);
        let leading = header_pins(&dates, bottom, line);
        let old_leading: Vec<Placed> = placed_headers(&dates, bottom, offset, 600.0, line).into_iter().flatten().collect();
        for (pin, old) in header_pins(&topics, bottom, line)
            .into_iter()
            .zip(placed_headers(&topics, bottom, offset, 600.0, line))
        {
            let Some(old) = old else { continue };
            let got = pin.placement(offset, 1.0, 600.0, leading.iter().copied()).top - offset;
            let expected = stacked_y(old, &old_leading);
            assert!((got - expected).abs() < 0.0001, "{got} vs {expected}");
        }
    }
}

#[test]
fn a_photo_matches_the_chat_photo_rule() {
    let mut rng = Rng(99);
    for _ in 0..1000 {
        let size = 36.0;
        let top = rng.range(0.0, 2000.0);
        let bottom = top + size + rng.range(0.0, 900.0);
        let offset = rng.range(-100.0, 3000.0);
        let line = rng.range(200.0, 700.0);
        let pin = PinBounds { start: top, end: bottom, height: size, line: line - size };
        let got = pin.placement(offset, 1.0, 0.0, none()).top;
        let expected = bottom.min((top + size).max(offset + line)) - size;
        assert!((got - expected).abs() < 0.0001, "{got} vs {expected}");
    }
}

#[test]
fn stacked_position_is_straight_between_its_kinks() {
    let mut rng = Rng(61);
    for _ in 0..200 {
        let leading = header_pins(&random_headers(4, 30.0, &mut rng), 2600.0, 20.0);
        let pin = header_pins(&random_headers(4, 24.0, &mut rng), 2600.0, 20.0)[1];
        let mut kinks = Vec::new();
        pin.turns(leading.iter().copied(), |t| kinks.push(t));
        kinks.sort_unstable_by(f64::total_cmp);
        for pair in kinks.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b - a <= 1.0 {
                continue;
            }
            let y: Vec<f64> = [0.25, 0.5, 0.75]
                .into_iter()
                .map(|t| pin.placement(a + (b - a) * t, 1.0, 100_000.0, leading.iter().copied()).top)
                .collect();
            assert!((y[1] - (y[0] + y[2]) / 2.0).abs() < 0.001, "{y:?}");
        }
    }
}
