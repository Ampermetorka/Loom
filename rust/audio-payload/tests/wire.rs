use loom_audio_payload::{Error, Limits, Payload, Pcm, decode_wave};

const GOLDEN: [u8; 32] = [
    0x54, 0x47, 0x41, 0x31, 1, 0, 2, 0, 0x40, 0x1f, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0x80, 0, 0, 0x80,
    0x40, 0, 0, 0x80, 0xc0, 1, 0, 0, 0,
];

#[test]
fn pcm_preserves_sample_bits_and_layout_for_a_slice() {
    let mut framed = vec![7, 8, 9];
    framed.extend_from_slice(&GOLDEN);
    framed.push(10);
    let pcm = Pcm::parse(&framed[3..35], Limits::UNTRUSTED).unwrap();
    let payload = pcm.decode().unwrap();
    assert_eq!(
        (pcm.sample_rate(), pcm.channels(), pcm.frames()),
        (8000, 2, 2)
    );
    assert_eq!(payload.encode().unwrap(), GOLDEN);
    assert_eq!(payload.validate(Limits::UNTRUSTED), Ok(()));
    let mut out = [1.0; 4];
    pcm.read(1, 0, &mut out[1..3]);
    assert_eq!(
        out.map(f32::to_bits),
        [1.0f32.to_bits(), 0xc0800000, 1, 1.0f32.to_bits()]
    );
    let previous = out;
    pcm.read(usize::MAX, 0, &mut out);
    pcm.read(0, usize::MAX, &mut out);
    assert_eq!(out, previous);
}

#[test]
fn pcm_preserves_error_order_and_budget_edges() {
    let refuse = |data: &[u8], limits, expected| {
        assert_eq!(Pcm::parse(data, limits).unwrap_err(), expected);
    };
    for end in 0..GOLDEN.len() {
        refuse(&GOLDEN[..end], Limits::UNTRUSTED, Error::Truncated);
    }
    for (index, value, expected) in [
        (0, 0, Error::BadMagic),
        (4, 0, Error::UnsupportedVersion),
        (6, 0, Error::BadFormat),
        (7, 1, Error::BadFormat),
        (12, 0, Error::BadFormat),
    ] {
        let mut bytes = GOLDEN;
        bytes[index] = value;
        refuse(&bytes, Limits::UNTRUSTED, expected);
    }
    let limit = Limits {
        max_payload_bytes: 31,
        ..Limits::UNTRUSTED
    };
    refuse(&GOLDEN[..16], limit, Error::LimitExceeded);
    refuse(
        &GOLDEN,
        Limits {
            max_seconds: f64::NAN,
            ..Limits::STANDARD
        },
        Error::LimitExceeded,
    );
    let mut bytes = GOLDEN.to_vec();
    bytes.extend([0]);
    refuse(&bytes, Limits::PLUGIN, Error::TrailingBytes);
    for bits in [
        0x40800001u32,
        0xc0800001,
        0x7f800000,
        0xff800000,
        0x7fc00000,
    ] {
        for offset in [16, 28] {
            let mut bytes = GOLDEN;
            bytes[offset..offset + 4].copy_from_slice(&bits.to_le_bytes());
            refuse(&bytes, Limits::STANDARD, Error::BadSamples);
        }
    }
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut chunk = id.to_vec();
    chunk.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
    chunk.extend_from_slice(body);
    if body.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

fn wave(tag: u16, bits: u16, channels: u16, samples: &[u8]) -> Vec<u8> {
    let stride = channels * (bits / 8);
    let mut fmt = tag.to_le_bytes().to_vec();
    fmt.extend(channels.to_le_bytes());
    fmt.extend(8000u32.to_le_bytes());
    fmt.extend((8000u32 * u32::from(stride)).to_le_bytes());
    fmt.extend(stride.to_le_bytes());
    fmt.extend(bits.to_le_bytes());
    let mut chunks = b"WAVE".to_vec();
    chunks.extend(chunk(b"JUNK", &[1]));
    chunks.extend(chunk(b"fmt ", &fmt));
    chunks.extend(chunk(b"data", samples));
    chunk(b"RIFF", &chunks)
}

#[test]
fn wave_checks_padding_budgets_and_planar_order() {
    let input = wave(1, 8, 2, &[0, 128, 64, 192, 255, 1]);
    let limits = Limits {
        max_seconds: 3.0 / 8000.0,
        max_payload_bytes: 40,
        max_file_bytes: input.len() as i64,
        ..Limits::PLUGIN
    };
    let decoded = decode_wave(&input, limits).unwrap();
    assert_eq!(
        decoded.samples,
        [-1.0, -0.5, 127.0 / 128.0, 0.0, 0.5, -127.0 / 128.0]
    );
    for end in 0..input.len() {
        assert_eq!(decode_wave(&input[..end], limits), Err(Error::Truncated));
    }
    for smaller in [
        Limits {
            max_file_bytes: limits.max_file_bytes - 1,
            ..limits
        },
        Limits {
            max_payload_bytes: 39,
            ..limits
        },
        Limits {
            max_seconds: 0.00037,
            ..limits
        },
    ] {
        assert_eq!(decode_wave(&input, smaller), Err(Error::LimitExceeded));
    }
    for other in [
        Limits {
            max_channels: 1,
            ..limits
        },
        Limits {
            min_sample_rate: 8001,
            ..limits
        },
    ] {
        assert_eq!(decode_wave(&input, other), Err(Error::BadFormat));
    }
}

#[test]
fn wave_checks_double_amplitude_before_narrowing() {
    for x in [
        f64::NAN,
        f64::INFINITY,
        4.0f64.next_up(),
        (-4.0f64).next_down(),
    ] {
        assert_eq!(
            decode_wave(&wave(3, 64, 1, &x.to_le_bytes()), Limits::PLUGIN),
            Err(Error::BadSamples)
        );
    }
    for x in [-0.0f64, std::f64::consts::PI, -4.0, 4.0] {
        let decoded = decode_wave(&wave(3, 64, 1, &x.to_le_bytes()), Limits::PLUGIN).unwrap();
        assert_eq!(decoded.samples[0].to_bits(), (x as f32).to_bits());
    }
}

fn tone(frames: usize, rate: i64, channels: i64) -> Vec<u8> {
    let wave =
        |i: usize| (i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() as f32 / 2.;
    let payload = Payload {
        rate,
        channels,
        frames: frames as i64,
        samples: (0..channels).flat_map(|_| (0..frames).map(wave)).collect(),
    };
    payload.encode().unwrap()
}

#[test]
fn a_payload_is_limited_by_trust_format_and_impossible_counts() {
    let error = |data: &[u8], limits| Pcm::parse(data, limits).err();
    let nine = tone(48000 * 9, 48000, 1);
    assert_eq!(error(&nine, Limits::UNTRUSTED), Some(Error::LimitExceeded));
    assert_eq!(error(&nine, Limits::PLUGIN), None);
    let none = Limits {
        max_channels: 0,
        ..Limits::STANDARD
    };
    assert_eq!(error(&GOLDEN, none), Some(Error::BadFormat));
    for (offset, word, expected) in [
        (8, 96000u32, Error::BadFormat),
        (12, 0, Error::BadFormat),
        (12, u32::MAX, Error::LimitExceeded),
    ] {
        let mut bytes = GOLDEN;
        bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        assert_eq!(error(&bytes, Limits::PLUGIN), Some(expected), "{word}");
    }
    let payload = Payload {
        rate: 48000,
        channels: 2,
        frames: i64::MAX,
        samples: vec![0., 1.],
    };
    assert_eq!(payload.validate(Limits::STANDARD), Err(Error::BadFormat));
    assert!(payload.channel(0).is_empty() && payload.channel(-1).is_empty());
}

#[test]
fn a_changed_payload_is_refused_or_keeps_every_byte() {
    let seeds = [tone(64, 48000, 1), tone(300, 22050, 2), tone(1, 8000, 1)];
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let words = [
        0,
        1,
        0x7fff_ffff,
        u32::MAX,
        0x7fc0_0000,
        0x7f80_0000,
        48000,
        8000,
    ];
    let mut accepted = 0;
    for i in 0..30000 {
        let mut data = seeds[i % seeds.len()].clone();
        match next(6) {
            0 => {
                for _ in 0..=next(8) {
                    let place = next(data.len());
                    data[place] ^= next(256) as u8;
                }
            }
            1 => data.truncate(next(data.len() + 1)),
            2 => data.extend((0..next(9)).map(|_| next(256) as u8)),
            3 => {
                let place = next(4) * 4;
                data[place..place + 4].copy_from_slice(&words[next(words.len())].to_le_bytes());
            }
            4 => data = (0..next(64)).map(|_| next(256) as u8).collect(),
            _ => {
                let place = 16 + next(data.len() / 4 - 4) * 4;
                data[place..place + 4].copy_from_slice(&f32::NAN.to_le_bytes());
            }
        }
        for limits in [Limits::UNTRUSTED, Limits::PLUGIN, Limits::STANDARD] {
            if let Ok(pcm) = Pcm::parse(&data, limits) {
                let payload = pcm.decode().unwrap();
                assert_eq!(payload.validate(limits), Ok(()));
                assert_eq!(payload.encode().unwrap(), data);
                accepted += 1;
            }
        }
    }
    assert!(accepted > 0);
}
