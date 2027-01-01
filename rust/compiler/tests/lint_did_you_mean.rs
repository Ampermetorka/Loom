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
    match check(source, &options, &mut || {}) {
        Ok(_) => String::new(),
        Err(refused) => format!("{refused:?}"),
    }
}

#[track_caller]
fn says(source: &str, expected: &str) {
    let message = refusal(source);
    assert!(message.contains(expected), "{source}: {message}");
}

#[test]
fn a_misspelled_view_names_the_view() {
    says("VStack { Buton(\"a\") {} }", "unknown view Buton (did you mean Button?)");
    says("VStack { Txet(\"a\") }", "unknown view Txet (did you mean Text?)");
    says(
        "component Card(title) { Text(title) }\nVStack { Crad(title: \"a\") }",
        "unknown view Crad (did you mean Card?)",
    );
}

#[test]
fn a_misspelled_function_names_the_function() {
    says(
        "state n = 0\nfunc double(x) = x * 2\nVStack { Text(\"{double(n)}\") Text(dobule(n)) }",
        "unknown function dobule (did you mean double?)",
    );
    says(
        "state n = 0\nVStack { Text(formt(n)) }",
        "unknown function formt (did you mean format?)",
    );
    says(
        "state n = 0\nVStack { Button(\"a\") { n = rond(1.5) } }",
        "unknown function rond (did you mean round?)",
    );
}

#[test]
fn a_misspelled_name_names_the_state() {
    says(
        "state counter = 0\nVStack { Text(countr) }",
        "unknown name countr (did you mean counter?)",
    );
    says(
        "state counter = 0\nVStack { Button(\"a\") { countr += 1 } }",
        "(did you mean counter?)",
    );
    says(
        "state flag = false\nVStack { Toggle(\"a\", value: $falg) }",
        "(did you mean flag?)",
    );
    says(
        "VStack { for item in [1, 2] key item { Text(itme) } }",
        "unknown name itme (did you mean item?)",
    );
}

#[test]
fn a_misspelled_parameter_names_the_parameter() {
    says(
        "component Card(title) { Text(title) }\nVStack { Card(titel: \"a\") }",
        "(did you mean title?)",
    );
}

#[test]
fn a_tie_prefers_the_same_first_letter() {
    says(
        "state n = 0\nVStack { Text(str(folor(1.5))) }",
        "unknown function folor (did you mean floor?)",
    );
    says(
        "enum Shape { circle, square }\nstate shape = Shape.circle\nVStack { Text(str(Shpe.square)) }",
        "(did you mean Shape?)",
    );
}

#[test]
fn a_name_far_from_every_known_name_has_no_suggestion() {
    let message = refusal("state counter = 0\nVStack { Text(zzzzzz) }");
    assert!(message.contains("unknown name zzzzzz"), "{message}");
    assert!(!message.contains("did you mean"), "{message}");
}

#[test]
fn a_library_is_not_offered_a_function_of_the_page() {
    let libraries = Libraries::standard();
    let resolve = |_: &str, _: Option<&str>| {
        Ok(loom_compiler::ModuleSource {
            id: "lib".into(),
            text: "export component Tile(title: string) { Text(pagefum(title)) }".into(),
        })
    };
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolve),
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = "import \"./lib.loom\"\nfunc pagefun(x) = x\nTile(title: pagefun(\"a\"))";
    let message = format!("{:?}", check(source, &options, &mut || {}).err());
    assert!(message.contains("unknown function pagefum"), "{message}");
    assert!(!message.contains("did you mean"), "{message}");
}

#[test]
fn a_name_that_takes_a_function_says_so() {
    let list = "state items: [int] = [1]\n";
    for (call, message) in [
        ("map(items)", "unknown function map (map takes a function, as in map(items, x => …))"),
        ("filter(items)", "unknown function filter (filter takes a function, as in filter(items, x => …))"),
    ] {
        says(&format!("{list}Text(str({call}))"), message);
    }
}
