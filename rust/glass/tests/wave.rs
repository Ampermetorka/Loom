use loom_glass::wave::{WaveModel, WaveRandom, WaveSpec};

#[test]
fn seeded_draws_stay_in_range_and_copy_the_random_state() {
    let mut random = WaveRandom::new(Some(0));
    for _ in 0..1000 {
        assert!((0.0..1.0).contains(&random.next_unit()));
    }
    let mut source = WaveRandom::new(Some(i64::MIN));
    source.next_unit();
    let mut copy = source;
    assert_eq!(source.next_unit(), copy.next_unit());
}

type Shape = [[f64; 2]; 6];

fn shape(source: &mut WaveRandom, randomness: f64) -> Shape {
    let start = 1.0 / (1.0 + randomness / 10.0);
    std::array::from_fn(|i| match i {
        0 => [0., 0.],
        5 => [1., 0.],
        _ => {
            let offset = (start + source.next_unit() * (1.0 - start)) / 2.0;
            let x = 0.2 * i as f64 + 0.2 - 0.2 * offset;
            let y = (randomness * source.next_unit() - randomness * 0.5) * offset;
            [x, y]
        }
    })
}

#[test]
fn the_same_draws_give_the_shapes_of_the_reference_waves() {
    let mut source = WaveRandom::new(Some(42));
    let mut model = WaveModel::new(3, Some(42));
    let motions = [
        ([1.2, 1.7], [1., 5.8], [0.1, 1.]),
        ([1.2, 1.5], [1., 4.4], [0.1, 0.55]),
        ([1., 1.3], [0.9, 3.2], [0., 0.]),
    ];
    let mut waves = motions.map(|([low, _], [slow, _], _)| {
        (shape(&mut source, low), shape(&mut source, low), 0., 1. / (slow * 0.85), 0_f64)
    });
    let mut level = 0.;
    let mut target = 0.;
    for frame in 0..900 {
        if frame % 37 == 0 {
            target = f64::from(frame % 111) / 111.;
            model.set_level(target);
            for wave in &mut waves {
                wave.4 = wave.4.max(target);
            }
        }
        let dt = if frame % 5 == 0 { 0.05 } else { 1. / 120. };
        let k = 0.93_f64.powf(dt * 60.);
        level = level * k + target * (1. - k);
        model.advance(dt);
        let mut expected = Vec::new();
        for ((from, to, elapsed, duration, peak), ([low, high], [slow, fast], [min, max])) in waves.iter_mut().zip(motions) {
            *elapsed += dt;
            while *elapsed >= *duration {
                *elapsed -= *duration;
                *from = *to;
                *to = shape(&mut source, low + (high - low) * *peak);
                *duration = 1. / ((slow + (fast - slow) * *peak) * 0.85).max(0.05);
                *peak = 0.;
            }
            let inset = 35. / 2. / 300.;
            let lift = (min + (max - min) * level) * 16. / 20.;
            for points in [from, to] {
                for (i, [x, y]) in points.iter().enumerate() {
                    expected.push((inset + x * (1. - inset * 2.)) as f32);
                    expected.push(if i == 0 || i == 5 { *y } else { y + lift } as f32);
                }
            }
            expected.extend([WaveModel::ease((*elapsed / *duration).clamp(0., 1.)) as f32, 0.]);
        }
        expected.extend([300., 35., 20., 0.5]);
        let actual = model.parameters(300., &WaveSpec::default());
        assert_eq!(actual.len(), expected.len());
        for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
            assert!((a - b).abs() < 0.00001, "frame {frame}, value {i}: {a} vs {b}");
        }
    }
}

#[test]
fn seeds_repeat_and_unseeded_models_differ() {
    let spec = WaveSpec::default();
    let shape = |seed| WaveModel::new(3, seed).parameters(200.0, &spec);
    assert_eq!(shape(Some(7)), shape(Some(7)));
    assert_ne!(shape(Some(7)), shape(Some(8)));
    assert_ne!(shape(None), shape(None));
}

#[test]
fn copied_models_advance_independently_from_the_same_random_state() {
    let spec = WaveSpec::default();
    let mut bar = WaveModel::new(3, Some(i64::MAX));
    bar.advance(0.6);
    let mut another = bar.clone();
    another.set_level(1.0);
    another.advance(2.0);
    assert_eq!(bar.target(), 0.0);
    assert_ne!(bar.parameters(180.0, &spec), another.parameters(180.0, &spec));
    bar.set_level(1.0);
    bar.advance(2.0);
    assert_eq!(bar.parameters(180.0, &spec), another.parameters(180.0, &spec));
    let mut disc = loom_glass::wave::DiscModel::new(Some(0));
    let mut lifted = disc.clone();
    lifted.set_active(true);
    lifted.advance(1.5);
    assert!(disc.is_settled());
    assert!(!disc.is_active());
    assert_ne!(disc.presence(), lifted.presence());
    disc.set_active(true);
    disc.advance(1.5);
    assert_eq!(disc.parameters(60.0, false), lifted.parameters(60.0, false));
}

#[test]
fn default_overflow_and_flat_wave_parameters_match_spec() {
    assert_eq!(
        WaveSpec::default().overflow(),
        (20.0_f64 * 1.7 * 0.25 * 1.3 + 16.0 + 2.0 + 18.0 + 0.5).ceil()
    );
    let flat_spec = WaveSpec::new(loom_glass::wave::WaveFields {
        flat: true,
        ..Default::default()
    });
    let flat = WaveModel::new(3, Some(1)).parameters(100.0, &flat_spec);
    assert!((1..24).step_by(2).all(|index| flat[index] == 0.0));
}
