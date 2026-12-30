use super::*;

struct Random(u64);
impl Random {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Tops and heights of headers that follow each other.
fn headers(count: usize, height: f64, random: &mut Random) -> Vec<(f64, f64)> {
    let mut top = random.between(0., 80.);
    (0..count)
        .map(|_| {
            let header = (top, height);
            top += height + random.between(0., 600.);
            header
        })
        .collect()
}

fn pins(headers: &[(f64, f64)], bottom: f64, line: f64) -> Vec<PinBounds> {
    headers
        .iter()
        .enumerate()
        .map(|(i, &(start, height))| PinBounds { start, end: headers.get(i + 1).map_or(bottom, |next| next.0), height, line })
        .collect()
}

#[derive(Clone, Copy)]
struct Placed {
    start: f64,
    end: f64,
    height: f64,
    y: f64,
}

/// The rule of the chat's own headers, on the screen.
fn placed(headers: &[(f64, f64)], bottom: f64, offset: f64, viewport: f64, line: f64) -> Vec<Option<Placed>> {
    headers
        .iter()
        .enumerate()
        .map(|(i, &(top, height))| {
            let start = top - offset;
            let end = headers.get(i + 1).map_or(bottom, |next| next.0) - offset;
            (start < viewport && end > 0.).then(|| Placed { start, end, height, y: line.max(start).min(end - height) })
        })
        .collect()
}

fn stacked(mut header: Placed, leading: &[Placed]) -> f64 {
    if let Some(next) = leading
        .iter()
        .find(|next| next.start > header.start && next.start < header.end && (next.start + next.height - header.end).abs() < 1.)
    {
        header.end = next.start;
        header.y = header.y.min(header.end - header.height);
    }
    for _ in 0..2 {
        let covering = leading.iter().filter(|c| c.y < header.y + header.height && c.y + c.height > header.y);
        let Some(bottom) = covering.map(|c| c.y + c.height).reduce(f64::max) else { break };
        header.y = (header.end - header.height).min(header.y.max(bottom));
    }
    header.y
}

fn top(pin: PinBounds, offset: f64, viewport: f64, leading: &[PinBounds]) -> f64 {
    pin.placement(offset, 1., viewport, leading.iter().copied()).top
}

#[test]
fn one_header_matches_the_chat_header_rule() {
    let mut random = Random(7);
    for _ in 0..400 {
        let rows = headers(6, 30., &mut random);
        let bottom = rows[5].0 + random.between(30., 900.);
        let offset = random.between(-200., bottom);
        let line = random.between(0., 90.);
        for (pin, old) in pins(&rows, bottom, line).into_iter().zip(placed(&rows, bottom, offset, 600., line)) {
            let Some(old) = old else { continue };
            assert!((top(pin, offset, 0., &[]) - offset - old.y).abs() <= 0.0001);
        }
    }
}

#[test]
fn stacked_headers_match_the_chat_header_rule() {
    let mut random = Random(21);
    for _ in 0..600 {
        let dates = headers(5, 30., &mut random);
        let topics = headers(7, 24., &mut random);
        let bottom = dates[4].0.max(topics[6].0) + random.between(30., 500.);
        let offset = random.between(-100., bottom);
        let line = random.between(0., 60.);
        let leading = pins(&dates, bottom, line);
        let old_leading: Vec<_> = placed(&dates, bottom, offset, 600., line).into_iter().flatten().collect();
        for (pin, old) in pins(&topics, bottom, line).into_iter().zip(placed(&topics, bottom, offset, 600., line)) {
            let Some(old) = old else { continue };
            assert!((top(pin, offset, 600., &leading) - offset - stacked(old, &old_leading)).abs() <= 0.0001);
        }
    }
}

#[test]
fn a_photo_matches_the_chat_photo_rule() {
    let mut random = Random(99);
    for _ in 0..1000 {
        let size = 36.;
        let start = random.between(0., 2000.);
        let end = start + size + random.between(0., 900.);
        let offset = random.between(-100., 3000.);
        let line = random.between(200., 700.);
        let pin = PinBounds { start, end, height: size, line: line - size };
        let expected = end.min((start + size).max(offset + line)) - size;
        assert!((top(pin, offset, 0., &[]) - expected).abs() <= 0.0001);
    }
}

#[test]
fn a_stacked_position_is_straight_between_its_kinks() {
    let mut random = Random(61);
    for _ in 0..200 {
        let leading = pins(&headers(4, 30., &mut random), 2600., 20.);
        let pin = pins(&headers(4, 24., &mut random), 2600., 20.)[1];
        let mut kinks = vec![];
        pin.turns(leading.iter().copied(), |turn| kinks.push(turn));
        kinks.sort_by(f64::total_cmp);
        for pair in kinks.windows(2).filter(|pair| pair[1] - pair[0] > 1.) {
            let y = [0.25, 0.5, 0.75].map(|part| top(pin, pair[0] + (pair[1] - pair[0]) * part, 100_000., &leading));
            assert!((y[1] - (y[0] + y[2]) / 2.).abs() <= 0.001);
        }
    }
}
