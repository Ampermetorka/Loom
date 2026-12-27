use super::{Rng, corpora, mutate, token_soup_from};
use loom_aseprite_import::{Layout, parse};
use loom_audio_payload::{Limits, Pcm, decode_file};
use loom_wire_bytes::{decode_base64, decode_zstandard};
use std::sync::OnceLock;

fn decoded(items: impl Iterator<Item = &'static str>) -> Vec<Vec<u8>> {
    items.filter_map(|text| decode_base64(text.as_bytes())).collect()
}

fn zstandard_corpus() -> &'static [(usize, Vec<u8>)] {
    static CORPUS: OnceLock<Vec<(usize, Vec<u8>)>> = OnceLock::new();
    CORPUS.get_or_init(|| {
        corpora::ZSTANDARD.iter().filter_map(|(size, text)| decode_base64(text.as_bytes()).map(|frame| (*size, frame))).collect()
    })
}

fn aseprite_corpus() -> &'static [Vec<u8>] {
    static CORPUS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    CORPUS.get_or_init(|| decoded(corpora::ASEPRITE.into_iter()))
}

fn sound_corpus() -> &'static [Vec<u8>] {
    static CORPUS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    CORPUS.get_or_init(|| decoded(corpora::SOUND.into_iter()))
}

pub fn zstandard_input(rng: &mut Rng) -> Vec<u8> {
    let corpus = zstandard_corpus();
    let frame = &corpus[rng.below(corpus.len())].1;
    mutate(frame, rng)
}

pub fn aseprite_input(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(8) {
        let count = rng.below(96);
        return (0..count).map(|_| rng.below(256) as u8).collect();
    }
    let corpus = aseprite_corpus();
    let sample = &corpus[rng.below(corpus.len())];
    mutate(sample, rng)
}

const SOUND_FIELDS: [&str; 19] = [
    "moov", "mvhd", "mdhd", "elst", "stsd", "stts", "stsc", "stsz", "stco", "esds", "alac", "desc", "kuki", "pakt", "data",
    "Info", "Lavc", "COMM", "SSND",
];

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

pub fn sound_input(rng: &mut Rng, iteration: i64) -> Vec<u8> {
    let corpus = sound_corpus();
    let mut file = corpus[rng.below(corpus.len())].clone();
    for _ in 0..rng.below(4) {
        let field = rng.pick(&SOUND_FIELDS);
        let Some(found) = find(&file, field.as_bytes()) else { continue };
        let at = found as i64 - 4 + (rng.below(12) * 4) as i64;
        if at < 0 || at as usize + 4 > file.len() {
            continue;
        }
        let random = rng.below(4096) as u32;
        let value: u32 = rng.pick(&[0, 1, 2, 3, 4, 7, 0x7f, 0xffff, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, random]);
        file.splice(at as usize..at as usize + 4, value.to_be_bytes());
    }
    let file = if iteration % 3 == 0 { file } else { mutate(&file, rng) };
    sealed(file)
}

fn sealed(mut bytes: Vec<u8>) -> Vec<u8> {
    let mut start = 0;
    while start + 27 <= bytes.len() && bytes[start..].starts_with(b"OggS") {
        let body = start + 27 + bytes[start + 26] as usize;
        if body > bytes.len() {
            break;
        }
        let end = bytes.len().min(bytes[start + 27..body].iter().fold(body, |sum, &lace| sum + lace as usize));
        let mut checksum: u32 = 0;
        for index in start..end {
            checksum ^= if (start + 22..start + 26).contains(&index) { 0 } else { (bytes[index] as u32) << 24 };
            for _ in 0..8 {
                checksum = (checksum << 1) ^ if checksum >> 31 == 1 { 0x04c1_1db7 } else { 0 };
            }
        }
        for index in 0..4 {
            bytes[start + 22 + index] = (checksum >> (index * 8)) as u8;
        }
        start = end;
    }
    bytes
}

pub fn audio_input(rng: &mut Rng, iteration: i64) -> Vec<u8> {
    let channels: usize = if iteration % 2 == 0 { 1 } else { 2 };
    let mut input = vec![b'T', b'G', b'A', b'1', 1, 0, channels as u8, 0];
    input.extend(8000u32.to_le_bytes());
    input.extend(12u32.to_le_bytes());
    for _ in 0..12 * channels {
        input.extend(0.25f32.to_le_bytes());
    }
    if iteration % 6 == 0 { input } else { mutate(&input, rng) }
}

pub fn execute_zstandard(data: &[u8]) {
    let sizes: Vec<usize> = std::iter::once(0).chain(zstandard_corpus().iter().map(|(size, _)| *size)).collect();
    for size in sizes {
        let Some(output) = decode_zstandard(data, size) else { continue };
        assert_eq!(output.len(), size);
        let twice = [data, data].concat();
        let expected = [output.as_slice(), output.as_slice()].concat();
        assert_eq!(decode_zstandard(&twice, size * 2), Some(expected));
    }
}

pub fn execute_aseprite(data: &[u8]) {
    let Ok(document) = parse(data) else { return };
    assert!(document.width() >= 1 && document.height() >= 1 && !document.frames().is_empty());
    let cells = document.width() * document.height();
    let _ = document.compose_frames(|_, pixels| assert_eq!(pixels.len(), cells));
    if let Ok(build) = document.make_sprite_sheet("fuzz", Layout::default()) {
        assert!(build.frame_width >= 1 && build.frame_height >= 1 && build.columns >= 1);
        for clip in &build.clips {
            assert!(clip.fps.is_finite() && clip.fps >= 0.0 && clip.fps <= 240.0);
        }
    }
}

pub fn execute_sound(data: &[u8]) {
    for limits in [Limits::UNTRUSTED, Limits::PLUGIN] {
        let Ok(payload) = decode_file(data, limits) else { continue };
        assert!(payload.validate(limits).is_ok());
        assert_eq!(decode_file(data, limits).ok(), Some(payload));
    }
}

pub fn execute_audio(data: &[u8]) {
    for limits in [Limits::UNTRUSTED, Limits::PLUGIN, Limits::STANDARD] {
        let parsed = Pcm::parse(data, limits);
        let payload = parsed.as_ref().ok().and_then(|pcm| pcm.decode().ok());
        assert_eq!(parsed.is_ok(), payload.is_some());
        if let Some(payload) = payload {
            assert_eq!(payload.encode().ok().as_deref(), Some(data));
        }
    }
}

pub fn shader_input(rng: &mut Rng, iteration: i64) -> Vec<u8> {
    if iteration % 3 == 0 {
        let count = 1 + rng.below(80);
        return token_soup_from(rng, &corpora::SHADER_TOKENS, count).into_bytes();
    }
    let sample = corpora::SHADERS[rng.below(corpora::SHADERS.len())].as_bytes();
    if iteration % 7 == 0 { sample.to_vec() } else { mutate(sample, rng) }
}

pub fn execute_shader(data: &[u8]) {
    let source = String::from_utf8_lossy(data);
    if let Ok(program) = loom_compiler::shader::compile(&source, "s") {
        assert!(program.validate().is_ok());
        let _ = loom_compiler::shader::program_value(&program);
    }
    let document = format!("shader s \"\"\"\n{source}\n\"\"\"\nMetalView(\"s\").frame(width: 20, height: 20)");
    let _ = loom_compiler::compile(&document, &super::options(loom_compiler::Trust::Untrusted));
}

pub fn spelling_input(rng: &mut Rng) -> Vec<u8> {
    let sample = corpora::SPELLING[rng.below(corpora::SPELLING.len())];
    let mut affixes = damaged(sample.0, rng);
    affixes.retain(|&byte| byte != 0);
    affixes.push(0);
    affixes.extend(damaged(sample.1, rng));
    affixes
}

fn damaged(text: &str, rng: &mut Rng) -> Vec<u8> {
    let mut lines: Vec<&str> = text.split('\n').filter(|line| !line.is_empty()).collect();
    if rng.chance(40) {
        let line = lines[rng.below(lines.len())];
        let at = rng.below(lines.len() + 1);
        lines.insert(at, line);
    }
    if rng.chance(20) {
        let at = rng.below(lines.len());
        lines.remove(at);
    }
    let mut bytes = lines.join("\n").into_bytes();
    for _ in 0..rng.below(6) {
        if bytes.is_empty() {
            continue;
        }
        let at = rng.below(bytes.len());
        match rng.below(4) {
            0 => bytes[at] = rng.below(256) as u8,
            1 => {
                bytes.remove(at);
            }
            2 => {
                let byte = rng.pick(b"0/*?()[]^$.\n #1AS");
                bytes.insert(at, byte);
            }
            _ => {
                let end = bytes.len().min(at + rng.below(12));
                bytes.drain(at..end);
            }
        }
    }
    bytes
}

pub fn execute_spelling(data: &[u8], rng: &mut Rng) {
    let middle = data.iter().position(|&byte| byte == 0).unwrap_or(data.len());
    let Some(dictionary) = loom_spelling::Dictionary::read(&data[..middle], &data[(middle + 1).min(data.len())..]) else {
        return;
    };
    let letters: Vec<char> = "abegilrstwxyzAZ-'.ß’".chars().collect();
    for _ in 0..4 {
        let long = rng.chance(10);
        let count = rng.below(if long { 120 } else { 14 });
        let word: String = (0..count).map(|_| rng.pick(&letters)).collect();
        let _ = dictionary.accepts(&word);
        if rng.chance(25) {
            assert!(dictionary.suggestions(&word, 3).len() <= 3);
        }
    }
}
