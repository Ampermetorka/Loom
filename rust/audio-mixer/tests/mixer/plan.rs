use loom_audio_mixer::{BadFormat, Clip, Listener, Placement, ReadHead, synth};

#[test]
fn a_sound_is_read_to_its_end_once() {
    let mut head = ReadHead::new(10, 10, false, 0.2);
    assert_eq!(head.take(0), None);
    let parts = [head.take(5), head.take(5), head.take(5)];
    assert_eq!(parts, [Some(2..7), Some(7..10), None]);
}

#[test]
fn a_loop_goes_back_to_the_start() {
    let mut head = ReadHead::new(10, 10, true, 0.8);
    let parts = [head.take(6), head.take(6), head.take(6), head.take(6)];
    assert_eq!(parts, [Some(8..10), Some(0..6), Some(6..10), Some(0..6)]);
    assert_eq!(ReadHead::new(10, 10, true, 5.0).take(4), Some(0..4));
    assert_eq!(ReadHead::new(10, 10, false, -1.0).take(4), Some(0..4));
    assert_eq!(ReadHead::new(0, 10, true, 0.0).take(4), None);
}

#[test]
fn passing_is_the_same_as_taking() {
    for loops in [false, true] {
        for start in 0..=7 {
            for count in 0..40 {
                let mut taken = ReadHead::new(7, 1, loops, f64::from(start));
                let mut passed = taken;
                let mut left = count;
                while let Some(part) = taken.take(left) {
                    left -= part.len();
                }
                passed.pass(count);
                assert_eq!(passed, taken, "{loops} {start} {count}");
            }
        }
    }
}

#[test]
fn passing_large_counts_does_not_overflow() {
    let mut looping = ReadHead::new(100, 1, true, 10.0);
    looping.pass(usize::MAX);
    assert_eq!(looping.cursor(), ((usize::MAX - 91) % 100) + 1);

    let mut looping_from_zero = ReadHead::new(100, 1, true, 0.0);
    looping_from_zero.pass(0);
    assert_eq!(looping_from_zero.cursor(), 0);
    looping_from_zero.pass(usize::MAX);
    assert_eq!(looping_from_zero.cursor(), ((usize::MAX - 1) % 100) + 1);

    let mut looping_from_end = ReadHead::new(100, 1, true, 100.0);
    looping_from_end.pass(usize::MAX);
    assert_eq!(looping_from_end.cursor(), ((usize::MAX - 1) % 100) + 1);

    let mut once = ReadHead::new(100, 1, false, 10.0);
    once.pass(usize::MAX);
    assert_eq!(once.cursor(), 100);

    let mut empty_loop = ReadHead::new(0, 1, true, 0.0);
    empty_loop.pass(0);
    assert_eq!(empty_loop.cursor(), 0);
    empty_loop.pass(usize::MAX);
    assert_eq!(empty_loop.cursor(), 0);

    let mut empty_once = ReadHead::new(0, 1, false, 0.0);
    empty_once.pass(usize::MAX);
    assert_eq!(empty_once.cursor(), 0);

    let mut huge = ReadHead::new(usize::MAX, 1, true, 0.0);
    huge.pass(usize::MAX);
    assert_eq!(huge.cursor(), usize::MAX);
    huge.pass(usize::MAX);
    assert_eq!(huge.cursor(), usize::MAX);

    let mut huge_once = ReadHead::new(usize::MAX, 1, false, f64::INFINITY);
    huge_once.pass(usize::MAX);
    assert_eq!(huge_once.cursor(), usize::MAX);

    let mut single = ReadHead::new(1, 1, true, 1.0);
    single.pass(usize::MAX);
    assert_eq!(single.cursor(), 1);
}

#[test]
fn a_clip_needs_whole_frames_and_a_rate() {
    assert!(Clip::new(vec![0.0; 6], 2, 48_000).is_ok());
    let refused = [
        (0, 1, 48_000),
        (5, 2, 48_000),
        (6, 3, 48_000),
        (6, 0, 48_000),
        (6, 1, 0),
        (89_479, 1, 1),
    ];
    for (samples, channels, rate) in refused {
        let clip = Clip::new(vec![0.0; samples], channels, rate);
        assert_eq!(clip.err(), Some(BadFormat), "{samples} {channels} {rate}");
    }
    assert_eq!(Clip::check_format(2, 48_000, 3), Ok(()));
    assert_eq!(Clip::check_format(1, 1, 89_478), Ok(()));
    for (channels, rate, frames) in [
        (0, 48_000, 4),
        (3, 48_000, 4),
        (1, 0, 4),
        (1, 48_000, 0),
        (1, 1, 89_479),
        (1, 48_000, u32::MAX as usize),
    ] {
        assert_eq!(
            Clip::check_format(channels, rate, frames),
            Err(BadFormat),
            "{channels} {rate} {frames}"
        );
    }
    #[cfg(target_pointer_width = "64")]
    assert_eq!(
        Clip::check_format(1, 48_000, u32::MAX as usize + 1),
        Err(BadFormat)
    );
}

#[test]
fn a_placed_sound_gets_quieter_and_moves_to_its_side() {
    let near = Placement::new(0.0, Some([1.0, 0.0, 0.0]), 10.0, 1.0);
    let far = Placement::new(0.0, Some([-9.0, 0.0, 0.0]), 10.0, 1.0);
    assert!(near.pan > 0.0 && near.attenuation > 0.9);
    assert!(far.pan == -1.0 && far.attenuation < 0.1);
    let outside = Placement::new(0.0, Some([0.0, 11.0, 0.0]), 10.0, 1.0);
    assert_eq!(outside.attenuation, 0.0);
    let everywhere = Placement::new(0.3, None, 10.0, 1.0);
    assert_eq!((everywhere.pan, everywhere.attenuation), (0.3, 1.0));
    let right = Placement {
        pan: 1.0,
        attenuation: 1.0,
    }
    .point(&Listener::default());
    assert!((right[0] - 1.0).abs() < 1e-6 && right[2].abs() < 1e-6);
}

#[test]
fn a_sound_without_a_position_or_range_keeps_its_pan_and_full_volume() {
    for (offset, range) in [
        (None, 400.0),
        (Some([0.0; 3]), 0.0),
        (Some([90.0, 0.0, 0.0]), 0.0),
        (Some([90.0, 0.0, 0.0]), -5.0),
        (Some([90.0, 0.0, 0.0]), f32::NAN),
    ] {
        let placed = Placement::new(-0.3, offset, range, 1.0);
        assert_eq!((placed.pan, placed.attenuation), (-0.3, 1.0));
    }
}

#[test]
fn horizontal_offset_pans_and_distance_attenuates() {
    for (pan, offset, expected) in [
        (0.0, [100.0, 0.0, 0.0], (0.5, 0.84375)),
        (0.25, [-100.0, 0.0, 0.0], (-0.25, 0.84375)),
        (0.25, [0.0, 200.0, 0.0], (0.25, 0.5)),
        (0.0, [0.0, 0.0, 900.0], (0.0, 1.0)),
    ] {
        let placed = Placement::new(pan, Some(offset), 400.0, 1.0);
        assert_eq!((placed.pan, placed.attenuation), expected);
    }
    let diagonal = Placement::new(0.0, Some([30.0, 40.0, 0.0]), 100.0, 1.0);
    assert!((diagonal.pan - 0.6).abs() <= 1e-6);
    assert!((diagonal.attenuation - 0.5).abs() <= 1e-6);
}

#[test]
fn pan_stops_at_the_sides_and_volume_at_the_range() {
    let place = |pan, offset| Placement::new(pan, Some(offset), 400.0, 1.0);
    let right = place(0.0, [200.0, 0.0, 0.0]);
    assert_eq!((right.pan, right.attenuation), (1.0, 0.5));
    assert_eq!(place(0.9, [100.0, 0.0, 0.0]).pan, 1.0);
    let left = place(0.0, [-400.0, 0.0, 0.0]);
    assert_eq!((left.pan, left.attenuation), (-1.0, 0.0));
    assert_eq!(place(0.0, [0.0, 5000.0, 0.0]).attenuation, 0.0);
    assert_eq!(
        place(0.0, [f32::INFINITY, 0.0, 0.0]),
        place(0.0, [5000.0, 0.0, 0.0])
    );
}

#[test]
fn rolloff_bends_the_curve_and_ignores_zero_or_less() {
    let halfway = |rolloff| Placement::new(0.0, Some([0.0, 200.0, 0.0]), 400.0, rolloff);
    assert!((halfway(2.0).attenuation - 0.25).abs() <= 1e-6);
    assert!((halfway(0.5).attenuation - 0.70710678).abs() <= 1e-6);
    for rolloff in [0.0, -1.0, f32::NAN] {
        assert_eq!(halfway(rolloff).attenuation, 0.5);
    }
}

#[test]
fn unknown_position_stays_nan() {
    let sideways = Placement::new(0.0, Some([f32::NAN, 0.0, 0.0]), 400.0, 1.0);
    assert!(sideways.pan.is_nan());
    assert!(sideways.attenuation.is_nan());
    let vertical = Placement::new(0.25, Some([0.0, f32::NAN, 0.0]), 400.0, 1.0);
    assert_eq!(vertical.pan, 0.25);
    assert!(vertical.attenuation.is_nan());
}

#[test]
fn pan_turns_around_the_listener() {
    let forward = [0.0, 0.0, -1.0];
    let up = [0.0, 1.0, 0.0];
    let back = [0.0, 0.0, 4.0];
    for (pan, forward, up, expected) in [
        (0.0, forward, up, [10.0, 20.0, 29.0]),
        (1.0, forward, up, [11.0, 20.0, 30.0]),
        (-1.0, forward, up, [9.0, 20.0, 30.0]),
        (0.5, forward, up, [10.7071, 20.0, 29.2929]),
        (0.0, back, up, [10.0, 20.0, 31.0]),
        (1.0, back, up, [9.0, 20.0, 30.0]),
        (1.0, [1.0, 0.0, 0.0], [0.0, 0.0, 3.0], [10.0, 19.0, 30.0]),
    ] {
        let listener = Listener {
            position: [10.0, 20.0, 30.0],
            forward,
            up,
        };
        let point = Placement::new(pan, None, 400.0, 1.0).point(&listener);
        for (actual, expected) in point.into_iter().zip(expected) {
            assert!((actual - expected).abs() <= 1e-4);
        }
    }
}

#[test]
fn every_built_in_sound_is_there_and_stays_in_range() {
    for name in synth::NAMES {
        let clip = synth::make(name).unwrap();
        let sound = clip.channel(0);
        assert!(sound.iter().all(|value| value.abs() <= 1.0), "{name}");
        assert!(sound.iter().any(|value| value.abs() > 0.05), "{name}");
        assert!(clip.frames() > 1_000, "{name}");
        assert_eq!(sound, synth::make(name).unwrap().channel(0), "{name}");
    }
    assert!(synth::LOOPS.iter().all(|name| synth::NAMES.contains(name)));
    assert!(synth::make("nothing").is_none());
}

#[test]
fn the_engine_is_two_saws_an_octave_apart_over_a_rumble() {
    let saw = |frequency: f64, time: f64| {
        let phase = 2.0 * std::f64::consts::PI * frequency * time;
        let value = (1..=8).fold(0.0, |value, harmonic| {
            let order = f64::from(harmonic);
            value + (phase * order).sin() / order
        });
        -2.0 / std::f64::consts::PI * value
    };
    let clip = synth::make("engine").unwrap();
    assert_eq!((clip.channels(), clip.frames()), (1, 96_000));
    for (frame, sample) in clip.channel(0).iter().enumerate() {
        let time = frame as f64 / 48_000.0;
        let rumble = (2.0 * std::f64::consts::PI * 27.5 * time).sin();
        let expected = (saw(55.0, time) * 0.5 + saw(110.0, time) * 0.25 + rumble * 0.3) * 0.45;
        assert_eq!(sample.to_bits(), (expected as f32).to_bits(), "{frame}");
    }
}

#[test]
fn built_in_songs_keep_their_samples_where_a_note_ends() {
    let frames = [11_999, 12_000, 12_001, 24_000, 24_001, 96_000, 96_001];
    let songs = [
        (
            "music1",
            [
                0.05341665, 0.05131409, 0.0984013, 0.0407959, 0.01383862, 0.01318817, 0.02085208,
            ],
        ),
        (
            "music2",
            [
                0.03862915,
                0.0437315,
                0.01191466,
                0.0407959,
                0.01195571,
                0.01318817,
                0.02106835_f32,
            ],
        ),
    ];
    for (name, expected) in songs {
        let clip = synth::make(name).unwrap();
        assert_eq!(
            (clip.channels(), clip.frames(), clip.rate()),
            (2, 384_000, 48_000)
        );
        for (frame, peak) in frames.into_iter().zip(expected) {
            let sample = clip.channel(0)[frame]
                .abs()
                .max(clip.channel(1)[frame].abs());
            assert!(
                (sample - peak).abs() < 0.000_001,
                "{name} {frame}: {sample}"
            );
        }
    }
}
