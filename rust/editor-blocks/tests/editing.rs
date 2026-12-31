//! The paths of the commands that no recorded case takes, with what the Swift code does on them.

use loom_editor_blocks::*;

fn run(text: &str) -> Vec<Run> {
    match text {
        "" => Vec::new(),
        text => vec![Run { text: text.into(), number: 0 }],
    }
}

fn block(id: &str, kind: Kind) -> Block {
    Block { id: BlockId(id.into()), kind }
}

fn paragraph(id: &str, text: &str) -> Block {
    block(id, Kind::Paragraph(Paragraph { runs: run(text), ..Paragraph::default() }))
}

fn item(id: &str, text: &str, level: u32) -> Block {
    let list = Some(List { marker: Marker::Bullet, level, checked: None });
    block(id, Kind::Paragraph(Paragraph { runs: run(text), list, ..Paragraph::default() }))
}

fn quote(children: Vec<Block>) -> Block {
    block("quote", Kind::Quote { children, collapsed: false })
}

fn table(cells: [&str; 2]) -> Block {
    let cell = |id: &str, text: &str| Cell {
        id: BlockId(id.into()),
        blocks: vec![paragraph(&format!("{id}p"), text)],
        background: None,
        alignment: Alignment::Center,
        vertical_alignment: VerticalAlignment::Top,
        header: false,
        column_span: 1,
        row_span: 1,
    };
    let row = Row { id: BlockId("row".into()), height: None, cells: vec![cell("a", cells[0]), cell("b", cells[1])] };
    let table = Table { column_widths: vec![120., 120.], rows: vec![row], compact: false, bordered: true };
    block("table", Kind::Table(table))
}

fn editor(blocks: Vec<Block>, anchor: usize, head: usize) -> Editor {
    let mut editor = Editor::new(Numbers::default(), Document { blocks, direction: Direction::Auto });
    editor.execute(Command::Select { anchor, head });
    editor
}

/// Each block as one word: its text, and what holds other blocks around theirs.
fn shape(blocks: &[Block]) -> String {
    let words = blocks.iter().map(|block| {
        let text = |runs: &[Run]| runs.iter().map(|run| run.text.replace('\n', "/")).collect::<String>();
        match &block.kind {
            Kind::Paragraph(paragraph) => match paragraph.list {
                Some(list) => format!("-{}{}", list.level, text(&paragraph.runs)),
                None => format!("'{}'", text(&paragraph.runs)),
            },
            Kind::Quote { children, .. } => format!("quote({})", shape(children)),
            Kind::Table(table) => {
                let cells = table.rows.iter().flat_map(|row| &row.cells).map(|cell| shape(&cell.blocks));
                format!("table({})", cells.collect::<Vec<_>>().join("|"))
            }
            Kind::Code { language, runs } => {
                format!("code:{}:'{}'", language.as_deref().unwrap_or(""), text(runs))
            }
            Kind::PullQuote { runs, author } => format!("pull('{}','{}')", text(runs), text(author)),
            Kind::Buttons { buttons, .. } => format!("buttons{}", buttons.len()),
            Kind::Media(media) => format!("media('{}')", text(&media.caption)),
            _ => "other".into(),
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn assert_state(editor: &Editor, blocks: &str, caret: usize) {
    assert_eq!(shape(&editor.document().blocks), blocks);
    assert_eq!(editor.selection(), (caret, caret), "{blocks}");
}

#[test]
fn typing_in_one_place_is_one_step_and_a_step_elsewhere_is_its_own() {
    let mut editor = editor(vec![paragraph("p", "ab"), paragraph("q", "")], 3, 3);
    for letter in ["c", "d"] {
        editor.execute(Command::InsertText(letter.into()));
    }
    editor.execute(Command::Select { anchor: 1, head: 1 });
    editor.execute(Command::InsertText("x".into()));
    assert_state(&editor, "'xabcd' ''", 2);
    editor.execute(Command::Undo);
    assert_state(&editor, "'abcd' ''", 1);
    assert!(editor.can_redo());
    editor.execute(Command::Undo);
    assert_state(&editor, "'ab' ''", 3);
    assert!(!editor.can_undo());
    editor.execute(Command::Redo);
    editor.execute(Command::Redo);
    assert_state(&editor, "'xabcd' ''", 2);
    assert!(!editor.can_redo());
    editor.execute(Command::InsertText("z".into()));
    editor.execute(Command::Undo);
    editor.execute(Command::InsertText("y".into()));
    assert!(!editor.can_redo());
}

#[test]
fn a_hundred_steps_are_kept() {
    let mut editor = editor(vec![paragraph("p", "")], 1, 1);
    for _ in 0..105 {
        editor.execute(Command::InsertText("\n".into()));
    }
    let mut steps = 0;
    while editor.can_undo() {
        editor.execute(Command::Undo);
        steps += 1;
    }
    assert_eq!((steps, shape(&editor.document().blocks)), (100, "'/////'".into()));
}

#[test]
fn a_selection_across_cells_clears_each_and_types_into_the_first() {
    // The texts of the cells start at 4 and 11.
    let mut editor = editor(vec![table(["one", "two"])], 5, 12);
    editor.execute(Command::InsertText("X".into()));
    assert_state(&editor, "table('oX'|'wo')", 6);
    editor.execute(Command::Undo);
    assert_eq!(editor.selection(), (5, 12));
    assert_eq!(shape(&editor.document().blocks), "table('one'|'two')");
}

#[test]
fn a_covered_table_goes_with_the_selection() {
    let mut editor = editor(vec![paragraph("p", "ab"), table(["c", "d"]), paragraph("q", "ef")], 2, 20);
    editor.execute(Command::InsertText("-".into()));
    assert_eq!(shape(&editor.document().blocks), "'a-f'");
}

#[test]
fn a_selection_from_text_into_a_quote_keeps_the_quote() {
    let mut editor = editor(vec![paragraph("p", "ab"), quote(vec![paragraph("c", "cd")])], 2, 7);
    editor.execute(Command::InsertText("-".into()));
    assert_state(&editor, "'a-' quote('d')", 3);
}

/// Key presses in any order at any place: nothing panics, the selection stays inside, and undo brings back
/// every document it came from.
#[test]
fn any_order_of_key_presses_stays_whole_and_undoes() {
    let code = block("code", Kind::Code { language: Some("rs".into()), runs: run("x\n") });
    let pull = block("pull", Kind::PullQuote { runs: run("say"), author: run("me") });
    let row = block("row", Kind::Buttons { buttons: vec![0, 0], alignment: ButtonAlignment::Justify });
    let media = Media {
        kind: MediaKind::Image,
        media_id: "m".into(),
        display_width: None,
        height: None,
        caption: run("cap"),
        spoiler: false,
    };
    let mut folded = quote(vec![paragraph("hidden", "h")]);
    folded.id = BlockId("folded".into());
    let Kind::Quote { collapsed, .. } = &mut folded.kind else { panic!("a quote") };
    *collapsed = true;
    let start = vec![
        paragraph("p", "a👍 b"),
        item("i", "one", 1),
        quote(vec![paragraph("c", "in"), paragraph("d", "")]),
        code,
        table(["a", ""]),
        pull,
        row,
        block("media", Kind::Media(media)),
        folded,
        paragraph("last", "end"),
    ];
    let mut seed = 1_u64;
    let mut next = move |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % below
    };
    for round in 0..500 {
        let mut editor = editor(start.clone(), 0, 0);
        let before = editor.document().clone();
        for _ in 0..40 {
            let size = editor.document().size();
            let anchor = next(size + 1);
            let head = if next(3) == 0 { next(size + 1) } else { anchor };
            let command = match next(8) {
                0..=2 => Command::Select { anchor, head },
                3 => Command::InsertText("z".into()),
                4 => Command::InsertText(String::new()),
                5 => Command::InsertText("\n".into()),
                6 => Command::Undo,
                _ => Command::Redo,
            };
            editor.execute(command);
            let (anchor, head) = editor.selection();
            assert!(anchor.max(head) <= editor.document().size(), "round {round}");
        }
        while editor.can_undo() {
            editor.execute(Command::Undo);
        }
        assert_eq!(editor.document(), &before, "round {round}");
    }
}
