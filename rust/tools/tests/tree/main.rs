#![forbid(unsafe_code)]
use loom_tools::{
    Value, json,
    protocol::Fields,
    runner::{Fonts, drive::tree},
};
use std::{fs, path::Path};

const SWIFT: &str = include_str!("swift.txt");

#[test]
fn every_answer_is_the_one_of_swift() {
    let pages = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tree");
    let cases: Vec<_> = SWIFT.split("=== ").skip(1).collect();
    assert_eq!(cases.len(), 18);
    for case in cases {
        let (words, expected) = case.split_once('\n').unwrap();
        let mut words: Vec<_> = words.trim_end().split('|').map(str::to_owned).collect();
        words[0] = pages.join(&words[0]).to_str().unwrap().to_owned();
        let answer = tree(&words, Fonts::Fixed).unwrap_or_else(|reason| format!("error: {reason}"));
        assert!(
            answer.lines().eq(expected.lines()),
            "{words:?}\n{answer}\n{expected}"
        );
    }
}

#[test]
fn tree_width_must_be_finite_and_in_the_inclusive_range() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tree/page.loom");
    let page = file.to_str().unwrap();
    for width in ["NaN", "inf", "4097"] {
        let args = [page, "--width", width].map(str::to_owned);
        assert_eq!(
            tree(&args, Fonts::Fixed).unwrap_err(),
            "width must be 1...4096"
        );
    }
    for width in ["1", "4096"] {
        let args = [page, "--width", width, "--element", "title", "--json"].map(str::to_owned);
        let answer = json::parse(&tree(&args, Fonts::Fixed).unwrap()).unwrap();
        let rows = answer.field("elements").as_list().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].string("id"), Some("title"));
    }
}

#[test]
fn a_question_about_a_loop_returns_only_its_first_element() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tree/inks.loom");
    let mut words = vec![
        file.to_str().unwrap().to_owned(),
        "--element".into(),
        "@0.0".into(),
        "--json".into(),
    ];
    let inspect = |words: &[String]| json::parse(&tree(words, Fonts::Fixed).unwrap()).unwrap();
    let all = inspect(&words);
    assert_eq!(all.field("elements").as_list().unwrap().len(), 15);

    words.extend(["--question".into(), "color".into()]);
    let answer = inspect(&words);
    let rows = answer.field("elements").as_list().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].string("path"), Some("@0.0.0.0"));
    assert!(rows[0].string("why").is_some());
}

#[test]
fn a_grid_keeps_the_rows_of_the_scroll_in_its_tree() {
    let folder = std::env::temp_dir().join(format!("loom-tree-grid-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("tiles.loom");
    let grid = r#"ScrollView {
        LazyGrid(columns: 3, spacing: 0) {
            for i in range(0, 200) key i { Rect().frame(width: 50, height: 40).id("tile-\(i)") }
        }
    }.id("page")"#;
    let mock = r#"{"scenarios":{"middle":{"actions":[{"scroll":1200}]}}}"#;
    fs::write(&file, grid).unwrap();
    fs::write(file.with_extension("mock.json"), mock).unwrap();
    for (scenario, built, visible) in [("default", 60, 0..54), ("middle", 171, 90..144)] {
        let words = [
            file.to_str().unwrap(),
            "--json",
            "--tokens",
            "64000",
            "--scenario",
            scenario,
        ]
        .map(str::to_owned);
        let answer = json::parse(&tree(&words, Fonts::Fixed).unwrap()).unwrap();
        let rows = answer.field("elements").as_list().unwrap();
        let tiles: Vec<_> = rows
            .iter()
            .filter(|row| row.string("kind") == Some("rect"))
            .collect();
        assert_eq!(tiles.len(), built);
        for (i, tile) in tiles.iter().enumerate() {
            assert_eq!(tile.string("id").unwrap(), format!("tile-{i}"));
            assert_eq!(
                tile.field("visible"),
                &Value::Bool(visible.contains(&i)),
                "tile {i}"
            );
        }
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_long_text_is_cut_after_256_characters() {
    let folder = std::env::temp_dir().join(format!("loom-tree-long-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("long.loom");
    let family = "👩‍👩‍👧";
    fs::write(&file, format!("Text(\"{}\")", family.repeat(300))).unwrap();
    let words = [file.to_str().unwrap(), "--json", "--tokens", "64000"].map(str::to_owned);
    let answer = json::parse(&tree(&words, Fonts::Fixed).unwrap()).unwrap();
    fs::remove_dir_all(folder).unwrap();
    let rows = answer.field("elements").as_list().unwrap();
    let texts: Vec<_> = rows
        .iter()
        .filter_map(|row: &Value| row.string("text"))
        .collect();
    assert_eq!(texts, [family.repeat(256)]);
}

#[test]
fn fields_and_pickers_report_tappable_like_screen_interactive() {
    let folder = std::env::temp_dir().join(format!("loom-tree-fields-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("controls.loom");
    let source = r##"state text = ""
state query = ""
state code = ""
state color = "#2481cc"
VStack {
    TextField("Open", text: $text).id("open-field")
    TextField("Closed", text: $text).disabled(true).id("closed-field")
    TextField("ClosedTap", text: $text).disabled(true).onTap { text = "x" }.id("closed-tap-field")
    SearchField("Find", text: $query).id("open-search")
    SearchField("Locked", text: $query).disabled(true).id("closed-search")
    TokenField("To", text: $text, tokens: []).id("open-tokens")
    TokenField("ToLocked", text: $text, tokens: []).disabled(true).id("closed-tokens")
    CodeField(count: 4, code: $code).disabled(true).id("code")
    KeyEntry(text: text, selection: [0, 0]).disabled(true).id("key-entry")
    ColorPicker(color: color).disabled(true).id("color")
    TimePicker(time: ["hours": 9, "minutes": 30]).disabled(true).id("time")
}
"##;
    fs::write(&file, source).unwrap();
    let words = [file.to_str().unwrap(), "--json", "--tokens", "64000"].map(str::to_owned);
    let answer = json::parse(&tree(&words, Fonts::Fixed).unwrap()).unwrap();
    fs::remove_dir_all(folder).unwrap();
    let rows = answer.field("elements").as_list().unwrap();
    let tappable = |id: &str| {
        rows.iter()
            .find(|row| row.string("id") == Some(id))
            .unwrap()
            .field("tappable")
            .is_truthy()
    };
    for (id, expected) in [
        ("open-field", true),
        ("closed-field", false),
        ("closed-tap-field", false),
        ("open-search", true),
        ("closed-search", false),
        ("open-tokens", true),
        ("closed-tokens", false),
        ("code", true),
        ("key-entry", true),
        ("color", true),
        ("time", true),
    ] {
        assert_eq!(tappable(id), expected, "{id}");
    }

    let welcome = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Devkit/desktop/demo/welcome.loom");
    let words = [welcome.to_str().unwrap()].map(str::to_owned);
    let outline = tree(&words, Fonts::Fixed).unwrap();
    let field_line = outline
        .lines()
        .find(|line| line.trim_start().starts_with("textField "))
        .unwrap();
    assert!(field_line.ends_with(" tappable"), "{field_line}");
}
