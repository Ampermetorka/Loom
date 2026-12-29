use super::*;
use crate::{Details, Glyph, GlyphMaterial, Light, PointLight, Projected, Surface};

#[test]
fn a_shadow_hides_only_the_sun_and_four_lamps_glint() {
    let position = [0., 3., -4.];
    let lamp = |range, color| PointLight { position, range, color };
    let mut points = vec![lamp(1., [0., 0., 1.]); 3];
    points.push(lamp(4., [0., 1., 0.]));
    let light = Light { sun: [1., 0., 0.], towards_sun: [0., 0.6, -0.8], points, ..Light::default() };
    let view = View { eye: [0., 3., 4.], light, ..View::default() };
    let day = reflection([0.; 3], 0, &view, 1.);
    let shade = reflection([0.; 3], 0, &view, 0.);
    assert!(day[0] > 0.95, "{day:?}");
    assert_eq!([shade[0], shade[1], day[2]], [0., day[1], 0.]);
    assert!((shade[1] - 0.5).abs() < 0.02, "{shade:?}");
    assert_eq!(reflection(position, 0, &view, 0.), [0.; 3]);
}

#[test]
fn the_grid_keeps_drifting_when_the_wave_clock_wraps() {
    let half = |left: bool| {
        let ink = |i: usize| if (i % Glyph::WIDTH < Glyph::WIDTH / 2) == left { 255 } else { 0 };
        Glyph::card(&(0..Glyph::WIDTH * Glyph::HEIGHT).map(ink).collect::<Vec<u8>>(), false)
    };
    let mut detail = Details { letters: vec![None; 256], ..Details::default() };
    detail.glyphs = vec![GlyphMaterial { codes: b"lr".to_vec(), water: true, ..GlyphMaterial::default() }];
    let blank = detail.clone();
    detail.letters[usize::from(b'l')] = half(true);
    detail.letters[usize::from(b'r')] = half(false);
    let surface = Surface { glyph: Some(0), ..Surface::new(1, 0, 0) };
    let corners = [[0.; 3], [1., 0., 0.], [0., 0., 1.]].map(|world| Projected { world, ..Projected::default() });
    let light = Light { sun: [0.; 3], ..Light::default() };
    let view = View { eye: [0., 2., 3.], light, ..View::default() };
    let [width, height] = detail.glyphs[0].cell;
    for time in [4095.9999, 4096.0001] {
        let color = |detail: &Details, world| {
            let detail = Details { time, ..detail.clone() };
            let water = GlyphTriangle::new(&detail, corners.each_ref(), &surface).unwrap();
            water.water(&view, None, [0.1, 0.3, 0.5], world, [0.; 3], [0.; 3])
        };
        let drift = (time * 0.12) as f32;
        assert!(drift > 490.);
        let mut seen = [[0; 2]; 2];
        for i in 0..6_000 {
            let world = [(i % 100) as f32 * 0.0213 - 0.6, 0., (i / 100) as f32 * 0.017 + 1.4];
            let place = (world[0] + drift) / width;
            let part = place - place.floor();
            let waves = detail.water.waves([world[0], world[2]], time, detail.glyphs[0].ink, 1.);
            if waves < 0.02 || [0., 0.5, 1.].iter().any(|edge| (part - edge).abs() < 0.01) {
                continue;
            }
            let hash = hash(place.floor() as i32 as u32, (world[2] / height).floor() as i32 as u32);
            let is_left = (hash & 65_535) < 32_768;
            let is_inked = color(&detail, world) != color(&blank, world);
            assert_eq!(is_inked, (part < 0.5) == is_left, "{world:?} at {time}");
            seen[usize::from(is_left)][usize::from(is_inked)] += 1;
        }
        assert!(seen.as_flattened().iter().all(|&count| count > 100), "{seen:?}");
    }
    for (ripples, rain) in [(vec![], 0.), (vec![[1., 0.5]], 0.), (vec![], 1.)] {
        let water = Water { ripples, rain };
        let waves = |time| {
            let at = |i: usize| water.waves([(i % 32) as f32 * 0.07, (i / 32) as f32 * 0.07], time, 0., 1.);
            (0..512).map(at).collect::<Vec<_>>()
        };
        let (before, after) = (waves(4095.9999), waves(4096.0001));
        assert!(before.iter().any(|&wave| wave > 0.4));
        assert!(before.iter().zip(&after).all(|(before, after)| (before - after).abs() < 0.01), "{water:?}");
    }
}
