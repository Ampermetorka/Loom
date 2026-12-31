use super::*;
use loom_render::{Frame, Kind};

const BLANK: &str = "Text(\" \")";

fn open(body: &str, scale: f32) -> Shown {
    Shown::open(&format!("ZStack(alignment: .topLeading) {{ {body} }}.font(size: 14).padding(20).background(\"#ffffff\").color(\"#000000\")"), 320., 160., scale)
}

fn shot(body: &str) -> Shot {
    open(body, 2.).shot()
}

fn frames(body: &str) -> Vec<Frame> {
    let shown = open(body, 2.);
    let page = shown.page.snapshot().unwrap();
    let texts = page.session.instances().iter().enumerate().filter(|(_, item)| item.kind == Kind::Text as u8);
    texts.filter_map(|(at, _)| page.layout.element(at)).map(|at| page.layout.layout.tree.n(at).frame).collect()
}

fn ranged(text: &str, start: i64, end: i64, modifiers: &str) -> String {
    format!("{text}.glyphRange({start}, {end}){modifiers}")
}

fn stacked(text: &str, ranges: &[(i64, i64)], modifiers: &str) {
    let whole = format!("{text}{modifiers}");
    let pieces: Vec<_> = ranges.iter().map(|&(start, end)| ranged(text, start, end, modifiers)).collect();
    let pieces = pieces.join("\n");
    assert_ne!(shot(&whole), shot(BLANK), "{whole}");
    assert_eq!(shot(&pieces), shot(&whole), "{whole}");
    let expected = frames(&whole)[0];
    let found = frames(&pieces);
    assert_eq!(found.len(), ranges.len());
    assert!(found.iter().all(|&frame| frame == expected), "{whole}: {found:?} {expected:?}");
}

#[test]
fn stacked_clusters_match_the_whole_text_at_every_scale() {
    for (value, clusters) in [
        ("AVATAR office fi", (0..16).map(|at| (at, at + 1)).collect::<Vec<_>>()),
        ("مرحبا بالعالم", (0..13).map(|at| (at, at + 1)).collect()),
        ("AB שלום 12 مرحبا XY", (0..19).map(|at| (at, at + 1)).collect()),
    ] {
        assert_eq!(value.encode_utf16().count(), clusters.len());
        let pieces = |text: &str| clusters.iter().map(|&(start, end)| ranged(text, start, end, "") + "\n").collect::<String>();
        let text = format!("Text(\"{value}\")");
        for scale in [1., 1.25, 1.5, 2., 3.] {
            assert_eq!(open(&pieces(&text), scale).shot(), open(&text, scale).shot(), "{value} {scale}");
        }
        let underlined = format!("{text}.underline().offset(x: 0.3)");
        assert_eq!(open(&pieces(&underlined), 1.5).shot(), open(&underlined, 1.5).shot(), "{value}");
    }
}

#[test]
fn empty_and_reversed_ranges_draw_nothing_and_keep_the_room_of_the_text() {
    let text = "Text(\"office\")";
    let (blank, whole) = (shot(BLANK), shot(text));
    assert_ne!(whole, blank);
    for (start, end) in [(0, 0), (3, 3), (5, 2), (20, 30), (-1, 0)] {
        let empty = ranged(text, start, end, "");
        assert_eq!(shot(&empty), blank, "{start} {end}");
        assert_eq!(frames(&empty), frames(text), "{start} {end}");
    }
    for (start, end) in [(0, 1_048_577), (-1_048_577, 0)] {
        assert_eq!(shot(&ranged(text, start, end, "")), whole, "{start} {end}");
    }
}

#[test]
fn a_split_surrogate_or_combining_cluster_belongs_to_its_first_half() {
    let text = "Text(\"A👋e\u{301}B\")";
    let part = |start, end| shot(&ranged(text, start, end, ""));
    let blank = shot(BLANK);
    assert_eq!(part(1, 2), part(1, 3));
    assert_eq!(part(3, 4), part(3, 5));
    assert_eq!(part(2, 3), blank);
    assert_eq!(part(4, 5), blank);
    stacked(text, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6)], "");
}

#[test]
fn an_ellipsis_has_a_negative_index() {
    let (text, cut) = ("Text(\"A very long sentence that must be truncated\")", ".lineLimit(1).frame(width: 60)");
    let whole = shot(&format!("{text}{cut}"));
    let [token, letters] = [(-1, 0), (0, 100)].map(|(start, end)| shot(&ranged(text, start, end, cut)));
    for part in [&token, &letters] {
        assert_ne!(*part, shot(BLANK));
        assert_ne!(*part, whole);
    }
    stacked(text, &[(-1, 0), (0, 100)], cut);
    assert_eq!(shot(&ranged(text, -1, 100, cut)), whole);
}

#[test]
fn lines_keep_their_origins_and_their_breaks() {
    let two = "Text(\"AV office\\nمرحبا ABC\")";
    stacked(two, &[(0, 3), (3, 9), (9, 10), (10, 15), (15, 19)], "");
    assert_eq!(shot(&ranged(two, 9, 10, "")), shot(BLANK));
    let second = ranged(two, 10, 19, "");
    assert_ne!(shot(&second), shot(two));
    assert_eq!(frames(&second), frames(two));
    let wrapped = "Text(\"A sentence with enough words to fill several lines\")";
    assert!(frames(&format!("{wrapped}.frame(width: 85)"))[0].height > frames("Text(\"A\")")[0].height * 1.5);
    stacked(wrapped, &[(0, 8), (8, 20), (20, 35), (35, 100)], ".frame(width: 85)");
}

#[test]
fn right_to_left_pieces_keep_the_underline_and_the_strike() {
    let text = "Text(\"אבגדה\")";
    for bar in [".underline()", ".strikethrough()"] {
        let decorated = format!("{text}{bar}");
        assert_ne!(shot(&decorated), shot(text));
        stacked(&decorated, &[(0, 2), (2, 5)], "");
        assert_ne!(shot(&ranged(&decorated, 0, 2, "")), shot(&ranged(text, 0, 2, "")));
    }
}

#[test]
fn pieces_of_mixed_directions_make_the_whole_text() {
    let value = "ABC مرحبا 12 שלום XYZ";
    let text = format!("Text(\"{value}\")");
    let units: Vec<_> = (0..value.encode_utf16().count() as i64).map(|at| (at, at + 1)).collect();
    stacked(&text, &units, "");
    let middle = shot(&ranged(&text, 5, 8, ""));
    assert_ne!(middle, shot(&text));
    assert_ne!(middle, shot(BLANK));
}

#[test]
fn links_allow_pieces_and_backgrounds_keep_the_whole_text() {
    let linked = "Text { Span(\"one \"); Span(\"two\").link(\"a\"); Span(\" three\") }";
    stacked(linked, &[(0, 4), (4, 7), (7, 13)], "");
    assert_eq!(shot(&ranged(linked, 0, 0, "")), shot(BLANK));
    for whole in ["Text { Span(\"accent\").background(.red) }", "Text(spans: [[\"text\": \"one\", \"quote\": [\"id\": \"q\", \"color\": \"#2481cc\"]]])"] {
        assert_eq!(shot(&ranged(whole, 0, 0, "")), shot(whole), "{whole}");
    }
}
