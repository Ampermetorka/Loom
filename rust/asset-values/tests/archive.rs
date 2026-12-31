#![forbid(unsafe_code)]

use loom_asset_values::archive;
use loom_wire_bytes::{adler32, crc32, decode_base64};

const DEFLATED: &str = "UEsDBBQAAAAIAAAAIlA5wx6vDgAAAAwAAAALAAAAcGx1Z2luLmpzb26rVkrLL8pNLFGyMqwFAFBLAwQUAAAACAAAACJQ6Pbr6w8AAAANAAAAEwAAAGRvY3VtZW50cy9tYWluLmxvb20LSa0o0VDySM3JyVfSBABQSwECFAMUAAAACAAAACJQOcMerw4AAAAMAAAACwAAAAAAAAAAAAAAgAEAAAAAcGx1Z2luLmpzb25QSwECFAMUAAAACAAAACJQ6Pbr6w8AAAANAAAAEwAAAAAAAAAAAAAAgAE3AAAAZG9jdW1lbnRzL21haW4ubG9vbVBLBQYAAAAAAgACAHoAAAB3AAAAAAA=";
const STREAMED: &str = "UEsDBBQACAAIAAAAIQAAAAAAAAAAAAAAAAALAAAAcGx1Z2luLmpzb26rVkrLL8pNLFGyMqwFAFBLBwg5wx6vDgAAAAwAAABQSwMEFAAIAAAAAAAhAAAAAAAAAAAAAAAAAAgAAABhc3NldHMvYVBLBwhQSwcIaqwc1wQAAAAEAAAAUEsDBBQACAAAAAAAIQAAAAAAAAAAAAAAAAAIAAAAYXNzZXRzL2JQSwcIAAAAAAAAAAAAAAAAUEsBAhQDFAAIAAgAAAAhADnDHq8OAAAADAAAAAsAAAAAAAAAAAAAAIABAAAAAHBsdWdpbi5qc29uUEsBAhQDFAAIAAAAAAAhAGqsHNcEAAAABAAAAAgAAAAAAAAAAAAAAIABRwAAAGFzc2V0cy9hUEsBAhQDFAAIAAAAAAAhAAAAAAAAAAAAAAAAAAgAAAAAAAAAAAAAAIABgQAAAGFzc2V0cy9iUEsFBgAAAAADAAMApQAAALcAAAAAAA==";
const LINES: &str = "pdW7DcJQDEbhnik8AcI27xmyRIALBJKY5Ca8pkeipEOntk736XcR0UiZcxqkrtoks60M5yTdWO2vsuvj0coxnnIZm1uWuKf+e67L90sOcZpOip9eYW+wd9jPYb+A/RL2K9ivYb+hfjBAKlApQaUGlSJUqlApQ6UOlUJUKtGoRMNbSCUalWhUolGJRiUalWhUolGJTiU6lej4LVOJTiU6lehUolOJTiX6vxI/";
const MARKER: [u8; 4] = [80, 75, 7, 8];

type File<'a> = (&'a str, &'a [u8]);

fn bytes(text: &str) -> Vec<u8> {
    decode_base64(text.as_bytes()).unwrap()
}

fn reply(files: &[File]) -> Option<Vec<u8>> {
    let mut reply = [&b"LMA1"[..], &(files.len() as u32).to_le_bytes()].concat();
    for (name, content) in files {
        reply.extend((name.len() as u16).to_le_bytes());
        reply.extend((content.len() as u32).to_le_bytes());
        reply.extend(name.bytes().chain(content.iter().copied()));
    }
    Some(reply)
}

fn streamed() -> (Vec<u8>, Option<Vec<u8>>) {
    (bytes(STREAMED), reply(&[("assets/a", &MARKER), ("assets/b", b""), ("plugin.json", br#"{"format":1}"#)]))
}

#[derive(Clone)]
struct Entry {
    name: String,
    body: Vec<u8>,
    method: u16,
    sum: u32,
    size: u32,
    flags: u16,
    disk: u16,
    mode: u16,
    extra: [Vec<u8>; 2],
    comment: Vec<u8>,
    closing: Vec<u8>,
}

impl Entry {
    fn stored(name: &str, content: &[u8]) -> Self {
        Self::deflated(name, content.to_vec(), content).with(|entry| entry.method = 0)
    }

    fn deflated(name: &str, body: Vec<u8>, content: &[u8]) -> Self {
        Self {
            name: name.into(),
            body,
            method: 8,
            sum: crc32(content),
            size: content.len() as u32,
            flags: 0,
            disk: 0,
            mode: 0x81a4,
            extra: Default::default(),
            comment: Vec::new(),
            closing: Vec::new(),
        }
    }

    fn with(mut self, change: impl FnOnce(&mut Self)) -> Self {
        change(&mut self);
        self
    }

    fn sums(&self) -> [u8; 12] {
        let words = [self.sum, self.body.len() as u32, self.size].map(u32::to_le_bytes);
        words.as_flattened().try_into().unwrap()
    }

    fn described(self, marker: &[u8]) -> Self {
        self.with(|entry| {
            entry.flags = 8;
            entry.closing = [marker, &entry.sums()].concat();
        })
    }

    fn write(&self, sums: [u8; 12], extra: &[u8]) -> Vec<u8> {
        let mut shared = [self.flags, self.method, 0, 0].map(u16::to_le_bytes).concat();
        shared.extend(sums);
        shared.extend([self.name.len() as u16, extra.len() as u16].map(u16::to_le_bytes).concat());
        shared
    }
}

fn zip(entries: &[Entry]) -> Vec<u8> {
    let (mut bodies, mut directory) = (Vec::new(), Vec::new());
    for entry in entries {
        let start = bodies.len() as u32;
        let local_sums = if entry.flags & 8 == 0 { entry.sums() } else { [0; 12] };
        bodies.extend(b"PK\x03\x04\x14\0");
        bodies.extend(entry.write(local_sums, &entry.extra[0]));
        for part in [entry.name.as_bytes(), &entry.extra[0], &entry.body, &entry.closing] {
            bodies.extend(part);
        }
        directory.extend(b"PK\x01\x02\x14\0\x14\0");
        directory.extend(entry.write(entry.sums(), &entry.extra[1]));
        directory.extend([entry.comment.len() as u16, entry.disk, 0, 0, entry.mode].map(u16::to_le_bytes).concat());
        directory.extend(start.to_le_bytes());
        for part in [entry.name.as_bytes(), &entry.extra[1], &entry.comment] {
            directory.extend(part);
        }
    }
    let count = (entries.len() as u16).to_le_bytes();
    let sizes = [directory.len() as u32, bodies.len() as u32].map(u32::to_le_bytes);
    [&bodies[..], &directory, b"PK\x05\x06\0\0\0\0", &count, &count, &sizes.concat(), &[0; 2]].concat()
}

fn one(entry: Entry) -> Option<Vec<u8>> {
    archive(&zip(&[entry]))
}

fn blocks(content: &[u8], is_final: bool) -> Vec<u8> {
    let count = content.chunks(65_535).len().max(1);
    let mut stream = Vec::new();
    for index in 0..count {
        let part = content.chunks(65_535).nth(index).unwrap_or_default();
        let size = part.len() as u16;
        stream.push(u8::from(is_final && index + 1 == count));
        stream.extend([size, !size].map(u16::to_le_bytes).concat());
        stream.extend(part);
    }
    stream
}

fn lines() -> Vec<u8> {
    let line = |i| format!("Loom asset line {i}: the quick brown fox jumps over the lazy dog.\n");
    (0..40).map(line).collect::<String>().into_bytes()
}

#[test]
fn files_come_out_in_the_order_of_their_names() {
    let files: [File; 2] = [("documents/main.loom", br#"Text("Hello")"#), ("plugin.json", br#"{"format":1}"#)];
    assert_eq!(archive(&bytes(DEFLATED)), reply(&files));
    let entries = files.map(|(name, content)| Entry::stored(name, content));
    assert_eq!(archive(&zip(&entries)), reply(&files));
    let [first, second] = entries;
    assert_eq!(archive(&zip(&[second, first])), reply(&files));
}

#[test]
fn a_stream_that_was_written_without_seeking_is_read() {
    let (input, expected) = streamed();
    assert_eq!(archive(&input), expected);
    let mut reordered = input.clone();
    reordered[183..348].copy_from_slice(&[&input[294..348], &input[183..294]].concat());
    assert_eq!(archive(&reordered), expected);
}

#[test]
fn a_descriptor_needs_no_marker_and_may_be_absent() {
    let (input, expected) = streamed();
    let mut mixed = input.clone();
    mixed[6] = 0;
    mixed[183 + 8] = 0;
    mixed[14..26].copy_from_slice(&input[59..71]);
    mixed[240 + 42] = 55;
    mixed[294 + 42] = 109;
    mixed[348 + 16] = 159;
    for range in [167..171, 113..117, 55..71] {
        mixed.drain(range);
    }
    assert_eq!(archive(&mixed), expected);
    let mut unmarked = input;
    unmarked[240 + 42] = 67;
    unmarked[294 + 42] = 125;
    unmarked[348 + 16] = 179;
    unmarked.drain(55..59);
    assert_eq!(archive(&unmarked), expected);
}

#[test]
fn every_byte_of_a_descriptor_has_to_agree() {
    let (input, expected) = streamed();
    let flipped = |at: usize, bit: u8| {
        let mut input = input.clone();
        input[at] ^= bit;
        archive(&input)
    };
    for at in [55, 113, 167].into_iter().flat_map(|start: usize| start..start + 16) {
        assert_eq!(flipped(at, 1), None, "{at}");
    }
    for at in [6, 14, 18, 22, 71 + 6, 129 + 14, 183 + 8, 240 + 42, 294 + 42] {
        assert_eq!(flipped(at, 8), None, "{at}");
    }
    for length in 0..=24 {
        let mut input = input.clone();
        input[348 + 16] = 167 + length;
        input.splice(167..183, vec![0; length.into()]);
        assert_eq!(archive(&input), expected.clone().filter(|_| length == 12), "{length}");
    }
}

#[test]
fn matching_headers_do_not_replace_the_checks_of_the_content() {
    let (input, _) = streamed();
    let mut other_sum = input.clone();
    other_sum[113 + 4] ^= 1;
    other_sum[240 + 16] ^= 1;
    assert_eq!(archive(&other_sum), None);
    let mut other_size = input;
    other_size[55 + 12] += 1;
    other_size[183 + 24] += 1;
    assert_eq!(archive(&other_size), None);
    for (method, body) in [(0, b"abc".to_vec()), (8, blocks(b"abc", true))] {
        let entry = Entry::deflated("assets/a", body, b"abc").with(|entry| entry.method = method);
        assert_eq!(one(entry.clone()), reply(&[("assets/a", b"abc")]));
        assert_eq!(one(entry.clone().with(|entry| entry.sum ^= 1)), None);
        assert_eq!(one(entry.clone().with(|entry| entry.size += 1)), None);
        assert_eq!(one(entry.with(|entry| entry.size -= 1)), None);
    }
}

#[test]
fn a_stream_has_exactly_the_declared_input_and_output() {
    let lines = lines();
    let deflated = bytes(LINES);
    let unpack = |stream: &[u8], content: &[u8]| one(Entry::deflated("assets/a", stream.to_vec(), content));
    let whole = reply(&[("assets/a", &lines)]);
    assert_eq!(unpack(&deflated, &lines), whole);
    assert_eq!(unpack(&blocks(&lines, true), &lines), whole);
    let sum = adler32(&lines).to_be_bytes();
    for tail in [&[0][..], &[3, 0], &sum, &[&sum[..], &[0]].concat()] {
        assert_eq!(unpack(&[&deflated, tail].concat(), &lines), None);
    }
    for length in 0..deflated.len() {
        assert_eq!(unpack(&deflated[..length], &lines), None, "{length}");
    }
    let unfinished = blocks(&lines, false);
    assert_eq!(unpack(&unfinished, &lines), None);
    assert_eq!(unpack(&[&unfinished[..], &sum].concat(), &lines), None);
    let longer = [&lines[..], &[0]].concat();
    for size in [0, 1, lines.len() - 1, lines.len() + 1] {
        assert_eq!(unpack(&deflated, &longer[..size]), None, "{size}");
    }
    for stream in [vec![3, 0], blocks(b"", true)] {
        assert_eq!(unpack(&stream, b""), reply(&[("assets/a", b"")]));
        assert_eq!(unpack(&[&stream[..], &[0]].concat(), b""), None);
        assert_eq!(unpack(&stream[..stream.len() - 1], b""), None);
    }
    assert_eq!(unpack(b"", b""), None);
    let noise: Vec<_> = (0..200_000u32).map(|i| (i.wrapping_mul(0x9e37_79b9) >> 24) as u8).collect();
    let stored = blocks(&noise, true);
    assert_eq!(unpack(&stored, &noise), reply(&[("assets/a", &noise)]));
    assert_eq!(unpack(&stored[..stored.len() - 1], &noise), None);
}

#[test]
fn each_limit_admits_its_number_and_refuses_the_next() {
    let is_read = |name: &str, size: usize| {
        let content = vec![b'x'; size];
        let stored = one(Entry::stored(name, &content)).is_some();
        assert_eq!(one(Entry::deflated(name, blocks(&content, true), &content)).is_some(), stored);
        stored
    };
    for (name, most) in [("signature.json", 32 << 10), ("documents/main.loom", 128 << 10), ("assets", 128 << 10)] {
        assert_eq!([is_read(name, most), is_read(name, most + 1)], [true, false], "{name}");
    }
    assert!(is_read("assets/signature.json", (128 << 10) + 1));

    let named = |length: usize| is_read(&"n".repeat(length), 1);
    assert_eq!([0, 1, 200, 201].map(named), [false, true, true, false]);

    let files = |count: usize| {
        let entries: Vec<_> = (0..count).map(|i| Entry::stored(&format!("assets/{i}"), b"")).collect();
        archive(&zip(&entries)).is_some()
    };
    assert_eq!([0, 1, 128, 129].map(files), [false, true, true, false]);

    let zeros = |size: usize| {
        let (stream, content) = (deflated_zeros(size), vec![0; size]);
        Entry::deflated("assets/a", stream, &content)
    };
    let [whole, longer] = [16 << 20, (16 << 20) + 1].map(|size| one(zeros(size)));
    assert_eq!(whole.unwrap().len(), 8 + 6 + 8 + (16 << 20));
    assert!(longer.is_none());
    for (size, is_whole) in [(1, true), (2, false)] {
        let rest = Entry::stored("plugin.json", &vec![1; size]);
        assert_eq!(archive(&zip(&[zeros((16 << 20) - 1), rest])).is_some(), is_whole, "{size}");
    }

    let around = zip(&[Entry::stored("assets/a", b"")]).len();
    for (length, is_whole) in [(16 << 20, true), ((16 << 20) + 1, false)] {
        let content = vec![0; length - around];
        let input = zip(&[Entry::stored("assets/a", &content)]);
        assert_eq!((input.len(), archive(&input).is_some()), (length, is_whole));
    }
}

fn deflated_zeros(size: usize) -> Vec<u8> {
    let mut bits = vec![1, 1, 0];
    let zero = [0, 0, 1, 1, 0, 0, 0, 0];
    let repeat = [1, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0];
    (0..(size - 1) % 258 + 1).for_each(|_| bits.extend(zero));
    (0..(size - 1) / 258).for_each(|_| bits.extend(repeat));
    bits.extend([0; 7]);
    bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | bit)).collect()
}

#[test]
fn names_that_leave_the_package_or_repeat_are_refused() {
    let manifest = Entry::stored("plugin.json", b"{}");
    let with = |other: Entry| archive(&zip(&[manifest.clone(), other])).is_some();
    for name in ["a", "A-_.9", "assets/Z/0.b", "a..b", "a."] {
        assert!(with(Entry::stored(name, b"")), "{name}");
    }
    for name in [
        "../plugin.json",
        "documents/../../plugin.json",
        "/plugin.json",
        "./plugin.json",
        "documents//main.loom",
        "documents/",
        "..\\plugin.json",
        "documents\\main.loom",
        "C:/plugin.json",
        "documents/.hidden",
        "caf\u{e9}.json",
        "cafe\u{301}.json",
        "plugin.json\0",
        "\u{feff}plugin.json",
        "a b",
        "plugin.json",
        "Plugin.json",
        "PLUGIN.JSON",
    ] {
        assert!(!with(Entry::stored(name, b"")), "{name}");
    }
}

#[test]
fn only_plain_files_without_unknown_flags_are_read() {
    let entry = Entry::stored("assets/link", b"../../outside");
    let is_read = |change: &dyn Fn(&mut Entry)| one(entry.clone().with(change)).is_some();
    let types: Vec<_> = (0..16).filter(|kind| is_read(&|entry| entry.mode = kind << 12 | 0x1ff)).collect();
    assert_eq!(types, [0, 8]);
    let flags: Vec<_> = (0..16).filter(|bit| is_read(&|entry| entry.flags = 1 << bit)).collect();
    assert_eq!(flags, [1, 2, 11]);
    assert!(!is_read(&|entry| entry.disk = 1));
    assert!(!is_read(&|entry| entry.method = 9));
    assert!(is_read(&|entry| {
        entry.extra = [vec![1; 3], vec![2; 5]];
        entry.comment = b"PK\x05\x06".to_vec();
    }));
}

#[test]
fn nothing_lies_beside_or_between_the_files() {
    let [first, second] = ["assets/a", "assets/b"].map(|name| Entry::stored(name, b"abc"));
    let is_read = |first: &Entry| archive(&zip(&[first.clone(), second.clone()])).is_some();
    assert!(is_read(&first));
    assert!(!is_read(&first.clone().with(|entry| entry.closing = vec![0])));
    for marker in [&b""[..], &MARKER] {
        let described = first.clone().described(marker);
        assert!(is_read(&described));
        assert!(!is_read(&described.clone().with(|entry| entry.flags = 0)));
        assert!(!is_read(&described.with(|entry| entry.closing.push(0))));
    }
    let input = zip(&[first, second]);
    let end = input.len() - 22;
    let word = |at: usize| u32::from_le_bytes(input[at..at + 4].try_into().unwrap());
    let directory = word(end + 16) as usize;
    let with_byte = |at: usize, moved: &[usize]| {
        let mut input = input.clone();
        moved.iter().for_each(|&at| input[at..at + 4].copy_from_slice(&(word(at) + 1).to_le_bytes()));
        input.insert(at, 0);
        archive(&input)
    };
    let half = directory..directory + (end - directory) / 2;
    assert_eq!(with_byte(0, &[directory + 42, half.end + 42, end + 16]), None);
    assert_eq!(with_byte(directory, &[end + 16]), None);
    assert_eq!(with_byte(end, &[end + 12]), None);
    let mut twice = input.clone();
    twice.copy_within(half.clone(), half.end);
    assert_eq!(archive(&twice), None);
    twice[half.end + 46 + 7] = b'b';
    assert_eq!(archive(&twice), None);
}

#[test]
fn a_damaged_archive_is_refused_or_read_the_same() {
    let deflated = bytes(DEFLATED);
    for size in [11, 13] {
        let mut changed = deflated.clone();
        changed[22] = size;
        changed[119 + 24] = size;
        assert_eq!(archive(&changed), None);
    }
    let mut trailing = deflated.clone();
    trailing[18] = 15;
    trailing[119 + 20] = 15;
    trailing[119 + 46 + 11 + 42] = 56;
    trailing[deflated.len() - 6] = 120;
    trailing.insert(55, 0);
    assert_eq!(archive(&trailing), None);
    for input in [deflated, bytes(STREAMED)] {
        let expected = archive(&input);
        assert!(expected.is_some());
        for length in 0..input.len() {
            assert_eq!(archive(&input[..length]), None, "{length}");
        }
        assert_eq!(archive(&[&input[..], &[0]].concat()), None);
        for (at, change) in (0..input.len()).flat_map(|at| (1..=255).map(move |change| (at, change))) {
            let mut changed = input.clone();
            changed[at] ^= change;
            let reply = archive(&changed);
            assert!(reply.is_none() || reply == expected, "{at} {change}");
        }
    }
}

#[test]
fn every_byte_of_a_header_agrees_or_is_never_read() {
    let input = zip(&[Entry::stored("assets/a", b"abc")]);
    let central = 30 + 8 + 3;
    let unread = [4..6, 10..14, central + 4..central + 8, central + 12..central + 16, central + 36..central + 41];
    for at in 0..input.len() {
        let accepted = (1..=255).filter_map(|change| {
            let mut changed = input.clone();
            changed[at] ^= change;
            archive(&changed)
        });
        let expected = match at {
            _ if unread.iter().any(|fields| fields.contains(&at)) => 255,
            _ if at == central + 41 => 31,
            _ => 0,
        };
        assert_eq!(accepted.count(), expected, "{at}");
    }
}
