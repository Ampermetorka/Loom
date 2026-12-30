#[allow(dead_code)]
#[path = "../examples/compare/main.rs"]
mod compare;

use std::fmt::Write as _;

fn noise(seed: u64, count: usize) -> Vec<f64> {
    let mut state = seed;
    let next = |_| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 58) as f64 - 9.0
    };
    (0..count).map(next).collect()
}

fn numbers(item: &str) -> Vec<f64> {
    let count = |text: &str| text.parse::<usize>().expect("count");
    let number = |text: &str| text.parse::<f64>().expect("number");
    if let Some((first, end)) = item.split_once("..") {
        return (count(first)..count(end)).map(|index| index as f64).collect();
    }
    match item.split_once('*') {
        Some((seed, times)) if seed.starts_with('~') => noise(count(&seed[1..]) as u64, count(times)),
        Some((value, times)) => vec![number(value); count(times)],
        None => vec![number(item)],
    }
}

fn whole(word: &str) -> String {
    let Some(list) = word.strip_prefix("n:") else { return word.into() };
    list.split(',').flat_map(numbers).fold(String::from("n"), |mut hex, number| {
        write!(hex, "{:016x}", number.to_bits()).expect("write");
        hex
    })
}

fn short(answer: &str) -> String {
    let mix = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    format!("{:016x}", answer.bytes().fold(0xcbf29ce484222325, mix))
}

fn is_near(rust: &str, swift: &str) -> bool {
    let bits = |word: &str| (word.len() == 16).then(|| u64::from_str_radix(word, 16).ok()).flatten();
    let same = |(rust, swift): (&str, &str)| {
        rust == swift || bits(rust).zip(bits(swift)).is_some_and(|(rust, swift)| rust.abs_diff(swift) <= 8)
    };
    rust.split(' ').count() == swift.split(' ').count() && rust.split(' ').zip(swift.split(' ')).all(same)
}

fn nan_spelling(answers: &str) -> &str {
    let Some((other, variants)) = answers.split_once(' ') else { return answers };
    let (windows, apple) = variants.split_once(' ').expect("Windows and Apple answers");
    if cfg!(windows) {
        windows
    } else if cfg!(target_vendor = "apple") {
        apple
    } else {
        other
    }
}

#[test]
fn answers_are_the_ones_that_swift_gave() {
    replay(include_str!("recorded.txt"));
}

#[test]
fn labels_tooltips_and_keys_answer_as_swift_did() {
    replay(include_str!("recorded_more.txt"));
}

fn replay(file: &str) {
    let recorded = file.lines().map(|line| line.rsplit_once(" = ").expect("answer"));
    let cases = recorded.clone().map(|(case, _)| case.split(' ').map(whole).collect::<Vec<_>>().join(" "));
    let answers = compare::answers(&cases.collect::<Vec<_>>().join("\n"));
    assert_eq!(answers.lines().count(), recorded.clone().count());
    let rounded: Vec<_> =
        include_str!("rounded.txt").lines().map(|line| line.split_once(' ').expect("answer")).collect();
    assert!(rounded.iter().all(|(key, swift)| short(swift) == *key));
    for ((case, swift), rust) in recorded.zip(answers.lines()) {
        // Windows rounds sines and cosines in the last bits differently
        if cfg!(windows) && rounded.iter().any(|(key, answer)| *key == swift && is_near(rust, answer)) {
            continue;
        }
        assert_eq!(short(rust), nan_spelling(swift), "{case}\n{rust}");
    }
}

#[test]
fn fixed_point_matches_swift_for_limits_ties_and_random_numbers() {
    let tie = 0.00048828125_f64;
    let limits = [
        0., 0.5, 1.5, 2.5, 0.05, 0.25, 0.125, 0.375, 0.0625, 0.0005, 0.05078125, 9.5, 9.95, 9.96875,
        99.995, 999.9995, tie, tie.next_down(), tie.next_up(), 1e-9, f64::from_bits(1), f64::MIN_POSITIVE,
        4_503_599_627_370_495.5, 4_503_599_627_370_496., 9_007_199_254_740_992., 1e22, f64::MAX, f64::INFINITY,
        f64::NAN,
    ];
    let mut values: Vec<_> = limits.into_iter().flat_map(|x| [x, -x]).collect();
    let mut bits = 1_u64;
    for _ in 0..4_000 {
        bits = bits.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let mixed = bits ^ (bits >> 29);
        let sign = (mixed & 1) << 63;
        let exponent = ((mixed >> 57) + 1023 - 72) << 52;
        let fraction = (mixed & 0xffff_ffff) << 20;
        values.extend([
            f64::from_bits(mixed),
            ((mixed as i64) >> 44) as f64 / 16.,
            ((mixed as i64) >> 40) as f64 / 1000.,
            f64::from_bits(sign | exponent | fraction),
        ]);
    }
    let swift = [
        "c71d496bb6606d0f", "ccd2c0c6c2c52114", "6539568a721aa8d6", "bf886ff3edd50d00",
        "2f7afed37f3b4dda", "ea63147b81720a26", "d8e507740a26bc69", "35ca9f7d52bbde42",
        "3da0bc22be17c19f", "51baf7d55510315d", "4309cc1f87db3d56",
    ];
    for (digits, expected) in swift.into_iter().enumerate() {
        let mut text = String::new();
        for &value in &values {
            let result = loom_charts::fixed(value, digits);
            if value.is_nan() {
                let spelling = if value.is_sign_positive() {
                    "nan"
                } else if value.to_bits() == (-f64::NAN).to_bits() {
                    nan_spelling("-nan -nan(ind) nan")
                } else {
                    nan_spelling("-nan -nan nan")
                };
                assert_eq!(result, spelling);
            } else {
                writeln!(text, "{result}").unwrap();
            }
        }
        assert_eq!(short(&text), expected, "{digits} decimal places");
    }
}
