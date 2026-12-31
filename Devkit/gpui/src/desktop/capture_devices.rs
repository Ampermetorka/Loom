use super::{camera, files};
use safer_ffi::prelude::*;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug, PartialEq)]
struct Sound {
    card: u32,
    device: u32,
    card_id: String,
    card_name: String,
    name: String,
    plays: bool,
    records: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomSoundRates {
    length: usize,
    changed: bool,
}

fn text(file: impl AsRef<Path>) -> Option<String> {
    fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn blank(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

fn written(root: &Path) -> Option<Vec<Sound>> {
    let folder = root.join("proc/asound");
    let (listings, devices) = (text(folder.join("cards"))?, text(folder.join("pcm"))?);
    let card = |line: &str| {
        let (number, rest) = line.split_once('[')?;
        let (id, name) = rest.split_once("]: ")?;
        let name = name.split_once(" - ").map_or("", |name| blank(name.1));
        let id = Some(blank(id)).filter(|id| !id.is_empty())?;
        Some((blank(number).parse::<u32>().ok()?, (id.to_owned(), if name.is_empty() { id } else { name }.to_owned())))
    };
    let cards: BTreeMap<u32, (String, String)> = listings.lines().filter_map(card).collect();
    let sound = |line: &str| {
        let fields: Vec<&str> = line.split(": ").map(blank).collect();
        let numbers: Vec<Option<u32>> = fields[0].split('-').filter(|number| !number.is_empty()).map(|number| number.parse().ok()).collect();
        let [Some(card), Some(device)] = numbers[..] else { return None };
        let (card_id, card_name) = cards.get(&card).filter(|_| fields.len() > 3 && card < 256 && device < 256)?.clone();
        let goes = |way: &str| fields[3..].iter().any(|field| field.split(' ').find(|word| !word.is_empty()) == Some(way));
        let name = if fields[2].is_empty() { fields[1] } else { fields[2] }.to_owned();
        Some(Sound { card, device, card_id, card_name, name, plays: goes("playback"), records: goes("capture") })
    };
    Some(devices.split('\n').filter(|line| !line.is_empty()).filter_map(sound).collect())
}

fn nodes(root: &Path) -> Vec<Sound> {
    let folder = root.join("sys/class/sound");
    let entries: Vec<String> = fs::read_dir(&folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
    let card = |entry: &String| {
        let card = entry.strip_prefix("card")?.parse::<u32>().ok().filter(|card| *card < 256)?;
        let id = text(folder.join(entry).join("id")).map(|id| id.trim().to_owned()).filter(|id| !id.is_empty())?;
        Some((card, id))
    };
    let cards: BTreeMap<u32, String> = entries.iter().filter_map(card).collect();
    let sound = |entry: &String| {
        let entry = entry.strip_prefix("pcmC")?;
        let (pair, plays) = entry.strip_suffix('p').map(|pair| (pair, true)).or_else(|| entry.strip_suffix('c').map(|pair| (pair, false)))?;
        let (card, device) = pair.split_once('D').filter(|pair| !pair.1.contains('D'))?;
        let (card, device) = (card.parse::<u32>().ok()?, device.parse::<u32>().ok().filter(|device| *device < 256)?);
        let id = cards.get(&card)?;
        Some(Sound { card, device, card_id: id.clone(), card_name: id.clone(), name: format!("PCM {device}"), plays, records: !plays })
    };
    entries.iter().filter_map(sound).collect()
}

fn sounds(root: &Path, records: bool) -> Vec<(u32, String, String)> {
    let mut found: Vec<Sound> = written(root).unwrap_or_else(|| nodes(root)).into_iter().filter(|sound| if records { sound.records } else { sound.plays }).collect();
    found.sort_by_key(|sound| (sound.card, sound.device));
    let alone = |card: u32| found.iter().filter(|sound| sound.card == card).count() == 1;
    let name = |sound: &Sound| if alone(sound.card) || sound.name.is_empty() { sound.card_name.clone() } else { format!("{}, {}", sound.card_name, sound.name) };
    found.iter().map(|sound| (sound.card << 8 | sound.device, format!("hw:CARD={},DEV={}", sound.card_id, sound.device), name(sound))).collect()
}

pub(super) fn microphone(root: &Path, id: &str) -> Option<u32> {
    sounds(root, true).into_iter().find(|sound| sound.1 == id).map(|sound| sound.0)
}

fn plain(text: &str) -> String {
    text.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect()
}

fn devices(root: &Path) -> String {
    let cameras = camera::cameras(root).into_iter().map(|(id, name)| format!("camera\t{}\t{}\t\t\n", plain(&id), plain(&name)));
    let sound = |kind: &'static str, records: bool| {
        let line = move |(number, id, name): (u32, String, String)| format!("{kind}\t{}\t{}\t{}\t{}\n", plain(&id), plain(&name), number >> 8, number & 0xff);
        sounds(root, records).into_iter().map(line)
    };
    cameras.chain(sound("microphone", true)).chain(sound("output", false)).collect()
}

fn rate(file: &Path) -> Option<u32> {
    text(file)?.lines().find_map(|line| line.strip_prefix("rate: "))?.split(' ').find(|word| !word.is_empty())?.parse().ok()
}

fn rates(root: &Path, outputs: &str, known: &str) -> (String, bool) {
    let remembered = |line: &str| line.split_once('\t').map(|(stream, rate)| (stream.to_owned(), rate.parse::<u32>().ok()));
    let mut streams: BTreeMap<String, Option<u32>> = known.lines().filter_map(remembered).collect();
    let mut changed = false;
    for (card, device) in outputs.lines().filter_map(|output| output.split_once('\t')).filter_map(|(card, device)| Some((card.parse::<u32>().ok()?, device.parse::<u32>().ok()?))) {
        let place = format!("proc/asound/card{card}/pcm{device}p");
        let entries = fs::read_dir(root.join(&place)).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok());
        for stream in entries.filter(|entry| entry.starts_with("sub")).map(|entry| format!("{place}/{entry}/hw_params")) {
            let (now, before) = (rate(&root.join(&stream)), streams.get(&stream).copied().flatten());
            changed |= now.zip(before).is_some_and(|(now, before)| now != before);
            streams.insert(stream, now.or(before));
        }
    }
    let line = |(stream, rate): (String, Option<u32>)| format!("{stream}\t{}\n", rate.map(|rate| rate.to_string()).unwrap_or_default());
    (streams.into_iter().map(line).collect(), changed)
}

#[ffi_export]
pub fn loom_capture_devices() -> usize {
    files::opened(devices(Path::new("/")).into_bytes())
}

#[ffi_export]
pub fn loom_sound_rates(outputs: char_p::Ref<'_>, known: char_p::Ref<'_>) -> LoomSoundRates {
    let (streams, changed) = rates(Path::new("/"), outputs.to_str(), known.to_str());
    LoomSoundRates { length: files::opened(streams.into_bytes()), changed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use std::collections::BTreeSet;

    const CARDS: &str = " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xf7210000 irq 130\n 1 [C920           ]: USB-Audio - HD Pro Webcam C920\n                      HD Pro Webcam C920 at usb-0000:00:14.0-2, high speed\n";
    const SOUNDS: &str = "00-00: ALC269VC Analog : ALC269VC Analog : playback 1 : capture 1\n00-03: HDMI 0 : LG Monitor : playback 1\n00-07: HDMI 1 :  : playback 1\n01-00: USB Audio : USB Audio : capture 1\n";

    fn add(root: &TestFolder, cards: &str, sounds: &str) {
        root.write("proc/asound/cards", cards);
        root.write("proc/asound/pcm", sounds);
    }

    fn listed(root: &TestFolder) -> String {
        devices(Path::new(&root.path("")))
    }

    fn outputs(root: &TestFolder) -> Vec<(u32, String, String)> {
        sounds(Path::new(&root.path("")), false)
    }

    #[test]
    fn without_devices_every_list_is_empty() {
        let root = TestFolder::new();
        assert_eq!([listed(&root), devices(Path::new(&root.path("missing")))], ["", ""]);
        root.write("sys/class/video4linux/empty", "");
        assert_eq!(listed(&root), "");
    }

    #[test]
    fn microphones_and_speakers_are_listed_by_card_and_device_after_the_cameras() {
        let root = TestFolder::new();
        add(&root, CARDS, SOUNDS);
        root.write("sys/class/video4linux/video0/name", "Camera\n");
        root.write("sys/class/video4linux/video0/index", "0\n");
        let lines = [
            "camera\tsys/class\tCamera\t\t",
            "microphone\thw:CARD=PCH,DEV=0\tHDA Intel PCH\t0\t0",
            "microphone\thw:CARD=C920,DEV=0\tHD Pro Webcam C920\t1\t0",
            "output\thw:CARD=PCH,DEV=0\tHDA Intel PCH, ALC269VC Analog\t0\t0",
            "output\thw:CARD=PCH,DEV=3\tHDA Intel PCH, LG Monitor\t0\t3",
            "output\thw:CARD=PCH,DEV=7\tHDA Intel PCH, HDMI 1\t0\t7",
        ];
        assert_eq!(listed(&root), lines.map(|line| format!("{line}\n")).concat());
        assert_eq!(microphone(Path::new(&root.path("")), "hw:CARD=C920,DEV=0"), Some(1 << 8));
        assert_eq!(microphone(Path::new(&root.path("")), "hw:CARD=PCH,DEV=3"), None);
    }

    #[test]
    fn sound_nodes_are_read_only_while_the_listings_are_missing() {
        let root = TestFolder::new();
        root.write("sys/class/sound/card10/id", "USB\n");
        root.write("sys/class/sound/card2/id", "PCH\n");
        for node in ["pcmC10D0c", "pcmC2D7p", "pcmC2D0c", "pcmC2D0p", "controlC2", "pcmC1D0p", "pcmC2D256p", "pcmC2D1Dp", "pcmCD0p"] {
            root.write(&format!("sys/class/sound/{node}/uevent"), "");
        }
        let lines = [
            "microphone\thw:CARD=PCH,DEV=0\tPCH\t2\t0",
            "microphone\thw:CARD=USB,DEV=0\tUSB\t10\t0",
            "output\thw:CARD=PCH,DEV=0\tPCH, PCM 0\t2\t0",
            "output\thw:CARD=PCH,DEV=7\tPCH, PCM 7\t2\t7",
        ];
        assert_eq!(listed(&root), lines.map(|line| format!("{line}\n")).concat());
        assert_eq!(outputs(&root).iter().map(|output| output.0).collect::<Vec<_>>(), [512, 519]);
        add(&root, CARDS, SOUNDS);
        assert_eq!(outputs(&root)[0].2, "HDA Intel PCH, ALC269VC Analog");
        assert_eq!(sounds(Path::new(&root.path("")), true)[0].2, "HDA Intel PCH");
    }

    #[test]
    fn sound_devices_are_sorted_and_numbered() {
        let root = TestFolder::new();
        add(&root, " 0 [A              ]: X - First\n10 [B              ]: X - Second - Hand\n", "10-01: b : : playback 1\n00-02: a : a : playback 1\n");
        assert_eq!(outputs(&root), [(2, "hw:CARD=A,DEV=2".into(), "First".into()), (2561, "hw:CARD=B,DEV=1".into(), "Second - Hand".into())]);
    }

    #[test]
    fn broken_sound_listings_are_skipped() {
        let root = TestFolder::new();
        add(&root, "--- no soundcards ---\n", "00-00: a : a : playback 1\n");
        assert_eq!(listed(&root), "");
        let cards = " 0 [A              ]: X\n x [B              ]: X - B\n 2 [               ]: X - C\n256 [E              ]: X - E\n 3 [D";
        let sounds = "\n:\n00\n00-: a : a : playback 1\n0-1-2: a : a : playback 1\n00-999: a : a : playback 1\n256-00: e : e : playback 1\n02-00: c : c : playback 1\n03-00: d : d : playback 1\n00-00: a : a\n00-01: a : a : playback 1\n";
        add(&root, cards, sounds);
        assert_eq!(listed(&root), "output\thw:CARD=A,DEV=1\tA\t0\t1\n");
    }

    #[test]
    fn the_answer_is_the_same_until_a_device_comes_or_goes() {
        let root = TestFolder::new();
        add(&root, CARDS, SOUNDS);
        let first = listed(&root);
        assert_eq!(listed(&root), first);
        root.write("sys/class/video4linux/video0/name", "Camera\n");
        root.write("sys/class/video4linux/video0/index", "0\n");
        let second = listed(&root);
        assert_eq!(second, format!("camera\tsys/class\tCamera\t\t\n{first}"));
        assert_eq!(listed(&root), second);
        add(&root, "", "");
        assert_eq!([listed(&root), listed(&root)], ["camera\tsys/class\tCamera\t\t\n"; 2]);
        add(&root, CARDS, SOUNDS);
        assert_eq!(listed(&root), second);
    }

    #[test]
    fn only_a_rate_that_replaces_another_on_an_observed_output_is_a_change() {
        let root = TestFolder::new();
        let (selected, other) = ("proc/asound/card1/pcm3p/sub1/hw_params", "proc/asound/card1/pcm4p/sub0/hw_params");
        let (initial, next) = ("channels: 2\nrate: 48000 (48000/1)\n", "channels: 2\nrate: 44100 (44100/1)\n");
        root.write(selected, initial);
        root.write(other, initial);
        root.write("proc/asound/card1/pcm3p/info", "");
        let read = |outputs: &str, known: &str| rates(Path::new(&root.path("")), outputs, known);
        let known = read("1\t3", "");
        assert_eq!(known, (format!("{selected}\t48000\n"), false));
        root.write(other, next);
        root.write(selected, "closed\n");
        assert_eq!(read("1\t3", &known.0), known);
        root.write(selected, next);
        let changed = read("1\t3", &known.0);
        assert_eq!(changed, (format!("{selected}\t44100\n"), true));
        assert_eq!(read("1\t3", &changed.0), (changed.0.clone(), false));
        assert_eq!(read("9\t9\nx\n1", ""), (String::new(), false));
        root.write(other, "closed\n");
        let closed = read("1\t4", "");
        assert_eq!(closed, (format!("{other}\t\n"), false));
        root.write(other, initial);
        assert_eq!(read("1\t4", &closed.0), (format!("{other}\t48000\n"), false));
        std::fs::remove_dir_all(root.path("proc/asound/card1/pcm3p")).unwrap();
        assert_eq!(read("1\t3", &changed.0), (changed.0.clone(), false));
    }

    #[test]
    fn a_name_with_odd_letters_never_breaks_a_line() {
        let root = TestFolder::new();
        add(&root, " 0 [A              ]: X - Tab\there\u{7f}\u{1}\u{e9}\n", "00-00: a : a : capture 1\n");
        assert_eq!(listed(&root), "microphone\thw:CARD=A,DEV=0\tTab here  \u{e9}\t0\t0\n");
    }

    #[test]
    fn the_real_system_can_be_read() {
        let devices = devices(Path::new("/"));
        let lines: Vec<Vec<&str>> = devices.lines().map(|line| line.split('\t').collect()).collect();
        assert!(lines.iter().all(|line| line.len() == 5 && ["camera", "microphone", "output"].contains(&line[0])));
        assert_eq!(lines.iter().map(|line| (line[0], line[1])).collect::<BTreeSet<_>>().len(), lines.len());
        assert_eq!(loom_capture_devices(), devices.len());
        let mut answer = vec![0; devices.len()];
        assert_eq!(devices.is_empty() || super::super::answer::loom_file_picture_read((&mut answer[..]).into()), true);
        assert!(devices.is_empty() || answer == devices.as_bytes());
    }
}
