use super::*;

const MONO: &str = ".font(size: 30, design: .monospaced)";
const PENDING: &str = ".roll(pending: true, at: 0)";

fn stage_at(body: &str, now: f64) -> Shown {
    Shown::open_at(&format!("VStack(alignment: .leading) {{ {body} }}.padding(20).background(\"#ffffff\").color(\"#000000\")"), [320., 160.], 1., now)
}

fn stage(body: &str) -> Shown {
    stage_at(body, 0.)
}

fn text(value: &str, roll: &str, times: &[f64]) -> Shot {
    stage_at(&format!("Text(\"{value}\"){MONO}{roll}"), times[0]).shots(times)
}

fn plain(value: &str) -> Shot {
    text(value, "", &[0.])
}

#[test]
fn digits_wait_at_zero_roll_and_end_as_the_text() {
    let sum = |roll: &str, times: &[f64]| text("$1,234.56", roll, times);
    let (zeros, end) = (plain("$0,000.00"), plain("$1,234.56"));
    let roll = ".roll(at: 10, delay: 0.5, duration: 1)";
    assert_ne!(zeros, end);
    assert_eq!(sum(PENDING, &[9.]), zeros);
    assert_eq!(sum(roll, &[10.4]), zeros);
    let middle = sum(roll, &[9., 10.4, 10.7, 10.8]);
    assert_ne!(middle, zeros);
    assert_ne!(middle, end);
    assert_eq!(sum(roll, &[10.8]), middle);
    assert_eq!(sum(roll, &[9., 10.8, 11.5]), end);
    for done in [roll, ".roll(at: 0)", &format!("{roll}.speed(0)")] {
        assert_eq!(sum(done, &[12.]), end, "{done}");
    }
}

#[test]
fn turns_and_curve_set_which_digits_show() {
    let half = |value: &str, turns: u32, curve: &str| text(value, &format!(".roll(at: 10, duration: 1, turns: {turns}, curve: \"{curve}\")"), &[10.5]);
    for (value, turns, shown) in [("8", 2, "4"), ("26", 0, "13"), ("26", 1, "18"), ("26", 2, "13")] {
        assert_eq!(half(value, turns, "linear"), plain(shown), "{value} {turns}");
    }
    assert_ne!(half("8", 2, "easeIn"), plain("4"));
}

#[test]
fn texts_that_do_not_fit_one_line_or_have_many_digits_stay_plain() {
    let (many, most) = ("7".repeat(33), "7".repeat(32));
    for (value, modifiers) in [("12\\n34", ""), ("12345678901234567890", ".lineLimit(1).frame(width: 90)"), (&many, ".font(size: 8)"), ("no digits", "")] {
        let plain = format!("Text(\"{value}\"){modifiers}");
        assert_eq!(stage(&format!("{plain}{PENDING}")).shot(), stage(&plain).shot(), "{value}");
    }
    let longest = format!("Text(\"{most}\").font(size: 8)");
    assert_ne!(stage(&format!("{longest}{PENDING}")).shot(), stage(&longest).shot());
}

#[test]
fn digits_stand_where_they_end_in_right_to_left_text() {
    for (value, zeros) in [("57 הודעות", "00 הודעות"), ("הודעות 57", "הודעות 00")] {
        assert_eq!(text(value, PENDING, &[0.]), plain(zeros), "{value}");
    }
}
