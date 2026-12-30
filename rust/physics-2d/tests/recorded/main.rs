#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use loom_physics_2d::Kernels;

mod foundations;
mod pair;
#[path = "../../examples/support/replay.rs"]
mod replay;
#[path = "../../examples/support/script.rs"]
mod script;
mod workers;

const SWIFT: &[u8] = b"b168d0640ea3fc96a0dcb858f8fdf5fd0e38b063\n";
const WORKERS: usize = 14;

fn recording(bytes: &[u8]) -> Vec<u32> {
    let (size, compressed) = bytes.strip_prefix(SWIFT).expect("Swift commit").split_at(4);
    let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
    assert!(size <= 1 << 22);
    let data = loom_wire_bytes::inflate_zlib(compressed, size).expect("recording");
    let (words, rest) = data.as_chunks::<4>();
    assert!(data.len() == size && rest.is_empty());
    words.iter().copied().map(u32::from_le_bytes).collect()
}

fn part<'a>(words: &mut &'a [u32]) -> &'a [u32] {
    let (&size, rest) = words.split_first().expect("part size");
    let (part, rest) = rest.split_at(size as usize);
    *words = rest;
    part
}

fn hash(words: &[u32]) -> u32 {
    let hash = words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    (hash >> 32) as u32
}

fn check_worlds(kernels: Kernels, workers: u32) {
    let words = recording(include_bytes!("worlds.zlib"));
    let mut rest = words.as_slice();
    let (mut scenes, mut commands) = (0, 0);
    while !rest.is_empty() {
        let name: Vec<u8> = part(&mut rest).iter().flat_map(|word| word.to_le_bytes()).collect();
        let name = String::from_utf8(name).unwrap();
        let name = name.trim_end_matches('\0');
        let mut script = part(&mut rest).to_vec();
        script[WORKERS] = workers;
        let answers = replay::replay(&script, kernels).expect(name);
        let mut answers = answers.as_slice();
        for (command, &expected) in part(&mut rest).iter().enumerate() {
            assert_eq!(hash(part(&mut answers)), expected, "scene {name}, command {command}");
            commands += 1;
        }
        assert!(answers.is_empty(), "scene {name}");
        scenes += 1;
    }
    assert_eq!((scenes, commands), (67, 40_165));
}

#[test]
fn foundations_repeat_the_recorded_swift_answers() {
    let words = recording(include_bytes!("foundations.zlib"));
    let mut rest = words.as_slice();
    let mut counts = [0; 14];
    while let Some((&kind, tail)) = rest.split_first() {
        rest = tail;
        let answer = foundations::answer(kind, part(&mut rest));
        let (&expected, tail) = rest.split_first().unwrap();
        rest = tail;
        let count = &mut counts[kind as usize];
        assert_eq!(hash(&answer), expected, "kind {kind}, record {count}");
        *count += 1;
    }
    assert_eq!(counts, [0, 400, 440, 120, 993, 675, 0, 0, 0, 0, 10, 6, 6, 80]);
}

#[test]
fn worlds_repeat_the_recorded_swift_answers() {
    check_worlds(Kernels::default(), 1);
}

#[test]
fn worlds_on_the_bridge_kernels_repeat_the_recorded_swift_answers() {
    check_worlds(loom_bridge::physics_2d_kernels(), 1);
}

#[test]
fn worlds_on_four_workers_repeat_the_recorded_swift_answers() {
    check_worlds(loom_bridge::physics_2d_kernels(), 4);
}
