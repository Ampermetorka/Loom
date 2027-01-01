#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, check, libraries::Libraries};

fn refusal(source: &str) -> String {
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
    check(source, &options, &mut || {}).err().map(|refused| refused.message).unwrap_or_default()
}

#[test]
fn a_joined_else_if_is_named() {
    for body in [
        "VStack {\n if a { Text(\"x\") } elseif b { Text(\"y\") }\n}",
        "VStack {\n if a { Text(\"x\") } elif (b) { Text(\"y\") }\n}",
        "VStack {\n Text(\"x\").onTap {\n  if a { b = true } elsif b { a = true }\n }\n}",
        "func f() -> Int {\n if a { return 1 } elseif b { return 2 } else { return 3 }\n}\nText(\"\\(f())\")",
    ] {
        let source = format!("state a = true\nstate b = false\n{body}");
        assert_eq!(refusal(&source), "write else if", "{body}");
    }
}

#[test]
fn a_function_with_such_a_name_is_still_called() {
    let source = "state a = true\nfunc elif() {\n a = false\n}\nText(\"x\").onTap {\n if a { a = false }\n elif()\n}";
    assert_eq!(refusal(source), "");
}
