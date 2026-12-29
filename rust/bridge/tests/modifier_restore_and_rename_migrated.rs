#![forbid(unsafe_code)]

use loom_compiler::{
    Options, PropKey, Record, Trust as CompileTrust, Value, compile, edit, libraries::Libraries,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
    },
    model::Trust,
    session::Session,
};

struct ZeroMeasure;

impl TextHost for ZeroMeasure {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn edit_source(source: &str, fields: &[(&str, &str)]) -> Result<String, String> {
    let operation = Value::Record(Record::from_pairs(
        fields
            .iter()
            .map(|(key, value)| ((*key).into(), Value::string(value))),
    ));
    edit::apply(source, &[operation])
}

fn restore(property: &str, current: &str, prior: &str) -> Result<String, String> {
    edit::restore(current, "t", Some(property), prior)
}

fn compile_bytes(source: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

#[test]
fn restored_padding_keeps_the_current_top_override() {
    let prior = r#"Rect().id("t").padding(4).paddingTop(12)"#;
    let current = r#"Rect().id("t").paddingTop(20)"#;
    let restored = restore("padding", current, prior).unwrap();
    let bytes = compile_bytes(&format!("VStack {{ {restored} }}"));
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    session
        .show(&mut layout, &mut ZeroMeasure, Size { width: 200.0, height: 200.0 })
        .unwrap();
    let child = session
        .instances()
        .iter()
        .position(|i| i.parent == Some(0))
        .unwrap();
    let props = session.instances()[child]
        .properties
        .slice(session.properties())
        .unwrap();
    let mut pad_top = 0.0;
    let mut pad_bottom = 0.0;
    for prop in props {
        if prop.action.is_some() {
            continue;
        }
        if prop.key == PropKey::Padding as u16 {
            let v = session.values().double(prop.value).unwrap();
            pad_top = v;
            pad_bottom = v;
        } else if prop.key == PropKey::PaddingTop as u16 {
            pad_top = session.values().double(prop.value).unwrap();
        } else if prop.key == PropKey::PaddingBottom as u16 {
            pad_bottom = session.values().double(prop.value).unwrap();
        }
    }
    assert_eq!(pad_top, 20.0, "{restored}");
    assert_eq!(pad_bottom, 4.0, "{restored}");
}

#[test]
fn restore_uses_the_next_surviving_modifier_after_other_edits() {
    let prior = r#"Text("Old").id("t").padding(4).color(.red).paddingTop(12)"#;
    let current = r#"Text("New").font(.title).id("t").opacity(0.5).paddingTop(20)"#;
    assert_eq!(
        restore("padding", current, prior).unwrap(),
        r#"Text("New").font(.title).id("t").opacity(0.5).padding(4).paddingTop(20)"#
    );
}

#[test]
fn remove_and_restore_between_repeated_modifiers_keeps_their_lines() {
    let prior = "Text(\"🍓\").id(\"t\")\n    .frame(width: 80)\n    .padding(4)\n    .frame(height: 30)";
    let current = edit_source(
        prior,
        &[("op", "removeModifier"), ("element", "t"), ("modifier", "padding")],
    )
    .unwrap();
    assert_eq!(restore("padding", &current, prior).unwrap(), prior);
}

#[test]
fn restoring_a_line_comment_keeps_the_following_modifier_active() {
    let prior = "Rect().id(\"t\").padding(4) // inset\r\n    .paddingTop(12)\r\n";
    let current = "Rect().id(\"t\").paddingTop(20)\r\n";
    let restored = restore("padding", current, prior).unwrap();
    assert_eq!(restored, prior.replace("12", "20"));
}

#[test]
fn restoring_a_modifier_keeps_the_comment_of_the_next_one() {
    let current = concat!(
        "Text(\"a\").id(\"t\")\n",
        "    .padding(8)\n",
        "    // brand colour\n",
        "    .color(.red)",
    );
    let prior = concat!(
        "Text(\"a\").id(\"t\")\n",
        "    .padding(4) // inset\n",
        "    .color(.red)",
    );
    assert_eq!(
        restore("padding", current, prior).unwrap(),
        concat!(
            "Text(\"a\").id(\"t\")\n",
            "    .padding(4) // inset\n",
            "    // brand colour\n",
            "    .color(.red)",
        )
    );
    assert_eq!(
        restore("padding", current, r#"Text("a").id("t").color(.red)"#).unwrap(),
        concat!(
            "Text(\"a\").id(\"t\")\n",
            "    // brand colour\n",
            "    .color(.red)",
        )
    );
    assert_eq!(
        restore("padding", r#"HStack { Text("a").id("t").padding(8) }"#, prior).unwrap(),
        concat!(
            "HStack { Text(\"a\").id(\"t\")\n",
            "    .padding(4) // inset\n",
            " }",
        )
    );
}

#[test]
fn restored_lines_follow_the_view_to_its_new_depth() {
    let prior = concat!(
        "VStack {\n",
        "    HStack {\n",
        "        Text(\"\"\"\n",
        "  raw\n",
        "\"\"\")\n",
        "    }\n",
        "    .id(\"t\")\n",
        "    .onTap {\n",
        "        emit(\"tap\")\n",
        "    }\n",
        "}",
    );
    let deeper = edit_source(prior, &[("op", "wrap"), ("element", "t"), ("container", "ZStack")]).unwrap();
    let changed = deeper.replace("raw", "new").replace("tap", "press");
    let untapped = edit_source(
        &deeper,
        &[("op", "removeModifier"), ("element", "t"), ("modifier", "onTap")],
    )
    .unwrap();
    assert_eq!(
        edit::restore(&changed, "t", None, prior).unwrap(),
        deeper
    );
    assert_eq!(
        restore("onTap", &changed, prior).unwrap(),
        deeper.replace("raw", "new")
    );
    assert_eq!(
        restore("content", &changed, prior).unwrap(),
        deeper.replace("tap", "press")
    );
    assert_eq!(restore("onTap", &untapped, prior).unwrap(), deeper);
}

#[test]
fn restore_keeps_ambiguous_properties_an_error() {
    let once = r#"Rect().id("t").padding(4)"#;
    let twice = format!("{once}.padding(6)");
    assert!(restore("padding", r#"Rect().id("t")"#, &twice).is_err());
    assert!(restore("padding", &twice, once).is_err());
}

fn rename_title(child: &str) -> Result<String, String> {
    let source = format!(
        "state title = \"Homepage\"\nstate item = [\"title\": \"Settings\"]\nVStack {{ Text(title); {child} }}"
    );
    edit_source(&source, &[("op", "rename"), ("from", "title"), ("toName", "heading")])
}

fn child_texts(source: &str) -> Vec<String> {
    let bytes = compile_bytes(source);
    let session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let values = session.values();
    let mut out = Vec::new();
    for instance in session.instances() {
        if instance.parent == Some(0) {
            let props = instance.properties.slice(session.properties()).unwrap();
            if let Some(prop) = props
                .iter()
                .rev()
                .find(|p| p.action.is_none() && p.key == PropKey::Text as u16)
            {
                out.push(values.text(prop.value).unwrap());
            }
        }
    }
    out
}

#[test]
fn rename_state_keeps_optional_member_in_view() {
    let child = r#"Text(item?.title ?? "Missing")"#;
    let edited = rename_title(child).unwrap();
    assert_eq!(child_texts(&edited), ["Homepage", "Settings"]);
    assert!(edited.contains("Text(heading)"));
}

#[test]
fn rename_distinguishes_optional_members_from_state_inside_interpolation() {
    let child = r#"Text("Selected: \("\(item?.title)")")"#;
    let edited = rename_title(child).unwrap();
    assert!(edited.contains(child));
    assert_eq!(child_texts(&edited), ["Homepage", "Selected: Settings"]);
    assert!(rename_title(r#"Text("Selected: \("\(title)")")"#).is_err());
}
