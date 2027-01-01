#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Compiled, Options, PropKey, PropValue, Trust, Value, compile, libraries::Libraries};

fn compiled(modifier: &str) -> Result<Compiled, CompileError> {
    let source = format!("state at = \"record\"\nstate where = [\"shown\": false, \"x\": 0]\nText(\"Hint\"){modifier}.opacity(where.shown ? 1 : 0)");
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile(&source, &options)
}

#[test]
fn a_placed_hint_carries_its_slot_and_its_rule() {
    let page = compiled(r#".tooltip(at: "record", side: .below, gap: 6, edge: 10, place: $where)"#).unwrap();
    let props: Vec<_> = page.document.nodes.iter().flat_map(|node| &node.props).filter(|p| p.key == PropKey::GeometryBinding).collect();
    let [prop] = props[..] else { panic!("one rule") };
    let PropValue::Constant(Value::Record(rule)) = &prop.value else { panic!("a constant rule") };
    assert_eq!(rule.get("slot").and_then(Value::as_int), Some(1));
    assert_eq!(rule.get("at").and_then(Value::as_str), Some("record"));
    assert_eq!(rule.get("side").and_then(Value::as_str), Some("below"));
    assert_eq!(rule.get("edge").and_then(Value::as_int), Some(10));
    assert!(page.warnings.is_empty(), "{:?}", page.warnings);
    for moving in [r#".tooltip(at: at, place: $where)"#, r#".tooltip(at: ["x": 1, "y": 2, "width": 3, "height": 4], side: at, point: 9, place: $where)"#] {
        assert!(compiled(moving).is_ok(), "{moving}");
    }
    let help = compiled(r#".tooltip("Full name.pdf")"#).unwrap();
    assert!(help.document.nodes.iter().flat_map(|node| &node.props).any(|p| p.key == PropKey::Tooltip));
}

#[test]
fn a_placed_hint_names_what_is_wrong() {
    for (wrong, message) in [
        (r#".tooltip(at: "record")"#, "place: $slot"),
        (r#".tooltip(place: $where)"#, "place: $slot"),
        (r#".tooltip("Full name.pdf", at: "record", place: $where)"#, "place: $slot"),
        (r#".tooltip(at: "record", place: where)"#, "place: $slot"),
        (r#".tooltip(at: "record", side: .left, place: $where)"#, ".leading"),
        (r#".tooltip(at: "record", tail: 3, place: $where)"#, "point:"),
        (r#".tooltip(at: "record", gap: 3, gap: 4, place: $where)"#, "gap"),
    ] {
        let error = compiled(wrong).err().unwrap_or_else(|| panic!("{wrong}"));
        assert!(error.message.contains(message), "{wrong} {}", error.message);
    }
}
