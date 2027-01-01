#![cfg(any(all(target_os = "linux", target_arch = "x86_64"), all(target_vendor = "apple", target_arch = "aarch64")))]
#![forbid(unsafe_code)]

mod cases;
mod drawing;
#[cfg(target_os = "linux")]
mod flight;
#[cfg(target_os = "linux")]
mod pixels;
mod support;
#[cfg(target_os = "linux")]
mod transition;

use support::{Random, Record};

fn read(file: &[u8]) -> String {
    let (packed, end) = file.split_at(file.len() - 8);
    let (checksum, length) = end.split_at(4);
    let packed = packed.strip_prefix(&[31, 139, 8, 0, 0, 0, 0, 0, 0, 255]).expect("a gzip file without a name");
    let bytes = loom_wire_bytes::inflate_raw(packed, u32::from_le_bytes(length.try_into().unwrap()) as usize);
    let bytes = bytes.expect("the whole recording");
    assert_eq!(loom_wire_bytes::crc32(&bytes).to_le_bytes(), checksum);
    String::from_utf8(bytes).unwrap()
}

fn movement(part: &str, number: u64) -> String {
    let (mut random, mut record) = (Random::new(number), Record::new());
    cases::part(part)(&mut random, &mut record);
    let Record { hash, values, frames, rests, restless, endless, shortened } = record;
    format!("{number} {} {frames} {values} {rests} {restless} {endless} {shortened} {hash:x}", random.level)
}

#[test]
fn drawn_swipes_are_the_same_as_in_swift() {
    let recorded = read(include_bytes!("drawing.txt.gz"));
    assert_eq!(recorded.lines().count(), 14_894);
    assert!(drawing::swipes().iter().eq(recorded.lines()));
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{flight, movement, pixels, read, support::digest, transition};

    const REVISION: &str =
        "swift 9821549fe3e049309e1ea16ecc552427d45d9340 radial bafc8765e105830cbe12506c0305a81c8ddf7950";

    fn recorded(part: &str) -> Vec<String> {
        let text = read(include_bytes!("linux.txt.gz"));
        assert!(text.starts_with(REVISION));
        let rows = text.lines().skip_while(|line| *line != part).skip(1);
        rows.take_while(|line| !line.starts_with(char::is_alphabetic)).map(String::from).collect()
    }

    fn check_movements(part: &str) {
        let rows = recorded(part);
        assert_eq!(rows.len(), 1000);
        for (number, swift) in rows.iter().enumerate() {
            assert_eq!(movement(part, number as u64), *swift, "{part}");
        }
    }

    fn check_wheel_ticks(part: &str) {
        let rows = recorded(part);
        assert_eq!(rows.len(), 1000);
        for (number, row) in rows.iter().enumerate() {
            let (swift, long_ticks_at_an_edge) = row.rsplit_once(' ').unwrap();
            let is_same = movement(part, number as u64) == swift;
            assert_eq!(is_same, long_ticks_at_an_edge == "0", "{part}: movement {number}");
        }
    }

    fn check_answers<T>(part: &str, cases: Vec<T>, answer: impl Fn(T) -> String) {
        let rows = recorded(part);
        assert_eq!(cases.len(), rows.len());
        for (number, (case, swift)) in cases.into_iter().zip(rows).enumerate() {
            assert_eq!(answer(case), swift, "{part}: case {number}");
        }
    }

    #[test]
    fn swipes_are_the_same_as_in_swift() {
        check_movements("swipe");
    }

    #[test]
    fn momentum_is_the_same_as_in_swift() {
        check_movements("momentum");
    }

    #[test]
    fn a_rubber_band_differs_from_swift_only_after_a_long_wheel_tick_at_an_edge() {
        check_wheel_ticks("band");
    }

    #[test]
    fn a_gesture_differs_from_swift_only_after_a_long_wheel_tick_at_an_edge() {
        check_wheel_ticks("gesture");
    }

    #[test]
    fn glides_are_the_same_as_in_swift() {
        check_movements("glide");
    }

    #[test]
    fn keyframes_are_the_same_as_in_swift() {
        check_movements("keyframes");
    }

    #[test]
    fn radial_progress_differs_from_swift_only_when_a_glyph_fade_reverses() {
        let rows = recorded("radial");
        assert_eq!(rows.len(), 1000);
        let mut reversals = include_str!("radial-reversals.txt").lines().peekable();
        for (number, swift) in rows.iter().enumerate() {
            let actual = movement("radial", number as u64);
            let reversal = reversals.next_if(|row| row.starts_with(&format!("{number} ")));
            assert_eq!(actual == *swift, reversal.is_none(), "radial: movement {number}");
            if let Some(expected) = reversal {
                assert_eq!(actual, expected, "radial: movement {number}");
            }
        }
        assert_eq!(reversals.next(), None);
    }

    #[test]
    fn linear_progress_is_the_same_as_in_swift() {
        check_movements("linear");
    }

    #[test]
    fn presses_are_the_same_as_in_swift() {
        check_movements("press");
    }

    #[test]
    fn fire_timers_are_the_same_as_in_swift() {
        check_movements("fire");
    }

    #[test]
    fn pixel_steps_are_the_same_as_in_swift() {
        check_answers("pixels", pixels::cases(), pixels::steps);
    }

    #[test]
    fn interrupted_transitions_are_the_same_as_in_swift() {
        check_answers("transition", transition::cases(), |text| transition::poses(&text));
    }

    #[test]
    fn flights_pages_and_geometry_are_the_same_as_in_swift() {
        check_answers("flight", flight::cases(), |row| digest(&flight::answer(row)));
    }
}

#[cfg(target_vendor = "apple")]
mod macos {
    use super::{movement, read};

    fn check(part: &str, file: &[u8]) {
        let recorded = read(file);
        assert_eq!(recorded.lines().count(), 20_000);
        for (number, swift) in recorded.lines().enumerate() {
            assert_eq!(movement(part, number as u64), swift, "{part}");
        }
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "the recorded Swift was optimized")]
    fn swipes_are_the_same_as_in_swift() {
        check("swipe", include_bytes!("macos/swipe.txt.gz"));
    }

    #[test]
    fn momentum_is_the_same_as_in_swift() {
        check("momentum", include_bytes!("macos/momentum.txt.gz"));
    }

    #[test]
    fn glides_are_the_same_as_in_swift() {
        check("glide", include_bytes!("macos/glide.txt.gz"));
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "the recorded Swift was optimized")]
    fn linear_progress_is_the_same_as_in_swift() {
        check("linear", include_bytes!("macos/linear.txt.gz"));
    }
}
