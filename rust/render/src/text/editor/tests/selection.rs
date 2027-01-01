use super::*;
use crate::text::editor::{bidi::Bidi, lines::union};
use loom_runtime::controls::{characters::WordMap, field::TextEdit, typing::Segmented};

struct Grid {
    editor: Editor,
    selection: Selection,
    height: f64,
}

fn grid(text: &str, columns: usize) -> Grid {
    let font = Font {
        size: 10. / 0.62,
        monospaced: true,
        ascender: 15.,
        descender: -5.,
        ..Font::default()
    };
    let style = Style {
        font: Arc::new(font),
        ..Style::default()
    };
    let mut layout = laid(
        &Sample(vec![(text.into(), style.clone())]),
        columns as f64 * 10.,
        0.,
    );
    layout.typing = Typing {
        height: Layout::typed_height(&style.font),
        style: Arc::new(style),
        line_height: 20.,
        caret_width: 1.,
    };
    Grid {
        editor: Editor::new(layout),
        selection: Selection::default(),
        height: 100.,
    }
}

impl Grid {
    fn select(&mut self, at: usize) {
        self.selection = Selection {
            anchor: at,
            head: at,
            ..Selection::default()
        };
    }

    fn send(&mut self, names: &[&str]) -> Range<usize> {
        for name in names {
            self.selection = self
                .editor
                .moved(&self.selection, name, self.height, &PLAIN)
                .unwrap();
        }
        let Selection { anchor, head, .. } = self.selection;
        anchor.min(head)..anchor.max(head)
    }

    fn caret(&mut self) -> Frame {
        self.editor
            .layout
            .caret_frame(self.selection.head, self.selection.upstream)
    }

    fn erase(&mut self, name: &str) -> usize {
        let range = self.editor.erased(&self.selection, name, &PLAIN).unwrap();
        self.editor.layout.replace(range, &[], []);
        self.editor.layout.text().len()
    }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame {
        x,
        y,
        width,
        height,
    }
}

fn same(frames: &[Frame], expected: &[Frame]) {
    assert_eq!(frames.len(), expected.len(), "{frames:?}");
    for (one, other) in frames.iter().zip(expected) {
        near(one.x, other.x);
        near(one.y, other.y);
        near(one.width, other.width);
        near(one.height, other.height);
    }
}

#[test]
fn movement_follows_characters_words_and_paragraphs() {
    let mut grid = grid("ab 👍🏽 cd\nef", 20);
    assert_eq!(
        grid.send(&["moveRight:", "moveRight:", "moveRight:", "moveRight:"]),
        7..7
    );
    assert_eq!(grid.send(&["moveWordRightAndModifySelection:"]), 7..10);
    assert_eq!(grid.send(&["moveLeft:"]), 7..7);
    assert_eq!(grid.send(&["moveToEndOfParagraph:"]), 10..10);
    assert_eq!(
        grid.send(&["moveParagraphForwardAndModifySelection:"]),
        10..13
    );
    assert_eq!(
        grid.send(&["moveToBeginningOfDocumentAndModifySelection:"]),
        0..10
    );
}

#[test]
fn arrows_cross_one_grapheme_or_one_line_break_at_a_time() {
    for middle in [
        "\r\n", "\r", "\n", "\u{2028}", "\u{2029}", "👍🏽", "e\u{301}", "👩‍💻", "🇫🇷", "1️⃣", "a", " ", "\t",
    ] {
        let text = format!("ab{middle}cd");
        let mut g = grid(&text, 20);
        let end = 2 + middle.encode_utf16().count();
        g.select(2);
        assert_eq!(g.send(&["moveRight:"]), end..end, "{text:?}");
        assert_eq!(g.send(&["moveLeft:"]), 2..2, "{text:?}");
        assert_eq!(g.send(&["moveRightAndModifySelection:"]), 2..end, "{text:?}");
        g.select(end);
        assert_eq!(g.send(&["moveLeftAndModifySelection:"]), 2..end, "{text:?}");
    }
}

#[test]
fn vertical_movement_keeps_the_column() {
    let mut grid = grid("abcdef\nab\nabcdef", 10);
    grid.select(4);
    assert_eq!(grid.send(&["moveDown:"]), 9..9);
    assert_eq!(grid.send(&["moveDown:"]), 14..14);
    assert_eq!(grid.send(&["moveUp:", "moveUp:"]), 4..4);
    assert_eq!(grid.send(&["moveUp:"]), 0..0);
}

#[test]
fn page_movement_keeps_one_line_in_view_and_remembers_the_column_past_a_short_line() {
    let mut grid = grid("abcd\n1234\nx\n1234\nabcd\n1234", 10);
    grid.height = 65.;
    grid.select(3);
    assert_eq!(grid.send(&["pageDown:"]), 11..11);
    assert_eq!(grid.send(&["pageDown:"]), 20..20);
    assert_eq!(grid.send(&["pageUpAndModifySelection:"]), 11..20);
    assert_eq!(grid.send(&["pageUpAndModifySelection:"]), 3..20);
    assert_eq!(
        grid.send(&["pageDownAndModifySelection:", "pageDownAndModifySelection:"]),
        20..20
    );
    assert_eq!(grid.send(&["moveToEndOfDocument:"]), 26..26);
    assert_eq!(grid.send(&["moveToBeginningOfDocument:"]), 0..0);
}

#[test]
fn paging_without_shift_starts_at_the_near_edge_of_a_selection() {
    let mut grid = grid(&"abc\n".repeat(12), 10);
    grid.select(21);
    assert_eq!(grid.send(&["pageDownAndModifySelection:", "pageUp:"]), 5..5);
    grid.select(21);
    assert_eq!(
        grid.send(&["pageUpAndModifySelection:", "pageDown:"]),
        37..37
    );
}

#[test]
fn page_movement_counts_wrapped_lines_and_can_reach_a_trailing_empty_line() {
    let mut grid = grid("abcdefghijklmnopqr\n", 3);
    grid.height = 80.;
    grid.select(2);
    assert_eq!(grid.send(&["pageDown:"]), 11..11);
    assert_eq!(grid.send(&["pageDown:"]), 19..19);
    assert_eq!(grid.send(&["pageUp:"]), 11..11);
    grid.height = 9.;
    assert_eq!(grid.send(&["pageUp:"]), 8..8);
    grid.height = 200.;
    assert_eq!(grid.send(&["pageUp:"]), 2..2);
    assert_eq!(grid.send(&["pageUp:"]), 0..0);
}

#[test]
fn page_selection_returns_to_the_same_side_of_a_wrap() {
    let mut grid = grid("abcdefghijklmnopqrst", 4);
    grid.height = 60.;
    grid.select(1);
    assert_eq!(
        grid.send(&["moveToEndOfLine:", "pageDownAndModifySelection:"]),
        4..12
    );
    assert_eq!(grid.caret().y, 40.);
    assert_eq!(grid.send(&["pageUpAndModifySelection:"]), 4..4);
    assert!(grid.selection.upstream);
}

#[test]
fn a_click_past_the_text_stays_before_the_whole_line_break() {
    for ending in ["\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"] {
        let mut layout = plain(&format!("ab{ending}cd"), 200.);
        let point = Point { x: 180., y: 1. };
        assert_eq!(layout.pick(point).index, 2, "{ending:?}");
    }
}

#[test]
fn the_end_of_a_wrapped_line_is_upstream() {
    let mut grid = grid("abcdefgh", 4);
    grid.select(1);
    assert_eq!(grid.send(&["moveToEndOfLine:"]), 4..4);
    assert!(grid.selection.upstream);
    same(&[grid.caret()], &[frame(39., 0., 1., 20.)]);
    assert_eq!(grid.send(&["moveToBeginningOfLine:"]), 0..0);
    grid.select(4);
    same(&[grid.caret()], &[frame(0., 20., 1., 20.)]);
    let point = Point { x: 200., y: 10. };
    let hit = grid.editor.layout.pick(point);
    assert_eq!((hit.index, hit.upstream), (4, true));
}

#[test]
fn backspace_erases_one_sign_of_a_syllable_and_delete_all_of_them() {
    let letters = [
        ("\u{915}\u{93f}", 1),
        ("\u{e17}\u{e35}\u{e48}", 2),
        ("\u{645}\u{651}\u{64e}", 2),
        ("\u{645}\u{6cc}\u{200c}", 2),
        ("e\u{301}", 0),
        ("🇷🇺", 0),
    ];
    for (text, kept) in letters {
        let mut before = grid(text, 10);
        before.select(text.encode_utf16().count());
        assert_eq!(before.erase("deleteBackward:"), kept, "{text}");
        let rest: String = loom_strings::characters(text).skip(1).collect();
        assert_eq!(
            grid(text, 10).erase("deleteForward:"),
            rest.encode_utf16().count(),
            "{text}"
        );
    }
}

#[test]
fn windows_paragraph_keys_cross_the_break_and_keep_the_anchor() {
    let mut grid = grid("😀a\ntwo\n\nlast", 2);
    let (down, extend) = (
        "moveToNextParagraph:",
        "moveToNextParagraphAndModifySelection:",
    );
    assert_eq!(grid.send(&[down]), 4..4);
    assert_eq!(grid.send(&[extend, extend]), 4..9);
    assert_eq!(
        grid.send(&["moveParagraphBackwardAndModifySelection:"]),
        4..8
    );
    assert_eq!(grid.send(&[down, down, down]), 13..13);
}

#[test]
fn a_selection_covers_its_lines() {
    let layout = &mut grid("abcdefgh\nab", 4).editor.layout;
    same(
        &layout.bands(&(2..10)),
        &[
            frame(20., 0., 20., 20.),
            frame(0., 20., 40., 20.),
            frame(0., 40., 10., 20.),
        ],
    );
    assert!(layout.bands(&(2..2)).is_empty());
}

#[test]
fn a_selection_to_the_end_shows_the_last_empty_line() {
    let layout = &mut grid("ab\n", 4).editor.layout;
    same(
        &layout.bands(&(1..3)),
        &[frame(10., 0., 30., 20.), frame(0., 20., 1., 20.)],
    );
}

#[test]
fn accessibility_reads_lines_and_rects() {
    let layout = &mut grid("abcdef\n", 4).editor.layout;
    assert_eq!(
        rows(layout)
            .iter()
            .map(|row| row.range.clone())
            .collect::<Vec<_>>(),
        [0..4, 4..7]
    );
    assert!(layout.last_empty_line().height > 0.);
    let segments = layout.segments(&(2..6));
    same(
        &[segments
            .iter()
            .fold(None, |all, segment| Some(union(all, segment.whole())))
            .unwrap()],
        &[frame(0., 0., 40., 40.)],
    );
    assert_eq!(segments[0].range, 2..4);
    assert_eq!(layout.pick(Point { x: 11., y: 25. }).character, 5);
    assert_eq!(rows(&mut grid("", 4).editor.layout), []);
}

#[test]
fn the_caret_of_an_empty_line_stands_at_its_edge() {
    let x = |edge, room| empty_caret(edge, 12., 5., room, 2.);
    assert_eq!(
        [
            x(Edge::Left, 100.),
            x(Edge::Right, 100.),
            x(Edge::Center, 100.)
        ],
        [17., 93., 49.]
    );
    assert_eq!([x(Edge::Right, 0.), x(Edge::Center, 0.)], [5., 5.]);
    for (edge, x) in [(Edge::Left, 17.), (Edge::Right, 93.), (Edge::Center, 49.)] {
        let mut layout = laid(&Sample::default(), 100., 5.);
        let paragraph = ParagraphStyle {
            alignment: edge,
            first_indent: 12.,
            ..ParagraphStyle::default()
        };
        layout.typing = Typing {
            style: Arc::new(Style {
                paragraph,
                ..style(13.)
            }),
            height: Layout::typed_height(&system(13.)),
            line_height: 16.,
            caret_width: 2.,
        };
        assert_eq!(
            layout.caret_frame(0, false),
            frame(x, 0., 2., Layout::typed_height(&system(13.)))
        );
    }
}

#[test]
fn a_right_to_left_line_answers_with_its_runs_and_carets() {
    let mut laid = styled("שלום abc", 200., 0., |style| {
        style.alignment = Edge::Right
    });
    let row = laid.line(0);
    let line: Bidi = laid.bidi(&row).unwrap();
    assert!(line.base);
    near(line.stops[0].1.primary, 200.);
    assert_eq!(line.runs.iter().map(Range::len).sum::<usize>(), 5);
    let mut plain = plain("abc", 200.);
    let row = plain.line(0);
    assert!(plain.bidi(&row).is_none());
}

#[test]
fn words_in_several_paragraphs() {
    let mut editor = Editor::new(plain("我们周末去\n\nพรุ่งนี้เรา\nok 公园散步。", 200.));
    let cuts = Words::Dictionary(|text| match text {
        "我们周末去" => vec![0, 2, 4, 5],
        "พรุ่งนี้เรา" => vec![0, 5, 8, 11],
        "公园散步" => vec![0, 2, 4],
        _ => Vec::new(),
    });
    let mut walk = |from: usize, to: usize, name: &str| {
        let mut places = vec![from];
        while places.last() != Some(&to) && places.len() < 30 {
            let head = places[places.len() - 1];
            places.push(
                editor
                    .moved(
                        &Selection {
                            anchor: head,
                            head,
                            ..Selection::default()
                        },
                        name,
                        0.,
                        &cuts,
                    )
                    .unwrap()
                    .head,
            );
        }
        places
    };
    assert_eq!(
        walk(0, 27, "moveWordForward:"),
        [0, 2, 4, 5, 12, 15, 18, 21, 24, 26, 27]
    );
    assert_eq!(
        walk(27, 0, "moveWordBackward:"),
        [27, 24, 22, 19, 15, 12, 7, 4, 2, 0]
    );
}

#[test]
fn word_moves_stop_at_paragraphs() {
    let mut editor = Editor::new(plain("one two\n\nthree", 200.));
    let mut step = |head, name, windows| {
        editor.editing.windows = windows;
        editor
            .moved(
                &Selection {
                    anchor: head,
                    head,
                    ..Selection::default()
                },
                name,
                0.,
                &PLAIN,
            )
            .unwrap()
            .head
    };
    assert_eq!(
        [0, 3, 7, 8].map(|at| step(at, "moveWordForward:", false)),
        [3, 7, 14, 14]
    );
    assert_eq!(
        [0, 3, 4, 7, 8, 9, 14].map(|at| step(at, "moveWordForward:", true)),
        [4, 4, 7, 8, 9, 14, 14]
    );
    assert_eq!(
        [14, 9, 8, 4, 0].map(|at| step(at, "moveWordBackward:", true)),
        [9, 4, 4, 0, 0]
    );
}

#[test]
fn given_words_replace_the_words_of_the_text() {
    let mut editor = Editor::new(plain("one two", 200.));
    let at = |anchor, head| Selection {
        anchor,
        head,
        ..Selection::default()
    };
    let words = Words::Edges(1..6);
    let mut step = |from: &Selection, name| editor.moved(from, name, 0., &words).unwrap();
    assert_eq!(step(&at(3, 3), "moveWordRight:"), at(6, 6));
    assert_eq!(step(&at(3, 3), "moveWordLeftAndModifySelection:"), at(3, 1));
    assert_eq!(step(&at(3, 3), "moveRight:"), at(4, 4));
    assert_eq!(
        editor.erased(&at(3, 3), "deleteWordBackward:", &words),
        Some(1..3)
    );
    assert_eq!(
        editor.erased(&at(3, 3), "deleteWordForward:", &words),
        Some(3..6)
    );
    assert_eq!(
        editor.erased(&at(2, 3), "deleteWordForward:", &words),
        Some(2..3)
    );
}

#[test]
fn arrows_visit_every_place_once_and_stop_at_both_ends() {
    let h = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    let lines = [
        "abc def".to_owned(),
        format!("{h} ab"),
        format!("ab {h}"),
        format!("abc {h} def"),
        format!("{h}a"),
        "\u{627}\u{628} iPhone 15".to_owned(),
        format!("{h} 123"),
        "a\u{1f600}\u{5d0}e\u{301}".to_owned(),
        format!("abc {h}\nab \u{5d0}\u{5d1}\nxy"),
        format!("{h} ab\n\u{5d0} cd\n{h}"),
        format!("abcd {h} efgh {h} ab"),
        format!("{h} abcd {h} efgh {h}"),
    ];
    for text in &lines {
        for (width, selecting) in [(400., ""), (400., "AndModifySelection"), (60., "")] {
            let mut layout = plain(text, width);
            layout.typing.caret_width = 1.;
            let ahead = if layout.is_right_to_left(0) {
                "Left"
            } else {
                "Right"
            };
            let behind = if ahead == "Left" { "Right" } else { "Left" };
            let mut editor = Editor::new(layout);
            let mut selection = Selection::default();
            let mut walk = |direction: &str| {
                let place = |selection: &Selection, editor: &mut Editor| {
                    let caret = editor
                        .layout
                        .caret_frame(selection.head, selection.upstream);
                    (caret.x.to_bits(), caret.y.to_bits())
                };
                let mut places = vec![place(&selection, &mut editor)];
                while places.len() < 2 * text.encode_utf16().count() {
                    selection = editor
                        .moved(
                            &selection,
                            &format!("move{direction}{selecting}:"),
                            0.,
                            &PLAIN,
                        )
                        .unwrap();
                    let next = place(&selection, &mut editor);
                    if places.last() == Some(&next) {
                        return places;
                    }
                    places.push(next);
                }
                panic!("the arrow never stops: {text} {direction}");
            };
            walk(behind);
            let there = walk(ahead);
            let mut back = walk(behind);
            back.reverse();
            assert_eq!(back, there, "{text}");
            let count = there.len();
            let mut places = there;
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), count, "{text}");
            if width == 400. {
                let letters = loom_strings::characters(text)
                    .filter(|&letter| letter != "\n")
                    .count();
                assert_eq!(count, letters + text.split('\n').count(), "{text}");
            }
        }
    }
}

#[test]
fn a_paragraph_leaves_out_its_line_end() {
    let laid = plain("ab\ncd\r\n\nef", 200.);
    let contents = |at| {
        let (start, contents, _) = laid.text().paragraph(at);
        start..contents
    };
    assert_eq!(
        [0, 2, 3, 7, 10].map(contents),
        [0..2, 0..2, 3..5, 7..7, 8..10]
    );
    assert_eq!(plain("ab\n", 200.).text().paragraph(3), (3, 3, 3));
    assert_eq!(plain("", 200.).text().paragraph(0), (0, 0, 0));
}

#[test]
fn keys_take_one_word_of_a_text_without_spaces() {
    let mut editor = Editor::new(plain("我们周末去公园散步", 200.));
    let at = |anchor, head| Selection {
        anchor,
        head,
        ..Selection::default()
    };
    let whole = Words::Dictionary(|_| vec![0, 2, 4, 5, 7, 9]);
    let shorter = Words::Dictionary(|_| vec![0, 2, 3, 5, 7]);
    let erased = editor.erased(&at(9, 9), "deleteWordBackward:", &whole);
    assert_eq!(erased, Some(7..9));
    let erased = editor
        .erased(&at(2, 2), "deleteWordForward:", &whole)
        .unwrap();
    assert_eq!(erased, 2..4);
    editor.layout.replace(erased, &[], []);
    let mut moved = |selection: Selection, name: &str| {
        let moved = editor.moved(&selection, name, 0., &shorter).unwrap();
        (moved.anchor, moved.head)
    };
    assert_eq!(moved(at(2, 2), "moveWordRight:"), (3, 3));
    assert_eq!(moved(at(3, 3), "moveWordRightAndModifySelection:"), (3, 5));
    assert_eq!(moved(at(3, 5), "moveWordLeft:"), (3, 3));
    assert_eq!(moved(at(3, 3), "moveWordLeft:"), (2, 2));
}

#[test]
fn words_near_the_caret_equal_the_words_of_the_whole_text() {
    let cuts: fn(&str) -> Vec<usize> = |run| (0..=run.encode_utf16().count()).step_by(2).collect();
    let rules = Segmented {
        clusters: |text| {
            let mut end = 0;
            let ends = loom_strings::characters(text).map(|letter| {
                end += letter.len();
                end
            });
            ends.collect()
        },
        words: cuts,
    };
    let parts = [
        "我们周末去",
        "公园散步",
        "พรุ่งนี้เรา",
        "漢字を",
        "𠮷野家",
        "。",
        "\n",
        "\n\n",
        " ",
        "  ",
        "one",
        "1",
        "_",
        "'",
        "①",
        "👍",
        "Ⓐ",
        "שלום",
    ];
    let mut random = Random(17);
    for _ in 0..400 {
        let count = 1 + random.below(9);
        let text: String = (0..count).map(|_| random.pick(&parts)).collect();
        let mut editor = Editor::new(plain(&text, 200.));
        let mut whole = WordMap::default();
        whole.update_dictionary(&rules, &text).unwrap();
        for windows in [false, true] {
            editor.editing.windows = windows;
            let starts = std::iter::once(0).chain((rules.clusters)(&text));
            for at in starts.map(|at| text[..at].encode_utf16().count()) {
                let mut edit = TextEdit::new(&text, 0, true);
                edit.select(at, at);
                let place = Selection {
                    anchor: at,
                    head: at,
                    ..Selection::default()
                };
                for (name, forward) in [("moveWordForward:", true), ("moveWordBackward:", false)] {
                    let words = Words::Dictionary(cuts);
                    let moved = editor.moved(&place, name, 0., &words).unwrap().head;
                    let expected = whole.dictionary_step(&edit, at, forward, windows);
                    assert_eq!(moved, expected, "{text:?} {at} {name} {windows}");
                }
            }
        }
    }
}
