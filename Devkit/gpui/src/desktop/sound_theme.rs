use super::{
    audio::lock,
    files::opened,
    sound_player::{LIMITS, wave},
};
use loom_audio_payload::{Container, decode_file};
use safer_ffi::prelude::*;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};

fn read(path: &Path) -> Option<Vec<u8>> {
    let most = LIMITS.max_file_bytes as u64;
    let size = path.metadata().ok().filter(|details| details.is_file() && (1..=most).contains(&details.len()))?.len();
    let mut file = Vec::with_capacity(size as usize + 1);
    fs::File::open(path).ok()?.take(size + 1).read_to_end(&mut file).ok()?;
    (file.len() as u64 == size).then_some(file)
}

fn themed<'a>(name: &str, data_folders: impl Iterator<Item = &'a str> + Clone) -> Option<PathBuf> {
    if name.is_empty() || name.starts_with('.') || name.contains('/') {
        return None;
    }
    let ends = std::iter::once(name.len()).chain(name.rmatch_indices('-').map(|(end, _)| end));
    for name in ends.map(|end| &name[..end]) {
        for folder in data_folders.clone() {
            for kind in ["disabled", "oga", "ogg", "wav"] {
                let file = Path::new(folder).join(format!("sounds/freedesktop/stereo/{name}.{kind}"));
                if file.exists() {
                    return (kind != "disabled").then_some(file);
                }
            }
        }
    }
    None
}

#[ffi_export]
pub fn loom_sound_open(name: char_p::Ref<'_>, data_folders: char_p::Ref<'_>) -> usize {
    let name = match name.to_str() {
        "Glass" => "complete",
        name => name,
    };
    opened(themed(name, data_folders.to_str().split('\n')).and_then(|file| read(&file)).unwrap_or_default())
}

fn server_plays(file: &[u8]) -> bool {
    let whole = file.len() >= 36 && file[12..16] == *b"fmt " && file[20..22] == [1, 0] && matches!(file[34..36], [8 | 16, 0]);
    whole && Container::sniff(file) == Some(Container::Wav) || file.starts_with(b"OggS") && file.get(28..35) == Some(b"\x01vorbis")
}

fn whole_number(sample: f32) -> [u8; 2] {
    ((sample.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes()
}

fn converted(path: &str, folder: &Path) -> Option<String> {
    static WRITING: Mutex<()> = Mutex::new(());
    let file = read(Path::new(path.trim_end_matches('/')))?;
    if server_plays(&file) {
        return Some(path.into());
    }
    let hash = file.iter().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
    let copy = folder.join(format!("{hash:x}.wav"));
    let _writing = lock(&WRITING);
    if !copy.exists() {
        let sound = decode_file(&file, LIMITS).ok()?;
        let part = folder.join(format!(".{hash:x}.{}", std::process::id()));
        fs::create_dir_all(folder).ok()?;
        if fs::write(&part, wave(&sound, 1, whole_number)).and_then(|()| fs::rename(&part, &copy)).is_err() {
            let _ = fs::remove_file(&part);
            return None;
        }
    }
    copy.into_os_string().into_string().ok()
}

pub(super) fn notification_file(path: &str, application: &str) -> Option<String> {
    let cache = env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let folder = cache.or_else(|| Some(env::home_dir()?.join(".cache")))?;
    converted(path, &folder.join(application).join("notification-tones"))
}

pub(super) fn play_notification_sound(sound: &str, default_name: &str) {
    let bytes = if super::notifications::is_file(sound) {
        read(Path::new(sound))
    } else {
        let mut folders = Vec::new();
        if let Some(user) = env::var("XDG_DATA_HOME").ok().filter(|path| path.starts_with('/')) {
            folders.push(user);
        } else if let Some(home) = env::home_dir() {
            folders.push(home.join(".local/share").to_string_lossy().into_owned());
        }
        let shared: Vec<String> = env::var("XDG_DATA_DIRS")
            .unwrap_or_default()
            .split(':')
            .filter(|path| path.starts_with('/'))
            .map(str::to_owned)
            .collect();
        if shared.is_empty() {
            folders.push("/usr/local/share".into());
            folders.push("/usr/share".into());
        } else {
            folders.extend(shared);
        }
        themed(default_name, folders.iter().map(String::as_str)).and_then(|file| read(&file))
    };
    if let Some(bytes) = bytes {
        super::sound_player::play_once(&bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use loom_audio_payload::{Limits, Payload, decode_wave};
    use std::os::unix::fs::symlink;

    fn pcm(format: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF".to_vec();
        file.extend((data.len() as u32 + 36).to_le_bytes());
        file.extend_from_slice(b"WAVEfmt \x10\0\0\0");
        file.extend(format.to_le_bytes());
        file.extend_from_slice(&[1, 0]);
        file.extend(8000_u32.to_le_bytes());
        file.extend((8000 * u32::from(bits / 8)).to_le_bytes());
        file.extend((bits / 8).to_le_bytes());
        file.extend(bits.to_le_bytes());
        file.extend_from_slice(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend_from_slice(data);
        file
    }

    #[test]
    fn a_name_comes_from_the_first_folder_and_loses_its_end_until_it_is_found() {
        let root = TestFolder::new();
        for file in ["user/complete.oga", "user/camera.disabled", "system/complete.oga", "system/bell.wav", "system/message-new.ogg", "system/camera.oga", "system/two.oga", "system/two.wav"] {
            let (theme, name) = file.split_once('/').unwrap();
            root.write(&format!("{theme}/sounds/freedesktop/stereo/{name}"), file);
        }
        root.write("outside.oga", "outside.oga");
        symlink("nowhere", root.path("user/sounds/freedesktop/stereo/bell.oga")).unwrap();
        fs::create_dir(root.path("user/sounds/freedesktop/stereo/folder.oga")).unwrap();
        let folders = [root.path("user"), root.path("system")];
        let found = |name: &str| themed(name, folders.iter().map(String::as_str)).map(|file| fs::read_to_string(file).unwrap_or_default());
        for (name, file) in [
            ("complete", "user/complete.oga"), ("complete-now", "user/complete.oga"), ("bell", "system/bell.wav"),
            ("message-new-instant", "system/message-new.ogg"), ("two", "system/two.oga"), ("two--three-", "system/two.oga"),
        ] {
            assert_eq!(found(name).as_deref(), Some(file), "{name}");
        }
        for name in ["", "missing", "missing-too", "camera", "camera-shutter", "message", "COMPLETE", ".", "..", ".hidden", "../system/bell", "../../../../outside", "/bell", "bell/", "bell.wav"] {
            assert_eq!(found(name), None, "{name}");
        }
        let text = |text: &str| std::ffi::CString::new(text).unwrap();
        let open = |name: &str| loom_sound_open(text(name).as_c_str().into(), text(&folders.join("\n")).as_c_str().into());
        assert_eq!(["complete", "Glass", "bell", "folder", "camera", "missing"].map(open), [17, 17, 15, 0, 0, 0]);
    }

    #[test]
    fn only_a_file_of_an_allowed_size_is_read() {
        let root = TestFolder::new();
        root.write("folder/tone", "tone");
        for (target, link) in [("folder/tone", "link"), ("link", "second"), ("nowhere", "dead"), ("loop", "loop"), ("folder", "linked")] {
            symlink(target, root.path(link)).unwrap();
        }
        root.write("empty", "");
        for (name, size) in [("most", 16 << 20), ("more", (16 << 20) + 1)] {
            fs::File::create(root.path(name)).unwrap().set_len(size).unwrap();
        }
        let size = |name: &str| read(Path::new(&root.path(name))).map(|file| file.len());
        for name in ["folder/tone", "link", "second", "folder/../link", "linked/tone"] {
            assert_eq!(size(name), Some(4), "{name}");
        }
        assert_eq!(size("most"), Some(16 << 20));
        for name in ["", "folder", "linked", "dead", "loop", "empty", "more", "missing", "missing/../link"] {
            assert_eq!(size(name), None, "{name}");
        }
        assert!(read(Path::new("")).is_none() && read(Path::new("/dev/null")).is_none());
    }

    #[test]
    fn a_server_gets_a_file_that_it_can_play() {
        let root = TestFolder::new();
        fs::create_dir(root.path("")).unwrap();
        let (cache, fixture) = (PathBuf::from(root.path("cache/tones")), |name: &str| format!("../media/fixtures/tone.{name}"));
        let server_file = |path: &str| converted(path, &cache);
        for name in ["m4a", "mp3", "aac", "flac", "caf", "aiff"] {
            let file = fixture(name);
            let copy = server_file(&file).unwrap();
            let sound = decode_file(&fs::read(&file).unwrap(), Limits::PLUGIN).unwrap();
            let played = decode_wave(&fs::read(&copy).unwrap(), Limits::PLUGIN).unwrap();
            assert_eq!((played.rate, played.channels, played.frames), (sound.rate, sound.channels, sound.frames), "{name}");
            assert!(played.samples.iter().zip(&sound.samples).all(|(played, sample)| (played - sample.clamp(-1., 1.)).abs() < 0.0001), "{name}");
            assert_eq!(server_file(&copy).as_ref(), Some(&copy));
            fs::write(&copy, "kept").unwrap();
            assert_eq!(server_file(&file).as_ref(), Some(&copy));
            assert_eq!(fs::read(&copy).unwrap(), b"kept");
            fs::remove_file(copy).unwrap();
        }
        let write = |name: &str, bytes: &[u8]| {
            fs::write(root.path(name), bytes).unwrap();
            root.path(name)
        };
        let mut vorbis = b"OggS".to_vec();
        vorbis.resize(28, 0);
        vorbis.extend_from_slice(b"\x01vorbis");
        let sixteen = pcm(1, 16, &[0; 32]);
        for (name, bytes) in [("8.wav", &pcm(1, 8, &[0; 32])[..]), ("16.wav", &sixteen), ("head.wav", &sixteen[..36]), ("head.ogg", &vorbis)] {
            let file = write(name, bytes);
            assert_eq!(server_file(&file), Some(file));
        }
        for (name, bytes) in [("telephone.wav", &pcm(7, 16, &[0; 32])[..]), ("short.wav", &sixteen[..35]), ("short.ogg", &vorbis[..34]), ("noise", b"not a sound")] {
            assert_eq!(server_file(&write(name, bytes)), None, "{name}");
        }
        for file in [fixture("opus"), root.path("missing.m4a"), root.path("cache"), String::new()] {
            assert_eq!(server_file(&file), None, "{file}");
        }
        assert_eq!(server_file(&fixture("ogg")), Some(fixture("ogg")));
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
        assert_eq!(server_file(&fixture("mp3")), Some(format!("{}/81f9bf30025081cb.wav", cache.display())));
        assert!(server_file(&write("24.wav", &pcm(1, 24, &[1, 2, 3, 4, 5, 6]))).is_some());
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 2);
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_not_offered() {
        let root = TestFolder::new();
        root.write("cache", "a file");
        assert_eq!(converted("../media/fixtures/tone.mp3", Path::new(&root.path("cache"))), None);
    }

    #[test]
    fn samples_become_whole_numbers_and_nan_is_silent() {
        let samples = [f32::NAN, -f32::NAN, f32::NEG_INFINITY, -1., 0., 1., f32::INFINITY, 2., 0.5, 0.5 / 32767., -0.5 / 32767., 0.49 / 32767.];
        assert_eq!(samples.map(|sample| i16::from_le_bytes(whole_number(sample))), [0, 0, -32767, -32767, 0, 32767, 32767, 32767, 16384, 1, -1, 0]);
        let sound = Payload { rate: 8000, channels: 2, frames: 3, samples: vec![0., 1., -1., 0.5, 2., -2.] };
        let mut expected = b"RIFF\x30\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x40\x1f\0\0\0\x7d\0\0\x04\0\x10\0data\x0c\0\0\0".to_vec();
        expected.extend_from_slice(&[0, 0, 0, 0x40, 0xff, 0x7f, 0xff, 0x7f, 0x01, 0x80, 0x01, 0x80]);
        assert_eq!(wave(&sound, 1, whole_number), expected);
    }
}
