use loom_editor_blocks::{
    ButtonAlignment,
    button_row::{ButtonRow, Fit, Style, nearest_index},
};
use loom_runtime::model::Frame;
use std::fmt::Write;

fn answer(line: &str) -> String {
    let mut words = line.split_ascii_whitespace();
    let mut next = || words.next().expect("a word");
    let number = |word: &str| f64::from_bits(u64::from_str_radix(word, 16).expect("bits"));
    let whole = |word: &str| word.parse::<usize>().expect("a count");
    if next() == "n" {
        let count = whole(next());
        let (x, y) = (number(next()), number(next()));
        let frames: Vec<Frame> = (0..count)
            .map(|_| Frame { x: number(next()), y: number(next()), width: number(next()), height: number(next()) })
            .collect();
        let best = nearest_index(x, y, &frames).map_or(-1, |index| index as i64);
        return best.to_string();
    }
    let count = whole(next());
    let alignment = [ButtonAlignment::Justify, ButtonAlignment::Left, ButtonAlignment::Center, ButtonAlignment::Right]
        [whole(next())];
    let is_rtl = whole(next()) == 1;
    let limit = whole(next());
    let width = number(next());
    let row = ButtonRow {
        height: number(next()),
        spacing: number(next()),
        limit,
        padding: number(next()),
        minimum_padding: number(next()),
    };
    let buttons: Vec<(bool, f64, f64)> =
        (0..count).map(|_| (whole(next()) == 1, number(next()), number(next()))).collect();
    let packed = row.pack(
        count,
        alignment,
        width,
        is_rtl,
        |index| Style { is_link: buttons[index].0, badge_reserve: buttons[index].1 },
        |index, available, inset| {
            let wanted = buttons[index].2 + 2.0 * inset;
            Fit {
                attachment: (index, available.to_bits(), inset.to_bits()),
                width: if available < wanted { available } else { wanted },
                truncated: wanted > available,
            }
        },
    );
    let bits = |value: f64| if value.is_nan() { "nan".to_string() } else { format!("{:x}", value.to_bits()) };
    let mut output = bits(packed.total_height);
    for (index, available, inset) in packed.attachments {
        write!(output, " {index}:{}:{}", bits(f64::from_bits(available)), bits(f64::from_bits(inset)))
            .expect("written");
    }
    for frame in packed.frames {
        for value in [frame.x, frame.y, frame.width, frame.height] {
            write!(output, " {}", bits(value)).expect("written");
        }
    }
    output
}

#[test]
fn answers_as_swift_recorded_them() {
    let mut count = 0;
    for line in include_str!("button_row.txt").lines() {
        let (case, expected) = line.split_once('\t').expect("a case and its answer");
        assert_eq!(answer(case), expected, "{case}");
        count += 1;
    }
    assert_eq!(count, 400);
}

#[test]
fn the_wrap_test_and_the_next_origin_round_separately() {
    let row = ButtonRow { height: 32.0, spacing: 0.1, limit: 4, padding: 7.0, minimum_padding: 6.0 };
    let packed = row.pack(
        4,
        ButtonAlignment::Left,
        73.8,
        false,
        |_| Style { is_link: false, badge_reserve: 0.0 },
        |i, _, _| Fit { attachment: i, width: [12.4, 61.2, 0.0, 12.4][i], truncated: false },
    );
    assert_eq!(packed.frames[2].x, 73.80000000000001);
    assert_eq!(packed.frames[2].y, 0.0);
    assert_eq!(packed.frames[3].x, 0.0);
    assert_eq!(packed.frames[3].y, 32.1);
}

#[test]
fn measuring_again_and_reversing_a_row_keep_the_attachment_order() {
    let row = ButtonRow { height: 32.0, spacing: 6.0, limit: 3, padding: 7.0, minimum_padding: 6.0 };
    let mut measured = Vec::new();
    let packed = row.pack(
        4,
        ButtonAlignment::Right,
        200.0,
        true,
        |i| Style { is_link: i == 1, badge_reserve: 0.0 },
        |i, _, inset| {
            measured.push((i, inset));
            Fit { attachment: i, width: [20.0, 30.0, 50.0, 20.0][i], truncated: i < 2 }
        },
    );
    assert_eq!(measured, [(0, 7.0), (0, 6.0), (1, 0.0), (2, 7.0), (3, 7.0)]);
    assert_eq!(packed.attachments, [0, 1, 2, 3]);
    assert_eq!(packed.frames.iter().map(|f| f.x).collect::<Vec<_>>(), [92.0, 56.0, 0.0, 0.0]);
    assert_eq!(packed.frames[3].y, 38.0);
    assert_eq!(packed.total_height, 70.0);
}

#[test]
fn the_next_row_can_win_at_a_shared_edge() {
    let frame = |y| Frame { x: 2.0, y, width: 20.0, height: 12.0 };
    assert_eq!(nearest_index(5.0, 12.0, &[frame(0.0), frame(12.0)]), Some(1));
    assert_eq!(nearest_index(5.0, 15.0, &[frame(0.0), frame(18.0)]), Some(0));
    assert_eq!(nearest_index(5.0, 9.0, &[frame(0.0), frame(8.0)]), Some(0));
    assert_eq!(nearest_index(5.0, 0.0, &[]), None);
}
