use loom_editor_blocks::{
    Alignment, Answer, Block, BlockId, BlockPlacement, ClipMedia, Command, Document, Editor, Kind,
    Numbers, Paragraph, Run, Style as BlockStyle,
};
use loom_render::text::{
    blocks::Paragraphs,
    editor::{Attachment, Edge, Font, ParagraphStyle, Settings, Style},
};
use loom_runtime::controls::{Point, pointer::PressTravel};
use std::sync::Arc;

fn paragraph(id: &str, text: &str) -> Block {
    Block {
        id: BlockId(id.into()),
        kind: Kind::Paragraph(Paragraph {
            runs: vec![Run {
                text: text.into(),
                number: 0,
            }],
            ..Paragraph::default()
        }),
    }
}

fn editor(blocks: Vec<Block>) -> Editor {
    Editor::new(
        Numbers::default(),
        Document {
            blocks,
            ..Document::default()
        },
    )
}

const ORIGIN: Point = Point { x: 16., y: 0. };

fn settings(width: f64) -> Settings {
    Settings {
        width,
        plain: Arc::new(Font {
            size: 16.,
            ascender: 16.,
            descender: -4.,
            ..Font::default()
        }),
        ..Settings::default()
    }
}

fn spacing() -> [[f64; 7]; 7] {
    let mut spacing = [[0.; 7]; 7];
    spacing[1][0] = 8.;
    spacing[1][1] = 4.;
    spacing
}

fn plain(editor: &mut Editor, paragraphs: &mut Paragraphs, width: f64) -> Answer {
    let settings = settings(width);
    let style = Arc::new(Style {
        font: settings.plain.clone(),
        ..Style::default()
    });
    paragraphs.layout(
        editor,
        &settings,
        ORIGIN,
        &spacing(),
        |_, _| style.clone(),
        |_| unreachable!(),
    )
}

#[test]
fn typing_in_an_open_draft_moves_the_caret_and_the_block_below_until_undo() {
    let mut editor = editor(vec![paragraph("a", "First"), paragraph("b", "Second")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    let before = paragraphs.placements().to_vec();
    assert_eq!((before[0].start, before[1].start), (1, 8));
    let end = before[0].start + 5;
    editor.execute(Command::Select {
        anchor: end,
        head: end,
    });
    let caret = paragraphs.caret(editor.document(), end).unwrap();
    assert_eq!((caret.y, caret.width), (8., 2.));
    assert_eq!(before[1].frame.y, caret.y + caret.height + 4.);

    let added = " and many more words that need another line of this narrow canvas, and then one more of them";
    editor.execute(Command::InsertText(added.into()));
    let answer = plain(&mut editor, &mut paragraphs, 368.);
    assert_eq!(answer.changed.len(), 1);
    let moved = paragraphs.caret(editor.document(), answer.head).unwrap();
    let below = paragraphs.placements()[1];
    assert!(moved.y > caret.y);
    assert!(below.frame.y > before[1].frame.y);
    assert!(moved.y + moved.height < below.frame.y + 1.);
    assert_eq!(below.start, answer.head + 2);

    editor.execute(Command::Undo);
    let answer = plain(&mut editor, &mut paragraphs, 368.);
    assert_eq!(answer.changed.len(), 1);
    assert_eq!(paragraphs.placements(), before);
    assert_eq!(
        paragraphs.caret(editor.document(), answer.head),
        Some(caret)
    );
}

#[test]
fn deleting_the_last_letter_keeps_the_heading_height_and_aligned_caret_until_undo() {
    for (alignment, indent, x, narrow) in [
        (Alignment::Right, 0., 384., 32.),
        (Alignment::Center, 24., 212., 32.),
        (Alignment::Natural, -4., 16., 16.),
    ] {
        let mut heading = paragraph("a", "X");
        let Kind::Paragraph(title) = &mut heading.kind else {
            unreachable!()
        };
        title.style = BlockStyle::Heading1;
        title.format.alignment = alignment;
        title.format.first_line_indent = indent;
        title.format.line_height = 1.5;
        let mut editor = editor(vec![heading, paragraph("b", "Below")]);
        editor.numbers_mut().empty.paragraph = 9;
        let mut paragraphs = Paragraphs::default();
        let layout = |editor: &mut Editor, paragraphs: &mut Paragraphs, width| {
            let settings = settings(width);
            paragraphs.layout(
                editor,
                &settings,
                ORIGIN,
                &spacing(),
                |paragraph, number| {
                    let mut font = settings.plain.clone();
                    if paragraph.style == BlockStyle::Heading1 {
                        Arc::make_mut(&mut font).ascender = 24.;
                    }
                    if paragraph.runs.is_empty() {
                        assert_eq!(number, 9);
                    }
                    Arc::new(Style {
                        font,
                        paragraph: ParagraphStyle {
                            alignment: match paragraph.format.alignment {
                                Alignment::Right => Edge::Right,
                                Alignment::Center => Edge::Center,
                                _ => Edge::Natural,
                            },
                            first_indent: paragraph.format.first_line_indent,
                            multiple: paragraph.format.line_height,
                            ..ParagraphStyle::default()
                        },
                        ..Style::default()
                    })
                },
                |_| unreachable!(),
            )
        };
        editor.execute(Command::Select { anchor: 2, head: 2 });
        layout(&mut editor, &mut paragraphs, 368.);
        let before = paragraphs.placements().to_vec();
        let caret = paragraphs.caret(editor.document(), 2).unwrap();
        editor.execute(Command::DeleteBackward);
        let answer = layout(&mut editor, &mut paragraphs, 368.);
        assert_eq!((answer.anchor, answer.head), (1, 1));
        let empty = paragraphs.caret(editor.document(), 1).unwrap();
        assert_eq!(empty.x, x);
        assert_eq!(empty.height, 42.);
        assert_eq!(paragraphs.placements()[1].frame.y, before[1].frame.y);
        assert_eq!(paragraphs.placements()[1].start, 3);
        let resized = layout(&mut editor, &mut paragraphs, 16.);
        assert!(resized.changed.is_empty());
        assert_eq!(paragraphs.caret(editor.document(), 1).unwrap().x, narrow);
        editor.execute(Command::Undo);
        let restored = layout(&mut editor, &mut paragraphs, 368.);
        assert_eq!(paragraphs.placements(), before);
        assert_eq!(
            paragraphs.caret(editor.document(), restored.head),
            Some(caret)
        );
    }
}

#[test]
fn a_press_and_drag_in_canvas_coordinates_selects_the_text_between_carets() {
    let mut editor = editor(vec![paragraph("p", "Hello world")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    let [down, drag] = [3, 8].map(|position| {
        let caret = paragraphs.caret(editor.document(), position).unwrap();
        Point {
            x: caret.x + caret.width / 2.,
            y: caret.y + caret.height / 2.,
        }
    });
    assert!(paragraphs.select(&mut editor, down, false, None));
    assert_eq!(editor.selection(), (3, 3));
    let mut press = PressTravel::new(down);
    let near = Point {
        x: down.x + 3.,
        ..down
    };
    assert!(!paragraphs.select(&mut editor, near, false, Some(&mut press)));
    assert_eq!(editor.selection(), (3, 3));
    assert!(paragraphs.select(&mut editor, drag, false, Some(&mut press)));
    assert_eq!(editor.selection(), (3, 8));
    assert_eq!(editor.copy(ClipMedia::Withheld).unwrap().text, "llo w");
    assert!(paragraphs.select(&mut editor, near, false, Some(&mut press)));
    assert_eq!(editor.selection(), (3, 4));
}

#[test]
fn a_drag_across_paragraph_insets_keeps_its_column_and_utf16_positions() {
    let mut editor = editor(vec![paragraph("a", "ABC😀"), paragraph("b", "DEF")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    let x = paragraphs.caret(editor.document(), 2).unwrap().x + 1.;
    let edge = paragraphs.placements()[1].frame.y;
    let down = Point { x, y: edge - 4. };
    assert!(paragraphs.select(&mut editor, down, false, None));
    assert_eq!(editor.selection(), (2, 2));
    let mut press = PressTravel::new(down);
    assert!(paragraphs.select(&mut editor, Point { x, y: edge }, false, Some(&mut press)));
    assert_eq!(editor.selection(), (2, 9));
    assert_eq!(editor.copy(ClipMedia::Withheld).unwrap().text, "BC😀\nD");
    let boxes = paragraphs.selection_rects(&editor);
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].x, x - 1.);
    assert_eq!(boxes[1].x, ORIGIN.x);
    assert_eq!(boxes[1].y, paragraphs.placements()[1].content_y);
    assert_eq!(boxes[1].x + boxes[1].width, x - 1.);

    editor.execute(Command::InsertText("-".into()));
    let answer = plain(&mut editor, &mut paragraphs, 368.);
    assert_eq!(answer.changed.len(), 1);
    assert_eq!(paragraphs.placements().len(), 1);
    assert_eq!(editor.selection(), (3, 3));
    assert!(paragraphs.selection_rects(&editor).is_empty());
    assert!(paragraphs.caret(editor.document(), 9).is_none());
    assert!(paragraphs.caret(editor.document(), 3).unwrap().x > x);

    editor.execute(Command::Undo);
    plain(&mut editor, &mut paragraphs, 368.);
    assert_eq!(editor.selection(), (2, 9));
    assert_eq!(paragraphs.selection_rects(&editor), boxes);
}

#[test]
fn dragging_at_the_right_edge_reaches_the_clicked_line_in_each_block() {
    let mut editor = editor(vec![paragraph("a", "abc\ndef"), paragraph("b", "abc אבג")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    let right = Point { x: 360., y: 10. };
    let down = Point { x: 376., y: 18. };
    assert_eq!(
        BlockPlacement::hit(paragraphs.placements(), down, None),
        Some((0, right))
    );
    assert!(paragraphs.select(&mut editor, down, false, None));
    assert_eq!(editor.selection(), (4, 4));
    let before = paragraphs.caret(editor.document(), 4).unwrap();
    let after = paragraphs.caret(editor.document(), 5).unwrap();
    assert!(before.y <= down.y && down.y < after.y);
    let mut press = PressTravel::new(down);
    let drag = Point {
        x: down.x,
        y: paragraphs.placements()[1].content_y + 10.,
    };
    assert_eq!(
        BlockPlacement::hit(paragraphs.placements(), drag, None),
        Some((1, right))
    );
    assert!(paragraphs.select(&mut editor, drag, false, Some(&mut press)));
    assert_eq!(editor.selection(), (4, 14));
    assert_eq!(
        editor.copy(ClipMedia::Withheld).unwrap().text,
        "\ndef\nabc "
    );
    let start = paragraphs.caret(editor.document(), 14).unwrap();
    let end = paragraphs.caret(editor.document(), 17).unwrap();
    assert!(end.x < start.x && start.x < drag.x);
}

#[test]
fn line_keys_follow_wraps_and_the_empty_line_after_a_break() {
    let mut editor = editor(vec![paragraph("a", "abc def\n")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 40.);
    let first = paragraphs.caret(editor.document(), 1).unwrap();
    let second = paragraphs.caret(editor.document(), 5).unwrap();
    let empty = paragraphs.caret(editor.document(), 9).unwrap();
    assert!(first.y < second.y && second.y < empty.y);
    let right = Point {
        x: 54.,
        y: first.y + 10.,
    };
    assert!(paragraphs.select(&mut editor, right, false, None));
    assert_eq!(editor.selection(), (4, 4));
    assert!(paragraphs.line_key(&mut editor, false, true));
    assert_eq!(editor.selection(), (4, 1));
    assert_eq!(editor.copy(ClipMedia::Withheld).unwrap().text, "abc");
    assert!(paragraphs.line_key(&mut editor, true, false));
    assert_eq!(editor.selection(), (4, 4));
    assert!(paragraphs.select(
        &mut editor,
        Point {
            y: second.y + 10.,
            ..right
        },
        true,
        None
    ));
    assert_eq!(editor.selection(), (4, 8));
    assert!(paragraphs.line_key(&mut editor, false, false));
    assert_eq!(editor.selection(), (5, 5));
    assert!(paragraphs.line_key(&mut editor, true, true));
    assert_eq!(editor.selection(), (5, 8));
    assert!(paragraphs.select(
        &mut editor,
        Point {
            y: empty.y + 10.,
            ..right
        },
        false,
        None
    ));
    assert_eq!(editor.selection(), (9, 9));
    assert!(paragraphs.line_key(&mut editor, false, false));
    assert_eq!(editor.selection(), (9, 9));
}

#[test]
fn a_new_width_rewraps_the_text_and_a_shorter_edit_brings_the_end_caret_back() {
    let text = "Several words that wrap";
    let mut editor = editor(vec![paragraph("a", text), paragraph("b", "Untouched")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 400.);
    let original = paragraphs.placements()[1].frame.y;
    let end = text.len() + 1;
    let first = paragraphs.caret(editor.document(), end).unwrap();
    let settings = settings(80.);
    let resized = paragraphs.layout(
        &mut editor,
        &settings,
        ORIGIN,
        &spacing(),
        |_, _| unreachable!(),
        |_| unreachable!(),
    );
    assert!(resized.changed.is_empty());
    let wrapped = paragraphs.caret(editor.document(), end).unwrap();
    assert!(wrapped.y >= first.y + 2. * first.height);
    assert!(paragraphs.placements()[1].frame.y >= wrapped.y + wrapped.height);

    editor.execute(Command::Select {
        anchor: 1,
        head: end,
    });
    editor.execute(Command::InsertText("One".into()));
    let edited = paragraphs.layout(
        &mut editor,
        &settings,
        ORIGIN,
        &spacing(),
        |paragraph, _| {
            assert_eq!(paragraph.runs[0].text, "One");
            Arc::new(Style {
                font: settings.plain.clone(),
                ..Style::default()
            })
        },
        |_| unreachable!(),
    );
    assert_eq!(edited.changed.len(), 1);
    assert_eq!((edited.anchor, edited.head), (4, 4));
    assert_eq!(paragraphs.placements()[1].frame.y, original);
    assert_eq!(
        paragraphs.caret(editor.document(), edited.head).unwrap().y,
        first.y
    );
    assert_eq!(paragraphs.caret(editor.document(), end), None);
}

#[test]
fn changing_the_middle_run_keeps_the_selection_and_repositions_the_next_paragraph() {
    let mut editor = editor(vec![paragraph("a", "a\u{fffc}b"), paragraph("b", "Below")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 200.);
    let before = paragraphs.placements()[1].frame.y;
    editor.execute(Command::Select { anchor: 2, head: 3 });
    let mut targets = editor.selection_targets();
    targets[0].number = 7;
    editor.execute(Command::Restyle(targets));
    let mut seen = Vec::new();
    let settings = settings(200.);
    let answer = paragraphs.layout(
        &mut editor,
        &settings,
        ORIGIN,
        &spacing(),
        |_, number| {
            seen.push(number);
            Arc::new(Style {
                font: settings.plain.clone(),
                attachment: (number == 7).then_some(Attachment {
                    width: 30.,
                    height: 40.,
                    offset: -5.,
                }),
                ..Style::default()
            })
        },
        |_| unreachable!(),
    );
    assert_eq!(seen, [0, 7, 0]);
    assert_eq!((answer.anchor, answer.head), (2, 3));
    let rects = paragraphs.selection_rects(&editor);
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].width, 30.);
    assert!(rects[0].height >= 40.);
    assert!(paragraphs.placements()[1].frame.y > before);
    let tie = Point {
        x: rects[0].x + rects[0].width / 2. + 1.,
        y: rects[0].y + rects[0].height / 2.,
    };
    assert!(paragraphs.select(&mut editor, tie, false, None));
    assert_eq!(editor.selection(), (2, 2));
    assert!(paragraphs.select(
        &mut editor,
        Point {
            x: tie.x + 0.1,
            ..tie
        },
        false,
        None
    ));
    assert_eq!(editor.selection(), (3, 3));
}

#[test]
fn a_collapsed_quote_takes_its_height_but_does_not_accept_paragraph_clicks() {
    let mut editor = editor(vec![paragraph("a", "Text"), paragraph("b", "")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    editor.execute(Command::Open(Document {
        blocks: vec![
            Block {
                id: BlockId("a".into()),
                kind: Kind::Quote {
                    children: vec![paragraph("c", "Hidden")],
                    collapsed: true,
                },
            },
            paragraph("b", ""),
        ],
        ..Document::default()
    }));
    let origin = Point { x: 30., y: 50. };
    paragraphs.layout(
        &mut editor,
        &settings(368.),
        origin,
        &spacing(),
        |_, _| unreachable!(),
        |_| 75.,
    );
    let point = Point { x: 40., y: 120. };
    let selection = editor.selection();
    assert!(!paragraphs.select(&mut editor, point, false, None));
    assert_eq!(editor.selection(), selection);
    assert!(paragraphs.caret(editor.document(), 1).is_none());
    assert!(paragraphs.select(&mut editor, Point { y: 125., ..point }, false, None));
    assert_eq!(editor.selection(), (4, 4));
    let caret = paragraphs.caret(editor.document(), 4).unwrap();
    assert_eq!((caret.x, caret.y), (30., 125.));
    assert!(caret.height >= 20.);
}

#[test]
fn a_font_change_remeasures_the_existing_runs_without_an_edit() {
    let mut editor = editor(vec![paragraph("a", "text")]);
    let mut paragraphs = Paragraphs::default();
    plain(&mut editor, &mut paragraphs, 368.);
    let before = paragraphs.caret(editor.document(), 5).unwrap();
    let mut settings = settings(368.);
    Arc::make_mut(&mut settings.plain).size *= 2.;
    let answer = paragraphs.layout(
        &mut editor,
        &settings,
        ORIGIN,
        &spacing(),
        |_, _| {
            Arc::new(Style {
                font: settings.plain.clone(),
                ..Style::default()
            })
        },
        |_| unreachable!(),
    );
    assert!(answer.changed.is_empty());
    assert!(paragraphs.caret(editor.document(), 5).unwrap().x > before.x);
}

#[test]
fn pressing_after_a_composed_character_inserts_after_all_its_utf16_units() {
    for letter in ["😀", "e\u{301}", "👨‍👩‍👧‍👦"] {
        let mut editor = editor(vec![paragraph("a", &format!("A{letter}B"))]);
        let mut paragraphs = Paragraphs::default();
        plain(&mut editor, &mut paragraphs, 368.);
        let after = 2 + letter.encode_utf16().count();
        let caret = paragraphs.caret(editor.document(), after).unwrap();
        let point = Point {
            x: caret.x + 1.,
            y: caret.y + 10.,
        };
        assert!(paragraphs.select(&mut editor, point, false, None));
        assert_eq!(editor.selection(), (after, after));
        editor.execute(Command::InsertText("!".into()));
        let answer = plain(&mut editor, &mut paragraphs, 368.);
        assert_eq!((answer.anchor, answer.head), (after + 1, after + 1));
        editor.execute(Command::SelectAll);
        assert_eq!(
            editor.copy(ClipMedia::Withheld).unwrap().text,
            format!("A{letter}!B")
        );
    }
}

use loom_render::text::{
    blocks::{ButtonAlignment, button_row, fit_buttons},
    editor::Layout,
};
use loom_runtime::layout::host_text::HostTextStep;

const BUTTON_ROW: button_row::ButtonRow = button_row::ButtonRow {
    height: 32.,
    spacing: 6.,
    limit: 8,
    padding: 7.,
    minimum_padding: 6.,
};

const BUTTON_STYLE: button_row::Style = button_row::Style {
    is_link: false,
    badge_reserve: 0.,
};

fn button_label(text: &str) -> Layout {
    let settings = settings(368.);
    let style = Arc::new(Style {
        font: settings.plain.clone(),
        ..Style::default()
    });
    let mut label = Layout::new(settings);
    let units = text.encode_utf16().collect::<Vec<_>>();
    label.replace(0..0, &units, [(units.len(), style)]);
    label
}

#[test]
fn a_button_retries_with_less_padding_before_cutting_the_drawn_label() {
    let text = "Open the settings";
    let mut label = button_label(text);
    let full = label.used().unwrap().width;
    let fit = |label: &mut Layout, room| {
        fit_buttons(
            &BUTTON_ROW,
            std::slice::from_mut(label),
            ButtonAlignment::Left,
            room,
            false,
            |_| BUTTON_STYLE,
        )
    };
    let narrow = fit(&mut label, full + 13.);
    assert_eq!(narrow.frames[0].width, full + 12.);
    assert_eq!(narrow.attachments[0].padding, 6.);
    assert!(!narrow.attachments[0].truncated);
    let cut = fit(&mut label, full / 2.);
    assert_eq!(cut.attachments[0].padding, 6.);
    assert!(cut.attachments[0].truncated);
    let drawn = label.used().unwrap();
    assert_eq!(cut.frames[0].width, drawn.width + 12.);
    let mut steps = Vec::new();
    label.draw(drawn, 1., ORIGIN, &[], &[], &mut steps).unwrap();
    let Some(HostTextStep::Letters(mark)) = steps.last() else {
        panic!()
    };
    assert_eq!(mark.text, "…");
    let Some(HostTextStep::Letters(prefix)) = steps.first() else {
        panic!()
    };
    assert_eq!(
        cut.attachments[0].visible,
        prefix.text.encode_utf16().count()
    );
    let wide = fit(&mut label, 368.);
    assert_eq!(wide.frames[0].width, full + 14.);
    assert_eq!(wide.attachments[0].padding, 7.);
    assert!(!wide.attachments[0].truncated);
    assert!(label.text().units().iter().copied().eq(text.encode_utf16()));
    let title = "פתח…".encode_utf16().collect::<Vec<_>>();
    let style = label.text().style(0).unwrap().clone();
    label.replace(0..label.text().len(), &title, [(title.len(), style)]);
    let literal = fit(&mut label, 368.);
    assert!(!literal.attachments[0].truncated);
    assert_eq!(literal.attachments[0].visible, title.len());
    assert_eq!(literal.attachments[0].padding, 7.);
    let no_room = fit(&mut label, 12.);
    assert!(no_room.attachments[0].truncated);
    assert_eq!(no_room.attachments[0].visible, title.len());
    assert_eq!(no_room.frames[0].width, 12.);
    label.replace(0..title.len(), &[], []);
    let empty = fit(&mut label, 12.);
    assert!(!empty.attachments[0].truncated);
    assert_eq!(empty.attachments[0].width, 0.);
    assert_eq!(empty.attachments[0].visible, 0);
    let area = label.used().unwrap();
    let mut steps = Vec::new();
    label.draw(area, 1., ORIGIN, &[], &[], &mut steps).unwrap();
    assert!(steps.is_empty());
}

#[test]
fn a_clipped_rtl_button_keeps_the_ellipsis_and_carets_inside_the_line() {
    let mut label = button_label("אבגדהוז");
    let clipped = fit_buttons(
        &BUTTON_ROW,
        std::slice::from_mut(&mut label),
        ButtonAlignment::Left,
        40.,
        false,
        |_| BUTTON_STYLE,
    );
    assert!(clipped.attachments[0].truncated);
    let drawn = label.used().unwrap();
    let mut steps = Vec::new();
    label
        .draw(drawn, 1., Point::default(), &[], &[], &mut steps)
        .unwrap();
    let [HostTextStep::Letters(mark), HostTextStep::Letters(letters)] = steps.as_slice() else {
        panic!("{steps:?}")
    };
    assert!(mark.text.ends_with('…'));
    assert_eq!(mark.x, 0.);
    assert!(letters.x > 0. && letters.x < drawn.width);
    assert_eq!(clipped.attachments[0].width, drawn.width);
    assert_eq!(label.caret_frame(0, false).x, drawn.width);
    let visible = letters.text.encode_utf16().count();
    let length = label.text().len();
    assert!(visible < length);
    assert_eq!(clipped.attachments[0].visible, visible);
    assert_eq!(label.caret_frame(visible, false).x, letters.x);
    assert_eq!(label.caret_frame(length, false).x, mark.x);
}

#[test]
fn button_labels_show_text_after_a_line_break() {
    let titles = [
        ("Open\u{2028}the settings", "Open the settings"),
        ("Open\nthe settings", "Open the settings"),
        ("\nOpen", " Open"),
        ("a\nb\nc", "a b c"),
        ("a\rb", "a b"),
        ("a\r\nb", "a  b"),
        ("a\u{000b}b", "a b"),
        ("a\u{000c}b", "a b"),
        ("a\u{0085}b", "a b"),
        ("a\u{2029}b", "a b"),
    ];
    let mut labels = titles.map(|(text, _)| button_label(text));
    labels[0].set(Settings {
        one_line: true,
        ..settings(354.)
    });
    let prefix = labels[0].line(0).used.width;
    let packed = fit_buttons(
        &BUTTON_ROW,
        &mut labels,
        ButtonAlignment::Left,
        368.,
        false,
        |_| BUTTON_STYLE,
    );
    assert!(packed.attachments[0].width > prefix);
    for (index, (original, expected)) in titles.into_iter().enumerate() {
        let label = &mut labels[index];
        assert_eq!(label.text().len(), original.encode_utf16().count());
        let mut steps = Vec::new();
        let drawn = label.used().unwrap();
        label
            .draw(drawn, 1., Point::default(), &[], &[], &mut steps)
            .unwrap();
        let [HostTextStep::Letters(letters)] = steps.as_slice() else {
            panic!("{steps:?}")
        };
        assert_eq!(letters.text, expected);
        assert_eq!(letters.x, 0.);
        assert_eq!(packed.frames[index].width, drawn.width + 14.);
        assert!(!packed.attachments[index].truncated);
    }
}

#[test]
fn a_button_keeps_fractional_emoji_spaces_while_textkit_rounds_each_attachment() {
    let mut label = button_label("Go");
    let field = Settings {
        one_line: true,
        ..settings(354.)
    };
    let emoji = Arc::new(Style {
        font: label.settings().plain.clone(),
        attachment: Some(Attachment {
            width: 16.75,
            height: 16.,
            offset: 0.,
        }),
        ..Style::default()
    });
    label.replace(0..0, &[0xfffc; 2], [(1, emoji.clone()), (1, emoji)]);
    for _ in 0..2 {
        label.set(field.clone());
        let ordinary = label.used().unwrap();
        assert_eq!((label.glyph(1).x, label.glyph(2).x), (16., 32.));
        let packed = fit_buttons(
            &BUTTON_ROW,
            std::slice::from_mut(&mut label),
            ButtonAlignment::Left,
            368.,
            false,
            |_| BUTTON_STYLE,
        );
        assert_eq!(label.settings(), &field);
        let mut steps = Vec::new();
        let drawn = label.used().unwrap();
        label
            .draw(drawn, 1., Point::default(), &[], &[], &mut steps)
            .unwrap();
        let [HostTextStep::Letters(word)] = steps.as_slice() else {
            panic!("{steps:?}")
        };
        assert_eq!(word.text, "Go");
        assert_eq!((label.glyph(1).x, label.glyph(2).x), (16.75, 33.5));
        assert_eq!(word.x, 33.5);
        assert_eq!(packed.frames[0].width, ordinary.width + 1.5 + 14.);
    }
}

#[test]
fn a_button_measures_and_draws_its_ellipsis_in_the_last_style() {
    let head = Arc::new(Style {
        font: settings(368.).plain,
        color: Some([1., 0., 0., 1.]),
        ..Style::default()
    });
    let tail = Arc::new(Style {
        font: Arc::new(Font {
            size: 36.,
            ascender: 24.,
            descender: -6.,
            ..Font::default()
        }),
        kern: 1.25,
        color: Some([0., 0., 1., 1.]),
        ..Style::default()
    });
    let title = |text: &str, end: Arc<Style>| {
        let mut label = Layout::new(settings(368.));
        let units = text.encode_utf16().collect::<Vec<_>>();
        label.replace(0..0, &units, [(units.len() - 1, head.clone()), (1, end)]);
        label
    };
    let expected = title("aa…", tail.clone()).used().unwrap();
    let emoji = Arc::new(Style {
        attachment: Some(Attachment {
            width: 30.,
            height: 30.,
            offset: 6.,
        }),
        ..(*tail).clone()
    });
    let draw = |label: &mut Layout| {
        let mut steps = Vec::new();
        let area = label.used().unwrap();
        label
            .draw(area, 1., Point::default(), &[], &[], &mut steps)
            .unwrap();
        steps
    };
    for mut label in [
        title("aaaaaaa", tail.clone()),
        title("aaaaaa\u{fffc}", emoji),
    ] {
        let packed = fit_buttons(
            &BUTTON_ROW,
            std::slice::from_mut(&mut label),
            ButtonAlignment::Left,
            expected.width + 2. * BUTTON_ROW.minimum_padding + 0.5,
            false,
            |_| BUTTON_STYLE,
        );
        let fit = &packed.attachments[0];
        assert!(fit.truncated);
        assert_eq!(fit.visible, 2);
        assert_eq!(fit.width, expected.width);
        assert_eq!(label.used(), Some(expected));
        let steps = draw(&mut label);
        let [HostTextStep::Letters(prefix), HostTextStep::Letters(mark)] = steps.as_slice() else {
            panic!("{steps:?}")
        };
        assert_eq!(prefix.text, "aa");
        assert_eq!(prefix.color, head.color);
        assert_eq!(mark.text, "…");
        assert_eq!(mark.font.size, tail.font.size);
        assert_eq!(mark.kern, tail.kern);
        assert_eq!(mark.color, tail.color);
        label.set(label.settings().clone());
        let ordinary = draw(&mut label);
        let Some(HostTextStep::Letters(mark)) = ordinary.last() else {
            panic!("{ordinary:?}")
        };
        assert_eq!(mark.text, "…");
        assert_eq!(mark.font.size, head.font.size);
        assert_eq!(mark.kern, head.kern);
        assert_eq!(mark.color, head.color);
    }
}
