use super::*;

const BLUE: [u8; 3] = [0, 0, 255];
const GREEN: [u8; 3] = [0, 255, 0];

fn page(body: &str, [width, height]: [f64; 2], scale: f32) -> Shown {
    Shown::open_at(&format!("VStack(alignment: .leading) {{ {body} }}.color(\"#000000\").background(\"#ffffff\")"), [width, height], scale, 0.)
}

fn area(shot: &Shot, color: [u8; 3]) -> Option<[u32; 4]> {
    let places: Vec<_> = shot.picture.enumerate_pixels().filter(|(_, _, pixel)| pixel.0[..3] == color).map(|(x, y, _)| (x, y)).collect();
    let (left, right) = (places.iter().map(|place| place.0).min()?, places.iter().map(|place| place.0).max()?);
    let (top, bottom) = (places.iter().map(|place| place.1).min()?, places.iter().map(|place| place.1).max()?);
    Some([left, top, right + 1, bottom + 1])
}

fn emoji() -> Pictures {
    Pictures::new().bitmap("emoji:first", [20, 20], 1., |_, _| [0, 0, 255, 255]).bitmap("emoji:last", [20, 20], 1., |_, _| [0, 255, 0, 255]).bitmap("badge", [80, 60], 1., |_, _| [0, 255, 0, 255])
}

#[test]
fn a_cut_line_shows_only_the_emoji_that_is_left() {
    let pictures = emoji();
    pictures.show();
    let shown = |mode: &str| {
        let shot = page(&format!("Text {{ Span(\"🙂\").emoji(\"first\"); Span(\"a long line of words\"); Span(\"🙂\").emoji(\"last\") }}.lineLimit(1).truncation(.{mode}).frame(width: 90)"), [90., 60.], 1.).shots(&[0., 0.1]);
        [area(&shot, BLUE), area(&shot, GREEN)]
    };
    assert!(matches!(shown("tail"), [Some(_), None]));
    assert!(matches!(shown("head"), [None, Some(_)]));
    let [Some(first), Some(last)] = shown("middle") else { panic!("{:?}", shown("middle")) };
    assert!(first[2] < last[0], "{first:?} {last:?}");
}

#[test]
fn a_large_emoji_fills_the_height_of_its_line_and_a_picture_keeps_its_size() {
    let pictures = emoji();
    pictures.show();
    let large = page("Text { Span(\"a \"); Span(\"🙂\").emoji(\"first\").fontSize(30) }.font(size: 13)", [200., 80.], 1.).shots(&[0., 0.1]);
    let [_, top, _, bottom] = area(&large, BLUE).unwrap();
    assert!(bottom - top > 30, "{top} {bottom}");
    let badge = page("Text { Span(\"#\").image(\"badge\") }.font(size: 16)", [200., 80.], 1.).shots(&[0., 0.1]);
    let [left, top, right, bottom] = area(&badge, GREEN).unwrap();
    assert_eq!((right - left, bottom - top), (80, 60));
}

#[test]
fn words_after_a_custom_emoji_stand_where_they_stand_after_its_letter() {
    let width = |spans: &str| page(&format!("Text {{ {spans} }}.id(\"text\")"), [300., 100.], 1.).size_of("text")[0];
    for (letter, look) in [("🙂", ""), ("🤡", ".fontSize(24)"), ("👩‍👩‍👧", ".fontSize(9)"), ("#", ".fontWeight(.bold)"), ("🙂", ".kerning(3)")] {
        let with = |emoji: &str| width(&format!("Span(\"a\"); Span(\"{letter}\"){look}{emoji}; Span(\" b\")"));
        let plain = with("");
        for emoji in [".emoji(\"5\")", ".image(\"missing\")"] {
            assert!((with(emoji) - plain).abs() <= 1., "{letter}{look}{emoji}: {} {plain}", with(emoji));
        }
    }
}

#[test]
fn spans_take_the_line_of_the_own_font_of_their_text() {
    let height = |text: &str| page(&format!("{text}.id(\"text\")"), [400., 200.], 1.).size_of("text")[1];
    let spans = "Text(spans: [[\"text\": \"1\", \"size\": 26], [\"text\": \".50\", \"size\": 11]])";
    for size in [13, 20] {
        assert_eq!(height(&format!("{spans}.font(size: {size})")), height(&format!("Text(\"1\").font(size: {size})")), "{size}");
    }
    assert_eq!(height("Text(\"a\\nb\").font(size: 13).lineHeight(points: 20)"), 40.);
}
