//! The cases recorded from the Swift editor, in `tests/recorded`, and the positions of every kind of block.

mod format;

use format::{Format, field, integer, list, optional, parse, string};
use loom_compiler::Value;
use loom_editor_blocks::*;
use std::collections::HashMap;

struct State {
    command: Value,
    document: Document,
    anchor: usize,
    head: usize,
    composing: bool,
}

fn states(case: &str) -> Vec<(String, State)> {
    let mut format = Format::default();
    let mut blocks: HashMap<(String, String), Value> = HashMap::new();
    let lines = case.lines().map(|line| {
        let step = parse(line);
        let doc = string(field(&step, "doc")).to_string();
        for block in list(field(&step, "changed")) {
            let id = string(field(field(block, "value"), "id"));
            blocks.insert((doc.clone(), id.into()), block.clone());
        }
        let recorded: Vec<Value> = list(field(&step, "order"))
            .iter()
            .map(|id| blocks[&(doc.clone(), string(id).to_string())].clone())
            .collect();
        let document =
            Document { blocks: format.read_blocks(&Value::list(recorded.clone())), direction: Direction::Auto };
        for (block, value) in document.blocks.iter().zip(&recorded) {
            assert_eq!(&format.write(block), value, "{line}");
        }
        if let Some(copied) = optional(&step, "pasteboard")
            && let Some(rich @ Value::Record(_)) = optional(copied, "rich")
            && let Some(fragment) = optional(rich, "blocks")
        {
            for value in list(fragment) {
                let block = format.read(value);
                assert_eq!(&format.write(&block), value);
            }
        }
        let anchor = integer(field(&step, "anchor"));
        let head = integer(field(&step, "head"));
        let composing = optional(&step, "marked").is_some();
        (doc, State { command: field(&step, "command").clone(), document, anchor, head, composing })
    });
    lines.collect()
}

fn cases() -> Vec<(String, Vec<(String, State)>)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    paths
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, states(&std::fs::read_to_string(&path).unwrap()))
        })
        .collect()
}

fn assert_round_trips(document: &Document, name: &str) {
    let mut texts = 0;
    for region in document.regions() {
        for offset in 0..=region.length {
            let position = document.position(region.id, region.field, offset).unwrap();
            assert_eq!(position, region.start + offset, "{name}");
            assert_eq!(document.locate(position), Some((region, offset)), "{name}");
        }
        assert_eq!(document.position(region.id, region.field, region.length + 1), None, "{name}");
        texts += region.length + 1;
    }
    let found = (0..=document.size()).filter(|position| document.locate(*position).is_some()).count();
    assert_eq!(found, texts, "{name}: texts share no position");
}

#[test]
fn every_recorded_document_reads_writes_and_places_its_carets() {
    for (name, states) in cases() {
        for (step, (_, state)) in states.iter().enumerate() {
            let step = format!("{name}, step {step}");
            assert_round_trips(&state.document, &step);
            for position in [state.anchor, state.head] {
                assert!(position <= state.document.size(), "{step}: {position} is past the end");
                if let Some((start, block)) = state.document.block_at(position) {
                    assert!(position - start < block.node_size(), "{step}: {position}");
                }
            }
        }
    }
}

fn text_of(document: &Document, id: &BlockId, field: Field) -> String {
    let runs = match (&document.block(id).expect("the block").kind, field) {
        (Kind::Paragraph(paragraph), _) => &paragraph.runs,
        (Kind::Code { language, .. }, Field::Language) => return language.clone().unwrap_or_default(),
        (Kind::Code { runs, .. }, _) | (Kind::PullQuote { runs, .. }, Field::Text) => runs,
        (Kind::PullQuote { author, .. }, _) => author,
        (Kind::Details { title, .. }, _) => title,
        (Kind::Media(media), _) => &media.caption,
        (Kind::Group(group), _) => &group.caption,
        _ => panic!("no text"),
    };
    runs.iter().map(|run| run.text.as_str()).collect()
}

#[test]
fn recorded_typing_stays_in_its_text() {
    let mut typed = 0;
    for (name, states) in cases() {
        let mut before: HashMap<&str, &State> = HashMap::new();
        for (doc, state) in &states {
            if let Some(last) = before.insert(doc, state)
                && optional(&state.command, "do").map(string) == Some("insertText")
                && last.anchor == last.head
                && !last.composing
                && let Some((region, offset)) = last.document.locate(last.head)
            {
                let added = string(field(&state.command, "text")).encode_utf16().count();
                let expected = state.document.position(region.id, region.field, offset + added);
                assert_eq!(expected, Some(state.head), "{name}: {region:?}");
                let text: Vec<u16> = text_of(&state.document, region.id, region.field).encode_utf16().collect();
                let found = String::from_utf16_lossy(&text[offset..offset + added]);
                assert_eq!(found, string(field(&state.command, "text")), "{name}: {region:?}");
                typed += 1;
            }
        }
    }
    assert!(typed > 0);
}

fn run(text: &str) -> Vec<Run> {
    vec![Run { text: text.into(), attribute: Attribute::default() }]
}

fn block(id: &str, kind: Kind) -> Block {
    Block { id: BlockId(id.into()), kind }
}

fn paragraph(id: &str, text: &str) -> Block {
    block(id, Kind::Paragraph(Paragraph { runs: run(text), ..Paragraph::default() }))
}

fn every_kind() -> Document {
    let cell = |id: &str, block: Block| Cell {
        id: BlockId(id.into()),
        blocks: vec![block],
        background: Some(Color { red: 0.5, green: 0., blue: 1., alpha: 1. }),
        alignment: Alignment::Center,
        vertical_alignment: VerticalAlignment::Top,
        header: false,
        column_span: 1,
        row_span: 1,
    };
    let row = |id: &str, cells| Row { id: BlockId(id.into()), height: None, cells };
    let media = Media {
        kind: MediaKind::Image,
        media_id: "m1".into(),
        display_width: Some(120.5),
        height: Some(80.),
        caption: run("cap"),
        spoiler: true,
    };
    let group = Group {
        kind: GroupKind::Slideshow,
        media_ids: vec!["m2".into(), "m3".into()],
        caption: Vec::new(),
        spoilers: vec![false, true],
    };
    let children = |id| vec![paragraph(id, "in")];
    let blocks = vec![
        paragraph("p", "a👍"),
        block("code", Kind::Code { language: Some("rs".into()), runs: run("fn") }),
        block("pull", Kind::PullQuote { runs: run("say"), author: run("me") }),
        block("empty", Kind::PullQuote { runs: Vec::new(), author: Vec::new() }),
        block("quote", Kind::Quote { children: children("quoted"), collapsed: false }),
        block("folded", Kind::Quote { children: children("hidden"), collapsed: true }),
        block("open", Kind::Details { title: run("t"), children: children("shown"), expanded: true }),
        block("closed", Kind::Details { title: run("t"), children: children("shut"), expanded: false }),
        block(
            "table",
            Kind::Table(Table {
                column_widths: vec![120., 90.5],
                rows: vec![
                    row("r1", vec![cell("a", paragraph("a1", "x")), cell("b", paragraph("b1", "yz"))]),
                    row("r2", vec![cell("c", paragraph("c1", "")), cell("d", paragraph("d1", "w"))]),
                ],
                compact: false,
                bordered: true,
            }),
        ),
        block("buttons", Kind::Buttons { buttons: vec![0, 0], alignment: ButtonAlignment::Center }),
        block("none", Kind::Buttons { buttons: Vec::new(), alignment: ButtonAlignment::Justify }),
        block("media", Kind::Media(media)),
        block("group", Kind::Group(group)),
        paragraph("last", ""),
    ];
    Document { blocks, direction: Direction::Auto }
}

#[test]
fn every_kind_of_block_takes_the_places_of_its_swift_box() {
    let document = every_kind();
    let starts: Vec<usize> = document.node_starts().map(|(start, _)| start).collect();
    assert_eq!(starts, [1, 6, 16, 25, 27, 33, 36, 45, 50, 76, 80, 83, 91, 96]);
    assert_eq!(document.size(), 97);
    let texts: Vec<_> = document.regions().iter().map(|r| (r.id.0.as_str(), r.field, r.start, r.length)).collect();
    use Field::{Author, Language, Text, Title};
    assert_eq!(
        texts,
        [
            ("p", Text, 1, 3),
            ("code", Language, 7, 2),
            ("code", Text, 11, 2),
            ("pull", Text, 16, 3),
            ("pull", Author, 21, 2),
            ("empty", Text, 25, 0),
            ("quoted", Text, 28, 2),
            ("open", Title, 37, 1),
            ("shown", Text, 40, 2),
            ("closed", Title, 46, 1),
            ("a1", Text, 53, 1),
            ("b1", Text, 58, 2),
            ("c1", Text, 66, 0),
            ("d1", Text, 70, 1),
            ("media", Text, 85, 3),
            ("group", Text, 93, 0),
            ("last", Text, 96, 0),
        ]
    );
    assert_round_trips(&document, "every kind");
    assert_eq!(document.block(&BlockId("d1".into())).map(Block::node_size), Some(3));
    assert_eq!(document.block_at(0), None);
}

#[test]
fn every_kind_of_block_reads_back_what_was_written() {
    let mut format = Format::default();
    let paragraph_with = |attributes: &str| {
        parse(&format!(
            r#"{{"type":"paragraph","value":{{"id":"l","style":"heading2","list":{{"marker":"checklist","level":2,
            "checked":true}},"paragraph":{{"alignment":"right","firstLineIndent":1.5,"headIndent":2,
            "lineHeightMultiple":1,"paragraphSpacingAfter":0,"paragraphSpacingBefore":0}},
            "runs":[{{"attributes":{attributes},"text":"go"}}]}}}}"#
        ))
    };
    let marks = |block: &Block| match &block.kind {
        Kind::Paragraph(paragraph) => paragraph.runs[0].attribute,
        _ => panic!("a paragraph"),
    };
    let plain = format.read(&paragraph_with("{}"));
    assert_eq!(marks(&plain), Attribute::default());
    let link = format.read(&paragraph_with(r#"{"link":"https://t.me","inlineCode":false}"#));
    assert_eq!(marks(&link), Attribute { number: 1, indivisible: false, code: false, link: true });
    let emoji = format.read(&paragraph_with(r#"{"emoji":{"id":"1"},"inlineCode":true}"#));
    assert_eq!(marks(&emoji), Attribute { number: 2, indivisible: true, code: true, link: false });
    for block in every_kind().blocks.iter().chain([&plain, &link, &emoji]) {
        let written = format.write(block);
        assert_eq!(&format.read(&written), block, "{}", block.id.0);
        let again = format.read(&written);
        assert_eq!(format.write(&again), written);
    }
}
