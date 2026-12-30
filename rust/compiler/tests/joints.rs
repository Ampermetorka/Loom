#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Compiled, Options, PropKey, PropValue, Trust, Value, compile, libraries::Libraries};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile(source, &options)
}

#[test]
fn joints_become_one_constant_list_and_their_labels_are_checked() {
    let page = compiled(
        r#"
Physics {
    Rect().frame(width: 20, height: 20).body(.static).id("hook")
    Rect().frame(width: 20, height: 20).offset(x: 0, y: 100).body(.dynamic).joint(to: "hook", kind: .distance).joint(kind: .spring, hertz: 2).id("bob")
}
"#,
    )
    .unwrap();
    let joints: Vec<_> = page.document.nodes.iter().flat_map(|node| &node.props).filter(|p| p.key == PropKey::Joint).collect();
    assert_eq!(joints.len(), 1);
    let PropValue::Constant(Value::List(items)) = &joints[0].value else { panic!("joints are one constant list") };
    assert_eq!(items.len(), 2);
    let field = |i: usize, name| items[i].as_record().unwrap().get(name).unwrap();
    assert_eq!(field(0, "kind").as_str(), Some("distance"));
    assert_eq!(field(1, "hertz").as_int(), Some(2));
    for wrong in [
        "Physics { Rect().body(.dynamic).joint(kind: .elastic) }",
        "Physics { Rect().body(.dynamic).joint(to: \"a\", springiness: 3) }",
    ] {
        assert!(compiled(wrong).is_err(), "{wrong}");
    }
    let rope = "state t = \"a\"\nPhysics { Rect().body(.dynamic).joint(to: t, kind: .rope, links: 8, width: 3, color: .accent) }";
    assert!(compiled(rope).is_ok());
}
