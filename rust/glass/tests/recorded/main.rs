#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod builder;
mod controls;
mod model;
mod outline;
mod scenes;
mod wave;

use loom_wire_bytes::decode_zstandard;
use std::str::SplitWhitespace;

type Answer = fn(&mut Tokens) -> String;

const COMMIT: &[u8] = b"9668625bbaadacb5db1cbe865cfe89b4ac8c55d8\n";
const SEEDS: &[u8] = b"seeds 2612 2613 2614 2615 2616\n";

const KINDS: [(&str, usize, Answer); 32] = [
    ("w z", 5, wave::random),
    ("w s", 68, wave::spec),
    ("w m", 38, wave::wave),
    ("w d", 47, wave::disc),
    ("w h", 54, wave::shapes),
    ("w r", 210, wave::rules),
    ("w c", 206, wave::colors),
    ("o f", 54, outline::fit),
    ("o c", 75, outline::place),
    ("o r", 99, outline::rings),
    ("ev", 57, model::evaluated),
    ("st", 23, model::settling),
    ("fx", 199, model::flex),
    ("sv", 75, model::value),
    ("pr", 48, model::press),
    ("gs", 47, model::glow),
    ("ly", 93, model::layout),
    ("lens", 118, model::lens),
    ("lm", 195, model::lens_springs),
    ("ti", 95, model::ink),
    ("tr", 76, model::tint),
    ("sd m", 117, model::margins),
    ("sd u", 149, model::limits),
    ("sd p", 42, model::path),
    ("s", 111, model::scene),
    ("g", 112, builder::glass),
    ("p", 7, builder::path_glass),
    ("cs", 49, scenes::controls),
    ("tl", 90, scenes::tab_lens),
    ("ln", 55, controls::lens),
    ("tb", 28, controls::tabs),
    ("sg", 40, controls::segmented),
];

const NAN_OF_ANY_SIGN: [&str; 3] = ["o c", "s", "cs"];

struct Tokens<'a>(SplitWhitespace<'a>);

impl<'a> Tokens<'a> {
    fn word(&mut self) -> &'a str {
        self.0.next().expect("a token")
    }

    fn next_word(&mut self) -> Option<&'a str> {
        self.0.next()
    }

    fn optional(&mut self) -> Option<&'a str> {
        Some(self.word()).filter(|word| *word != "-")
    }

    fn double(&mut self) -> f64 {
        double(self.word())
    }

    fn doubles(&mut self, count: usize) -> Vec<f64> {
        (0..count).map(|_| self.double()).collect()
    }

    fn optional_double(&mut self) -> Option<f64> {
        self.optional().map(double)
    }

    fn int(&mut self) -> i64 {
        self.word().parse().expect("an integer")
    }

    fn optional_int(&mut self) -> Option<i64> {
        self.optional()
            .map(|word| word.parse().expect("an integer"))
    }

    fn flag(&mut self) -> bool {
        self.word() == "1"
    }
}

fn double(word: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(word, 16).expect("hex bits"))
}

fn single(word: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(word, 16).expect("hex bits"))
}

fn d(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn ds(values: &[f64]) -> String {
    joined(values.iter().map(|value| d(*value)), " ")
}

fn floats(values: &[f32]) -> String {
    joined(
        values
            .iter()
            .map(|value| format!("{:08x}", value.to_bits())),
        " ",
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn shown<T>(value: Option<T>, text: impl FnOnce(T) -> String) -> String {
    value.map_or_else(|| "-".into(), text)
}

fn joined(words: impl Iterator<Item = String>, between: &str) -> String {
    words.collect::<Vec<_>>().join(between)
}

fn recording() -> String {
    let file = include_bytes!("swift.zst");
    let payload = file.strip_prefix(COMMIT).expect("the Swift commit");
    let payload = payload.strip_prefix(SEEDS).expect("the seeds");
    let (size, compressed) = payload.split_at(4);
    let size = u32::from_le_bytes(size.try_into().expect("four bytes")) as usize;
    assert!(size <= 8 * 1024 * 1024);
    String::from_utf8(decode_zstandard(compressed, size).expect("the recording")).expect("text")
}

fn is_nan(word: &str) -> bool {
    match word.len() {
        8 => u32::from_str_radix(word, 16).is_ok_and(|bits| f32::from_bits(bits).is_nan()),
        16 => u64::from_str_radix(word, 16).is_ok_and(|bits| f64::from_bits(bits).is_nan()),
        _ => false,
    }
}

fn first_difference(rust: &str, swift: &str, any_nan: bool) -> Option<String> {
    let (mut rust, mut swift) = (rust.split(' '), swift.split(' '));
    for place in 0.. {
        match (rust.next(), swift.next()) {
            (None, None) => return None,
            (Some(rust), Some(swift))
                if rust == swift || any_nan && is_nan(rust) && is_nan(swift) => {}
            (rust, swift) => return Some(format!("word {place}: {rust:?}, Swift {swift:?}")),
        }
    }
    None
}

#[test]
fn every_answer_is_the_one_that_swift_gave() {
    let recording = recording();
    let mut lines = recording.lines();
    for (kind, count, answer) in KINDS {
        for number in 0..count {
            let line = lines.next().expect("a recorded line");
            let (question, swift) = line.split_once('\t').expect("a question and its answer");
            let words = question.strip_prefix(kind).expect("the next kind");
            let any_nan = NAN_OF_ANY_SIGN.contains(&kind) && question.split(' ').any(is_nan);
            let rust = answer(&mut Tokens(words.split_whitespace()));
            if let Some(difference) = first_difference(&rust, swift, any_nan) {
                panic!("{kind} {number}, {difference}\n{question}");
            }
        }
    }
    assert_eq!(lines.next(), None);
}
