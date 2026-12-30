use loom_wire_bytes::{crc32, inflate_zlib};
use std::fmt::Display;

pub struct Swift {
    answers: Vec<u8>,
    place: usize,
}

impl Swift {
    pub fn new(recording: &[u8], source: &str) -> Self {
        let rest = recording.strip_prefix(source.as_bytes());
        let (size, packed) = rest.expect("the commit").split_first_chunk::<4>().unwrap();
        let size = u32::from_le_bytes(*size) as usize;
        assert!(size <= 4 << 20, "{size} bytes");
        let answers = inflate_zlib(packed, size).expect("a recording");
        Self { answers, place: 0 }
    }

    pub fn take(&mut self, count: usize) -> &[u8] {
        self.place += count;
        &self.answers[self.place - count..self.place]
    }

    pub fn word(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().expect("a word"))
    }

    pub fn check(&mut self, name: impl Display, rust: &[u8]) {
        let size = self.word();
        if size == u32::MAX {
            assert_eq!(crc32(rust), self.word(), "{name}: checksum");
            return;
        }
        let swift = self.take(size as usize);
        assert_eq!(rust.len(), swift.len(), "{name}: bytes");
        if let Some(i) = rust.iter().zip(swift).position(|(a, b)| a != b) {
            let near = i / 4 * 4..rust.len().min(i / 4 * 4 + 4);
            let (rust, swift) = (&rust[near.clone()], &swift[near]);
            panic!("{name}: byte {i}, Rust {rust:?}, Swift {swift:?}");
        }
    }

    pub fn finish(self) {
        assert_eq!(self.place, self.answers.len(), "answers left over");
    }
}
