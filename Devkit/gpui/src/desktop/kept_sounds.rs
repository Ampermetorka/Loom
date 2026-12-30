use std::collections::VecDeque;
#[cfg(any(target_os = "windows", test))]
use {
    super::audio::lock,
    loom_audio_payload::{Container, Limits, Payload, decode_file},
    std::sync::{Arc, Mutex},
};

pub(super) const MAX_BYTES: usize = 48_000 * 10 * size_of::<[f32; 2]>();

struct Entry<T> {
    file: Vec<u8>,
    sound: T,
    bytes: usize,
}

pub(super) struct Kept<T>(VecDeque<Entry<T>>);

impl<T: Clone> Kept<T> {
    pub(super) const fn new() -> Self {
        Self(VecDeque::new())
    }

    pub(super) fn find(&mut self, file: &[u8], suits: impl Fn(&T) -> bool) -> Option<T> {
        let place = self.0.iter().position(|kept| kept.file == file && suits(&kept.sound))?;
        self.0.make_contiguous()[place..].rotate_left(1);
        self.0.back().map(|kept| kept.sound.clone())
    }

    pub(super) fn keep(&mut self, file: Vec<u8>, sound: T, bytes: usize) {
        let bytes = file.len() + bytes;
        if bytes > MAX_BYTES {
            return;
        }
        self.0.push_back(Entry { file, sound, bytes });
        while self.0.iter().map(|kept| kept.bytes).sum::<usize>() > MAX_BYTES {
            self.0.pop_front();
        }
    }
}

#[cfg(any(target_os = "windows", test))]
#[derive(Clone)]
pub(super) struct Decoded {
    repeating: bool,
    pub(super) sound: Option<Arc<Payload>>,
}

#[cfg(any(target_os = "windows", test))]
fn limits(container: Option<Container>, repeating: bool) -> Limits {
    let (bytes, seconds) = match container {
        Some(Container::Caf) => (16 << 20, 180),
        _ if repeating => (16 << 20, 180),
        Some(Container::Wav) => (4 << 20, 10),
        _ => (512 << 10, 10),
    };
    Limits { max_file_bytes: bytes, max_seconds: seconds as f64, max_payload_bytes: seconds * 48_000 * 8 + 16, ..Limits::STANDARD }
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn known(file: &[u8], repeating: bool, kept: &Mutex<Kept<Decoded>>) -> Option<Decoded> {
    lock(kept).find(file, |sound| sound.repeating == repeating)
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn decoded(file: &[u8], repeating: bool, kept: &Mutex<Kept<Decoded>>) -> Decoded {
    known(file, repeating, kept).unwrap_or_else(|| {
        let sound = decode_file(file, limits(Container::sniff(file), repeating)).ok().map(Arc::new);
        let bytes = sound.as_ref().map_or(0, |sound| 16 + size_of_val(&sound.samples[..]));
        let sound = Decoded { repeating, sound };
        lock(kept).keep(file.to_vec(), sound.clone(), bytes);
        sound
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(kept: &Kept<u8>) -> Vec<u8> {
        kept.0.iter().map(|entry| entry.sound).collect()
    }

    #[test]
    fn the_sound_that_rested_longest_makes_room() {
        let mut kept = Kept::new();
        let mut decodes = Vec::new();
        for sound in [1, 2, 3, 1, 4, 9, 1, 3, 4, 2] {
            if kept.find(&[sound], |_| true).is_none() {
                decodes.push(sound);
                kept.keep(vec![sound], sound, if sound == 9 { MAX_BYTES } else { MAX_BYTES / 3 - 1 });
            }
        }
        assert_eq!((decodes, entries(&kept)), (vec![1, 2, 3, 4, 9, 2], vec![3, 4, 2]));
        assert!(kept.find(&[3], |_| false).is_none());
        assert_eq!(entries(&kept), [3, 4, 2]);
    }

    fn wave(seconds: u32) -> Vec<u8> {
        let length = seconds * 16_000;
        let mut file = b"RIFF".to_vec();
        file.extend((length + 36).to_le_bytes());
        file.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data");
        file.extend(length.to_le_bytes());
        file.resize(44 + length as usize, 0);
        file
    }

    fn caf(seconds: u32) -> Vec<u8> {
        let length = seconds * 8000;
        let mut file = b"caff\0\x01\0\0desc".to_vec();
        file.extend(32_u64.to_be_bytes());
        file.extend(8000_f64.to_be_bytes());
        file.extend_from_slice(b"lpcm");
        for field in [0_u32, 1, 1, 1, 8] {
            file.extend(field.to_be_bytes());
        }
        file.extend_from_slice(b"data");
        file.extend(u64::from(length + 4).to_be_bytes());
        file.resize(file.len() + 4 + length as usize, 0);
        file
    }

    fn frames(file: &[u8], repeating: bool) -> Option<i64> {
        decoded(file, repeating, &Mutex::new(Kept::new())).sound.map(|sound| sound.frames)
    }

    #[test]
    fn windows_plays_long_sounds_that_do_not_repeat() {
        assert_eq!([10, 11].map(|seconds| frames(&wave(seconds), false)), [Some(80_000), None]);
        assert_eq!([180, 181].map(|seconds| frames(&wave(seconds), true)), [Some(1_440_000), None]);
        for repeating in [false, true] {
            assert_eq!([180, 181].map(|seconds| frames(&caf(seconds), repeating)), [Some(1_440_000), None]);
        }
    }

    #[test]
    fn the_formats_of_telegram_are_decoded_for_windows() {
        for (name, plays) in [("mp3", true), ("flac", true), ("m4a", true), ("aac", true), ("caf", true), ("ogg", true), ("aiff", true), ("opus", false)] {
            let file = std::fs::read(format!("../media/fixtures/tone.{name}")).unwrap();
            assert_eq!(frames(&file, false).is_some(), plays, "{name}");
        }
        for file in [&b""[..], b"not a sound", &wave(1)[..50]] {
            assert_eq!(frames(file, false), None);
        }
    }

    #[test]
    fn a_file_is_decoded_once_for_each_way_to_play_it() {
        let kept = Mutex::new(Kept::new());
        let long = wave(11);
        for file in [&long[..], b"not a sound"] {
            assert!(known(file, false, &kept).is_none());
            assert!(decoded(file, false, &kept).sound.is_none());
            assert!(known(file, false, &kept).unwrap().sound.is_none());
        }
        assert!(known(&long, true, &kept).is_none());
        let sound = decoded(&long, true, &kept).sound.unwrap();
        assert!(Arc::ptr_eq(&sound, &decoded(&long, true, &kept).sound.unwrap()));
        assert!(decoded(&long, false, &kept).sound.is_none());
        assert_eq!(lock(&kept).0.len(), 3);
    }
}
