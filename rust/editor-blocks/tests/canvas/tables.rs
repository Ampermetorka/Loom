use super::*;

fn row(index: usize, cells: &[(&str, &str)]) -> Row {
    let cells = cells.iter().map(|(id, text)| cell_block(id, text, 1, 1)).collect();
    Row { id: BlockId(format!("r{index}")), height: None, cells }
}

fn grid_block(id: &str, width: f64, rows: Vec<Row>) -> Block {
    let column_widths = vec![width; rows[0].cells.len()];
    block(id, Kind::Table(Table { column_widths, rows, compact: false, bordered: true }))
}

fn sample(two_rows: bool) -> Block {
    let mut rows = vec![row(0, &[("a", "Alpha"), ("b", "Beta")])];
    if two_rows {
        rows.push(row(1, &[("c", "Gamma"), ("d", "Delta")]));
    }
    grid_block("t", 120., rows)
}

fn surrounded(table: Block) -> Editor {
    editor(vec![paragraph("top", "Top"), table, paragraph("bot", "Bot")], 0, 0)
}

fn at(view: &Editor, id: &str, offset: usize) -> usize {
    view.document().position(&BlockId(id.into()), Field::Text, offset).unwrap()
}

fn select(view: &mut Editor, id: &str, offset: usize) {
    let head = at(view, id, offset);
    view.execute(Command::Select { anchor: head, head });
}

fn image(caption: &str) -> Block {
    block(
        "img",
        Kind::Media(Media {
            kind: MediaKind::Image,
            media_id: "x".into(),
            display_width: None,
            height: None,
            caption: run(caption),
            spoiler: false,
        }),
    )
}

#[test]
fn cell_typing_undo_grapheme_deletion_split_and_merge() {
    let mut view = editor(vec![sample(false)], 4, 4);
    select(&mut view, "ap", 5);
    view.execute(Command::InsertText("!".into()));
    assert_state(&view, "table('Alpha!'|'Beta')", 10);
    view.execute(Command::Undo);
    assert_eq!(view.document().blocks, [sample(false)]);
    select(&mut view, "ap", 0);
    view.execute(Command::InsertText("🤝🏽".into()));
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Alpha'|'Beta')", 4);

    select(&mut view, "ap", 2);
    view.execute(Command::InsertNewline);
    assert_state(&view, "table('Al' 'pha'|'Beta')", 8);
    assert_eq!(view.document().size(), 23);
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Alpha'|'Beta')", 6);

    select(&mut view, "ap", 2);
    view.execute(Command::InsertNewline);
    let regions = view.document().regions();
    assert_eq!(regions[0].id.0, "ap");
    view.execute(Command::Select { anchor: regions[0].start + 1, head: regions[1].start + 1 });
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Aha'|'Beta')", 5);

    let mut view = editor(vec![sample(false)], 5, 8);
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Aa'|'Beta')", 5);
}

#[test]
fn cell_deletions_across_blocks_empty_cells_and_rows() {
    for reversed in [false, true] {
        let mut view = surrounded(sample(false));
        let start = at(&view, "bp", 2);
        let end = at(&view, "bot", 1);
        let (anchor, head) = if reversed { (end, start) } else { (start, end) };
        view.execute(Command::Select { anchor, head });
        view.execute(Command::DeleteBackward);
        assert_state(&view, "'Top' table('Alpha'|'Be') 'ot'", start);
    }

    for (second, offset, typed, expected) in
        [("", 0, "X", "table('X'|'')"), ("", 0, "", "table(''|'')"), ("Beta", 2, "X", "table('X'|'ta')")]
    {
        let grid = grid_block("t", 120., vec![row(0, &[("a", ""), ("b", second)])]);
        let mut view = editor(vec![grid], 4, 8 + offset);
        view.execute(if typed.is_empty() { Command::DeleteBackward } else { Command::InsertText(typed.into()) });
        assert_state(&view, expected, 4 + typed.len());
    }
    let mut view = editor(vec![sample(true)], 0, 0);
    view.execute(Command::Select { anchor: at(&view, "ap", 2), head: at(&view, "dp", 2) });
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Al'|''|''|'lta')", 6);
    assert_eq!(view.document().size(), 27);
}

#[test]
fn cell_backspace_steps_to_the_previous_cell_text_or_caption() {
    let mut view = editor(vec![sample(false)], 4, 4);
    view.execute(Command::DeleteBackward);
    assert_eq!(view.selection(), (4, 4));
    select(&mut view, "bp", 0);
    view.execute(Command::DeleteBackward);
    assert_state(&view, "table('Alpha'|'Beta')", 9);
    assert_eq!(view.document().size(), 21);

    let mut view = surrounded(sample(true));
    let size = view.document().size();
    for (from, to, offset) in [("cp", "bp", 4), ("ap", "top", 3), ("bot", "dp", 5)] {
        select(&mut view, from, 0);
        view.execute(Command::DeleteBackward);
        assert_eq!(view.document().size(), size);
        assert_eq!(view.selection().1, at(&view, to, offset));
        assert!(view.document().locate(view.selection().1).is_some());
    }
    view.execute(Command::InsertText("X".into()));
    assert_eq!(shape(&view.document().blocks), "'Top' table('Alpha'|'Beta'|'Gamma'|'DeltaX') 'Bot'");

    let mut view = editor(vec![image("Cap"), sample(false)], 0, 0);
    select(&mut view, "ap", 0);
    view.execute(Command::DeleteBackward);
    assert_eq!(view.selection().1, at(&view, "img", 3));
}

#[test]
fn cell_tab_stops_at_the_last_cell_or_exits_to_the_next_block() {
    let mut view = editor(vec![sample(false)], 0, 0);
    for (from, backwards, expected) in [("ap", false, 13), ("bp", true, 4), ("bp", false, 14)] {
        select(&mut view, from, 1);
        view.execute(Command::Tab { backwards });
        assert_eq!(view.selection().1, expected);
    }
    let next_table = grid_block("t2", 140., vec![row(1, &[("c", "Gamma"), ("d", "Delta")])]);
    for (next, expected) in [(paragraph("after", "After"), 22), (image(""), 22), (next_table, 25)] {
        let mut first = sample(false);
        if matches!(next.kind, Kind::Table(_)) {
            first.id = BlockId("t1".into());
        }
        let mut view = editor(vec![first, next], 14, 14);
        view.execute(Command::Tab { backwards: false });
        assert_eq!(view.selection().1, expected);
        let Kind::Table(grid) = &view.document().blocks[0].kind else { panic!() };
        assert_eq!(grid.rows.len(), 1);
    }
}

#[test]
fn cell_boundary_deletions_and_typing_at_document_edges() {
    for (anchor, head, expected) in [(2, 11, "'T' table('pha'|'Beta') 'Bot'"), (0, 31, "''"), (2, 28, "'Tot'")] {
        let mut view = surrounded(sample(false));
        view.execute(Command::Select { anchor, head });
        view.execute(Command::DeleteBackward);
        assert_eq!(shape(&view.document().blocks), expected);
    }
    let mut first = editor(vec![sample(false), paragraph("bot", "Bot")], 0, 0);
    first.execute(Command::InsertText("X".into()));
    assert_eq!(shape(&first.document().blocks), "table('XAlpha'|'Beta') 'Bot'");
    let mut last = editor(vec![paragraph("top", "Top"), sample(false)], 26, 26);
    last.execute(Command::InsertText("Y".into()));
    assert_eq!(shape(&last.document().blocks), "'Top' table('Alpha'|'YBeta')");
}

fn roster() -> Editor {
    let mut header = row(0, &[("a", "Name"), ("b", "Role")]);
    for cell in &mut header.cells {
        cell.header = true;
    }
    surrounded(grid_block("t", 120., vec![header, row(1, &[("c", "Ada"), ("d", "Eng")])]))
}

fn only_table(view: &Editor) -> &Table {
    let mut grids = view.document().blocks.iter().filter_map(|block| match &block.kind {
        Kind::Table(grid) => Some(grid),
        _ => None,
    });
    let grid = grids.next().unwrap();
    assert!(grids.next().is_none());
    grid
}

#[test]
fn row_and_column_commands_keep_header_caret_and_spans() {
    let mut view = roster();
    select(&mut view, "cp", 0);
    view.execute(Command::InsertRow { above: false });
    let grid = only_table(&view);
    assert_eq!(grid.rows.len(), 3);
    assert!(grid.rows[2].cells.iter().all(|cell| !cell.header));
    assert_eq!(view.selection().1, view.document().regions()[5].start);
    assert_eq!(view.document().size(), 56);
    view.execute(Command::Undo);
    assert_eq!(view.document(), roster().document());
    select(&mut view, "ap", 0);
    view.execute(Command::InsertRow { above: true });
    let grid = only_table(&view);
    assert_eq!(grid.rows.len(), 3);
    assert!(grid.rows[0].cells.iter().all(|cell| cell.header));
    assert!(grid.rows[1].cells.iter().all(|cell| !cell.header));

    for (id, size) in [("cp", 30), ("ap", 28)] {
        let mut view = roster();
        select(&mut view, id, 0);
        view.execute(Command::DeleteRows);
        let grid = only_table(&view);
        assert_eq!(grid.rows.len(), 1);
        assert!(grid.rows[0].cells.iter().all(|cell| cell.header));
        assert_eq!(view.document().size(), size);
    }
    for (id, left) in [("cp", false), ("dp", true)] {
        let mut view = roster();
        select(&mut view, id, 0);
        view.execute(Command::InsertColumn { left });
        assert_eq!(only_table(&view).column_widths.len(), 3);
        assert_eq!(view.selection().1, view.document().regions()[5].start);
        assert_eq!(view.document().size(), 54);
    }
    let mut view = roster();
    for id in ["cp", "dp"] {
        select(&mut view, id, 0);
        view.execute(Command::DeleteColumns);
        assert_eq!(only_table(&view).column_widths.len(), 1);
        assert_eq!(view.document().size(), 31);
    }
}

#[test]
fn inserting_a_table_splits_or_replaces_text_and_rejects_a_cell_or_media_gap() {
    let insert = Command::InsertTable { rows: 2, columns: 2 };
    let mut view = editor(vec![paragraph("p", "Hello")], 6, 6);
    view.execute(insert.clone());
    let grid = only_table(&view);
    assert_eq!((grid.rows.len(), grid.column_widths.len()), (2, 2));
    assert!(grid.compact && grid.bordered);
    assert!(grid.rows[0].cells.iter().all(|cell| cell.header));
    let caret = view.document().locate(view.selection().1).unwrap().0;
    assert_eq!(caret.id, &grid.rows[0].cells[0].blocks[0].id);
    assert_eq!(view.document().size(), 29);
    view.execute(Command::Undo);
    assert_eq!(view.document().blocks, [paragraph("p", "Hello")]);

    for (anchor, head, expected) in [
        (1, 1, "table(''|''|''|'') 'Hello'"),
        (3, 3, "'He' table(''|''|''|'') 'llo'"),
        (3, 6, "'He' table(''|''|''|'')"),
    ] {
        let mut view = editor(vec![paragraph("p", "Hello")], anchor, head);
        view.execute(insert.clone());
        assert_eq!(shape(&view.document().blocks), expected);
    }
    let mut view = roster();
    select(&mut view, "ap", 0);
    view.execute(insert.clone());
    assert_eq!(view.document(), roster().document());
    assert!(!view.can_undo());
    let mut view = editor(vec![paragraph("p", "Hi"), image("")], 5, 5);
    let before = view.document().clone();
    view.execute(insert);
    assert_eq!(view.document(), &before);
}
