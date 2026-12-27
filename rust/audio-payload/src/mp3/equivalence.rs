use super::{Decoder, File, Synth, parts};

#[test]
fn synthesis_matches_the_reference_for_all_block_types() {
    let expected = include_bytes!("../../tests/fixtures/synthesis.f32le");
    let mut synth = Synth::default();
    let mut state = 0x5eed_cafe_1234_5678_u64;
    let mut samples = Vec::with_capacity(576);
    let sequence = [
        (0, false),
        (1, false),
        (2, false),
        (3, false),
        (0, true),
        (1, true),
        (2, true),
        (3, true),
        (2, false),
        (2, true),
        (0, false),
        (0, true),
    ];
    assert_eq!(expected.len(), sequence.len() * 576 * 4);
    for ((kind, mixed), block) in sequence.into_iter().zip(expected.chunks_exact(576 * 4)) {
        let mut spectrum = [0.0; 576];
        for row in 0..36 {
            for lane in 0..16 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                spectrum[(row % 2 * 16 + lane) * 18 + row / 2] =
                    (state >> 32) as i32 as f32 / i32::MAX as f32 * 0.25;
            }
        }
        samples.clear();
        synth.render(&spectrum, kind, mixed, &mut samples);
        assert_eq!(samples.len(), 576);
        for (sample, bytes) in samples.iter().zip(block.chunks_exact(4)) {
            let reference = f32::from_le_bytes(bytes.try_into().unwrap());
            assert!((sample - reference).abs() <= 4e-6);
        }
    }
}

#[test]
fn scale_factor_parts_match_each_reference_table_row() {
    let counts = [
        [[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]],
        [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]],
        [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]],
        [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]],
        [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]],
        [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]],
    ];
    for intensity in [false, true] {
        for shape in 0..3 {
            for code in 0..512 {
                let adjusted = if intensity { code / 2 + 512 } else { code };
                let (table, widths) = match adjusted {
                    0..400 => (0, [code / 80, code / 16 % 5, code / 4 % 4, code % 4]),
                    400..500 => (1, [(code - 400) / 20, (code - 400) / 4 % 5, code % 4, 0]),
                    500..512 => (2, [(code - 500) / 3, (code - 500) % 3, 0, 0]),
                    512..692 => (3, [code / 72, code / 12 % 6, code / 2 % 6, 0]),
                    692..756 => (
                        4,
                        [
                            (code / 2 - 180) / 16,
                            (code / 2 - 180) / 4 % 4,
                            (code / 2 - 180) % 4,
                            0,
                        ],
                    ),
                    _ => (5, [(code / 2 - 244) / 3, (code / 2 - 244) % 3, 0, 0]),
                };
                let expected = std::array::from_fn(|i| (counts[table][shape][i], widths[i]));
                assert_eq!(parts(code, intensity, shape), expected);
            }
        }
    }
}

#[test]
fn reservoir_compacts_across_many_frames() {
    let bytes = include_bytes!("../../tests/fixtures/joint.mp3");
    let file = File::new(bytes).unwrap();
    let mut decoder = Decoder::new(file.header, file.channels);
    let mut planes = vec![Vec::new(); file.channels];
    for _ in 0..15 {
        for packet in &file.packets {
            decoder
                .decode(&bytes[packet.clone()], packet.start, &mut planes)
                .unwrap();
        }
    }
    let count = file.packets.len() * file.header.granules() * 576 * 15;
    assert_eq!(planes[0].len(), count);
    assert_eq!(planes[1].len(), count);
    assert!(planes[0].iter().all(|s| s.is_finite()));
}

#[test]
fn silent_granules_preserve_the_tail_and_the_next_attack() {
    for gap in [0, 1, 2, 3, 4, 17] {
        let mut channel = super::Channel::default();
        let mut reference = super::Channel::default();
        let mut samples = Vec::new();
        let mut expected = Vec::new();
        for step in 0..(gap + 2) * 8 {
            let g = super::Granule {
                kind: step % 4,
                mixed: step % 8 >= 4,
                ..Default::default()
            };
            let bands = super::layout(0, g.shape());
            let active = step % (gap + 2) == gap;
            channel.used = if active { 576 } else { 0 };
            channel.spectrum.fill(0.0);
            if active {
                channel.spectrum[3] = 0.75;
                channel.spectrum[565] = -0.5;
            }
            reference.used = 576;
            reference.spectrum = channel.spectrum;
            channel.render(g, &bands, &mut samples);
            reference.render(g, &bands, &mut expected);
        }
        assert_eq!(samples.len(), expected.len());
        for (i, (a, b)) in samples.iter().zip(&expected).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "gap {gap}, sample {i}");
        }
    }
}
