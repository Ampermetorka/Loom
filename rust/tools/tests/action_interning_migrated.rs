#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust, compile, libraries::{Libraries, Library}};
use loom_runtime::{binary::DecodeProfile, document::{ActionOp, decode}, model::PropertyValue};

#[test]
fn first_matching_action_is_interned_across_async_continuations() {
    let buttons = (0..40).map(|i| format!("Button(\"Choice {i}\") {{ selected = {i} }}")).collect::<Vec<_>>().join("\n");
    let mut libraries = Libraries::standard();
    libraries.declare(Library::from_json(r#"{"name":"api","summary":"Test API","functions":[{"name":"fetch","kind":"async","access":"public","summary":"Fetch."}]}"#).unwrap());
    let source = format!(r#"import api
state selected = -1
VStack {{
    {buttons}
    Button("Async") {{ await api.fetch(); selected = 99 }}
    Button("Sync continuation") {{ selected = 99 }}
    Button("First choice again") {{ selected = 0 }}
}}"#);
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let bytes = compile(&source, &options).unwrap().document.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    let children = decoded.tree.node(decoded.root).unwrap().children.slice(&decoded.tree.children).unwrap();
    let refs: Vec<_> = children.iter().filter_map(|&node| {
        let properties = decoded.tree.node(node).unwrap().properties.slice(&decoded.tree.properties).unwrap();
        let tap = properties.iter().find(|p| p.key == PropKey::OnTap as u16)?;
        match tap.value { PropertyValue::Action(id) => Some(id), _ => None }
    }).collect();
    assert_eq!(refs.len(), 43);
    let ops = decoded.program.actions[refs[40].0 as usize].ops.slice(&decoded.program.operations).unwrap();
    let Some(ActionOp::AwaitHost(_, site)) = ops.first() else { panic!("expected the compiled await followed by its continuation"); };
    assert_eq!(Some(refs[41]), site.resume);
    assert_eq!(refs[42], refs[0]);
}
