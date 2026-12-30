#![forbid(unsafe_code)]

use loom_compiler::{Builtin, Instr, Options, Trust, Value, compile, libraries::Libraries};

#[test]
fn the_computer_that_compiles_a_page_does_not_name_its_keys() {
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
    let source = r#"meta hint = keyLabel("⌘M")
func hint() -> string = keyLabel("⌥⌘J")
VStack {
    Text(keyLabel("⌘K"))
    Text(hint())
}"#;
    let document = compile(source, &options).unwrap().document;
    assert_eq!(document.meta.get("hint"), Some(&Value::Null));
    let calls = document.exprs.iter().flat_map(|e| &e.code).filter(|i| matches!(i, Instr::Call(Builtin::KeyLabel, 1)));
    assert_eq!(calls.count(), 3);
    let page = document.encoded().unwrap();
    assert!(!page.windows(4).any(|bytes| bytes == b"Ctrl"));
    let state = compile("state hint = keyLabel(\"⌘K\")\nText(hint)", &options).err().unwrap();
    assert!(state.to_string().contains("needs a constant initial value"), "{state}");
}
