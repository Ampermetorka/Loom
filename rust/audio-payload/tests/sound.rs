use loom_audio_payload::{Error, Limits, decode_file, open_file};

const FILES: [&[u8]; 2] = [
    include_bytes!("fixtures/joint.mp3"),
    include_bytes!("fixtures/joint.ogg"),
];

fn wave(samples: &[f32]) -> Vec<u8> {
    let size = samples.len() as u32 * 4;
    let words = [16, 2 << 16 | 3, 8000, 64000, 32 << 16 | 8];
    let mut file = b"RIFF".to_vec();
    file.extend((size + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(words.into_iter().flat_map(u32::to_le_bytes));
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    file
}

fn read(file: &[u8]) -> Result<Vec<u32>, Error> {
    let sound = open_file(file, Limits::STANDARD)?;
    let mut samples = vec![7.0; sound.frames() * sound.channels()];
    let frames = sound.read(file, &mut samples)?;
    assert!(frames <= sound.frames());
    samples.truncate(frames * sound.channels());
    Ok(samples.into_iter().map(f32::to_bits).collect())
}

fn whole(file: &[u8]) -> Result<Vec<u32>, Error> {
    let sound = decode_file(file, Limits::STANDARD)?;
    Ok(sound.samples.into_iter().map(f32::to_bits).collect())
}

#[test]
fn a_title_before_adts_keeps_the_same_frames_and_file_limit() {
    let frame = [
        0xff, 0xf1, 0x50, 0x80, 1, 0xbf, 0xfc, 0x21, 0x10, 4, 0x60, 0x8c, 0x1c,
    ];
    let audio = frame.repeat(2);
    let mut file = b"ID3\x03\0\0\0\0\0\x0cTIT2\0\0\0\x02\0\0\0A".to_vec();
    file.extend(&audio);
    let expected = decode_file(&audio, Limits::STANDARD).unwrap();
    assert_eq!(expected.samples.len(), 2 * 1024 * 2);
    assert_eq!(decode_file(&file, Limits::STANDARD).unwrap(), expected);
    assert_eq!(
        loom_audio_payload::decode_adts(&file, Limits::STANDARD).unwrap(),
        expected
    );
    assert_eq!(read(&file).unwrap(), whole(&audio).unwrap());
    let limits = Limits {
        max_file_bytes: file.len() as i64 - 1,
        ..Limits::STANDARD
    };
    assert_eq!(decode_file(&file, limits), Err(Error::LimitExceeded));
}

#[test]
fn a_sound_read_into_a_buffer_has_the_samples_or_the_error_of_the_whole_file() {
    let raw = wave(&[0.5, -0.0, 4.0, -4.0, 0.25, 1.0]);
    let loud = wave(&[0.5, 4.5]);
    assert_eq!(read(&raw).unwrap().len(), 6);
    assert_eq!(read(&loud), Err(Error::BadSamples));
    for file in FILES.into_iter().chain([&raw[..]]) {
        assert_eq!(read(file), whole(file));
        for place in (0..file.len()).step_by(file.len() / 60 + 1) {
            let mut damaged = file.to_vec();
            damaged[place] ^= 1 << (place % 8);
            assert_eq!(read(&damaged), whole(&damaged), "{place}");
            assert_eq!(read(&file[..place]), whole(&file[..place]), "{place}");
        }
    }
}

#[test]
fn a_buffer_of_another_size_is_refused_before_writing() {
    let raw = wave(&[0.5; 6]);
    for file in FILES.into_iter().chain([&raw[..]]) {
        let sound = open_file(file, Limits::STANDARD).unwrap();
        let count = sound.frames() * sound.channels();
        for size in [0, count - 1, count + 1] {
            let mut samples = vec![7.0; size];
            assert_eq!(sound.read(file, &mut samples), Err(Error::BadFormat));
            assert!(samples.iter().all(|sample| *sample == 7.0));
        }
        let mut samples = vec![7.0; count];
        for _ in 0..2 {
            assert_eq!(sound.read(file, &mut samples), Ok(sound.frames()));
        }
    }
}

#[test]
fn another_input_gives_an_error_and_no_panic() {
    let raw = wave(&[0.5; 6]);
    for file in [FILES[0], &raw] {
        let sound = open_file(file, Limits::STANDARD).unwrap();
        let mut samples = vec![0.0; sound.frames() * sound.channels()];
        for size in [0, 1, file.len() / 2, file.len() - 1] {
            assert!(sound.read(&file[..size], &mut samples).is_err());
        }
    }
}
