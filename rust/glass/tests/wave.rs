use loom_glass::wave::{WaveFields, WaveModel, WaveRandom, WaveSpec};
use loom_glass::wave_rules::{
    BAR_ALPHAS, COLOR_DURATION, DISC_ALPHAS, WaveColors, WaveShapes, color_progress, should_animate_wave, step,
};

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

fn spec(fields: WaveFields) -> WaveSpec {
    WaveSpec::new(WaveFields { seed: fields.seed.or(Some(7)), ..fields })
}

fn round(disc: f64) -> WaveSpec {
    spec(WaveFields { disc: Some(disc), ..Default::default() })
}

fn shapes(spec: &WaveSpec) -> WaveShapes {
    let mut shapes = WaveShapes::default();
    assert!(shapes.configure(spec, &WaveSpec::default()));
    shapes
}

#[test]
fn a_missing_number_takes_its_default_and_a_bar_is_as_tall_as_its_crests_need() {
    let plain = WaveSpec::default();
    let missing = Some(f64::NAN);
    let read = WaveSpec::new(WaveFields {
        rest: missing,
        max: missing,
        crests: missing,
        amplitude: missing,
        travel: missing,
        disc: missing,
        ..Default::default()
    });
    assert_eq!(read, plain);
    assert_eq!(plain.height(), 35. + plain.overflow());
}

#[test]
fn only_another_seed_or_number_of_crests_restarts_the_wave() {
    let first = spec(WaveFields::default());
    let mut wave = shapes(&first);
    wave.advance(0.4);
    let moved = wave.parameters(200., &first);
    let calm = WaveSpec { amplitude: 9., travel: 3., flat: true, animated: false, ..first };
    assert!(!wave.configure(&calm, &first));
    assert_eq!(wave.parameters(200., &first), moved);
    assert!(wave.configure(&WaveSpec { crests: 2, ..first }, &first));
    assert!(wave.configure(&first, &WaveSpec { seed: Some(8), ..first }));
    assert_eq!(wave.parameters(200., &first).unwrap(), WaveModel::new(3, Some(7)).parameters(200., &first));
}

#[test]
fn a_disc_lasts_as_long_as_the_spec_has_one() {
    let bar = spec(WaveFields::default());
    let mut wave = shapes(&bar);
    assert!(wave.disc().is_none());
    assert!(!wave.configure(&round(60.), &bar));
    assert!(wave.disc().unwrap().is_active());
    wave.advance(0.4);
    let presence = wave.disc().unwrap().presence();
    assert!(!wave.configure(&WaveSpec { animated: false, ..round(80.) }, &round(60.)));
    assert_eq!(wave.disc().unwrap().presence(), presence);
    assert!(!wave.disc().unwrap().is_active());
    let other = WaveSpec { seed: Some(8), ..round(80.) };
    assert!(wave.configure(&other, &round(60.)));
    assert_ne!(wave.disc().unwrap().presence(), presence);
    assert!(!wave.configure(&WaveSpec { disc: None, ..other }, &other));
    assert!(wave.disc().is_none());
}

#[test]
fn a_level_is_heard_once_until_the_wave_restarts() {
    let first = spec(WaveFields::default());
    let mut wave = shapes(&first);
    assert_eq!([0., 0., 0.5].map(|level| wave.hears(level)), [true, false, true]);
    assert!(!wave.configure(&WaveSpec { max_level: 3., ..first }, &first));
    assert!(!wave.hears(0.5));
    assert!(wave.configure(&WaveSpec { seed: Some(8), ..first }, &first));
    assert!(wave.hears(0.5));
}

#[test]
fn a_level_is_a_share_of_the_maximum() {
    let round = WaveSpec { max_level: 2., ..round(60.) };
    let mut wave = shapes(&round);
    wave.set_level(0.5, &round);
    assert_eq!([wave.model().unwrap().target(), wave.disc().unwrap().target()], [0.25, 0.25]);
}

#[test]
fn only_the_shown_shape_moves() {
    let (bar, round) = (spec(WaveFields::default()), round(60.));
    let mut wave = shapes(&round);
    let model = |wave: &WaveShapes| wave.model().unwrap().parameters(200., &bar);
    let (still, resting) = (model(&wave), wave.parameters(200., &round));
    wave.advance(0.4);
    assert_eq!(model(&wave), still);
    assert_ne!(wave.parameters(200., &round), resting);
    assert_eq!(wave.parameters(200., &round).unwrap(), wave.disc().unwrap().parameters(60., false));
    assert!(!wave.configure(&bar, &round));
    wave.advance(0.4);
    assert_ne!(model(&wave), still);
    assert_eq!(wave.parameters(200., &bar).unwrap(), model(&wave));
}

#[test]
fn nothing_is_drawn_before_the_first_configuration() {
    assert!(WaveShapes::default().parameters(200., &WaveSpec::default()).is_none());
}

#[test]
fn frames_run_only_while_a_wave_moves() {
    assert_eq!(COLOR_DURATION, 0.3);
    assert_eq!((BAR_ALPHAS, DISC_ALPHAS), ([0.35, 0.55, 1.], [0.15, 0.3, 1.]));
    assert_eq!([-0.1, 1.].map(color_progress), [0., 1.]);
    assert!((color_progress(0.15) - 0.5).abs() < 1e-12);
    assert_eq!([0.01, 1., 0., -1.].map(step), [0.01, 0.05, 1. / 60., 1. / 60.]);
    let moves = |flat, calm, settled, animated, active| should_animate_wave(flat, || calm, settled, animated, || active);
    assert!(!moves(true, false, Some(false), true, true));
    assert!(moves(false, false, Some(false), false, false));
    assert!(!moves(false, false, Some(true), true, true));
    assert!(moves(false, false, None, true, true));
    assert!(!moves(false, false, None, true, false));
    assert!(!moves(false, false, None, false, true));
    assert!(!moves(false, true, None, true, true) && !moves(false, true, Some(false), true, true));
}

fn mix(from: &f64, to: &f64, share: f64) -> f64 {
    from + (to - from) * share
}

fn colors() -> WaveColors<i32, f64> {
    let mut colors = WaveColors::default();
    assert!(colors.change(vec![0], true));
    assert!(!colors.is_fading(), "the first colours are there at once");
    colors.show(vec![0.], mix);
    colors
}

#[test]
fn other_colors_fade_over_300_milliseconds_from_what_is_shown() {
    let near = |wave: &WaveColors<i32, f64>, value: f64| assert!((wave.shown()[0] - value).abs() < 1e-9, "{value}");
    let mut wave = colors();
    assert!(!wave.change(vec![0], true) && !wave.is_fading());
    assert!(wave.change(vec![1], true));
    for step in 0..3 {
        wave.show(vec![1.], mix);
        near(&wave, f64::from(step) / 6.);
        wave.advance(0.05);
    }
    wave.show(vec![1.], mix);
    near(&wave, 0.5);
    assert!(wave.change(vec![3], true));
    wave.show(vec![3.], mix);
    near(&wave, 0.5);
    wave.advance(0.15);
    wave.show(vec![3.], mix);
    near(&wave, 1.75);
    wave.advance(0.14);
    assert!(wave.is_fading());
    wave.advance(0.02);
    assert!(!wave.is_fading());
    wave.show(vec![3.], mix);
    assert_eq!(wave.shown(), [3.]);
}

#[test]
fn a_change_without_a_fade_is_there_at_once_and_ends_the_fade_before() {
    let mut wave = colors();
    assert!(wave.change(vec![1], true));
    assert!(wave.change(vec![2], false));
    assert!(!wave.is_fading());
    wave.show(vec![2.], mix);
    assert_eq!(wave.shown(), [2.]);
}
