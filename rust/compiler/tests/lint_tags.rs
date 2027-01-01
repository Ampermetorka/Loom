#![forbid(unsafe_code)]

use loom_compiler::{
    Options, Trust, check, compile, compile_with_performance_checks,
    libraries::{Libraries, Library},
};

fn lints_with(source: &str, trust: Trust, libraries: &Libraries) -> Vec<&'static str> {
    let options = Options {
        trust,
        prelude: None,
        libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let compiled = check(source, &options, &mut || {}).unwrap();
    compiled.warnings.into_iter().filter_map(|w| w.lint()).collect()
}

fn lints(source: &str, trust: Trust) -> Vec<&'static str> {
    lints_with(source, trust, &Libraries::standard())
}

#[test]
fn all_compiler_lint_warnings_carry_expected_tags() {
    assert!(lints("VStack { Text(\"a\\qb\") }", Trust::App).contains(&"string-escape"));

    assert!(
        lints(
            "state items = [1, 2]\nVStack {\n    for item in items { Text(str(item)) }\n    Button(\"Add\") { items.append(3) }\n}",
            Trust::App
        )
        .contains(&"eager-loop")
    );

    assert!(
        lints(
            "state items = [1, 2]\nVStack { List { for item in items { Text(str(item)) } } }",
            Trust::User
        )
        .contains(&"unscrolled-list")
    );

    assert!(
        lints(
            "VStack { Svg(\"<svg viewBox='0 0 10 10'><foreignObject/></svg>\").frame(width: 10, height: 10) }",
            Trust::App
        )
        .contains(&"svg")
    );

    assert!(
        lints("VStack { Text(\"hi\").frame(width: 80).padding(8) }", Trust::App)
            .contains(&"frame-padding")
    );

    assert!(
        lints(
            "state show = true\ncomponent Box() { if show { Text(\"a\") } }\nVStack { Box().background(.accent) }",
            Trust::App
        )
        .contains(&"dropped-modifiers")
    );

    assert!(
        lints(
            "Scene3D { Terrain(size: [16, 16], height: .flat(0)).body3d(type: .dynamic) }.frame(width: 100, height: 100)",
            Trust::App
        )
        .contains(&"terrain-static")
    );

    assert!(
        lints("import time\nstate clock = 0 from time.now(1000)\nText(\"a\")", Trust::App)
            .contains(&"idle-clock")
    );

    let mut sample_libs = Libraries::standard();
    sample_libs.declare(
        Library::from_json(
            r#"{"name":"sample","functions":[{"name":"fetch","kind":"async","parameters":["id"],"returnType":"string"}]}"#,
        )
        .unwrap(),
    );

    let row_tags = lints_with(
        "import sample\nstate rows = [1, 2]\nstate result = nil\nScrollView {\n    List(spacing: 0) {\n        for row in rows key row {\n            VStack { if result == nil { Rect().frame(height: 24).onAppear { result = await sample.fetch(row) } } else { Rect().frame(height: 64) } }.glass(radius: 12)\n        }\n    }\n}.frame(height: 200)",
        Trust::App,
        &sample_libs,
    );
    assert!(row_tags.contains(&"row-height"), "{row_tags:?}");
    assert!(row_tags.contains(&"row-effect"), "{row_tags:?}");

    assert!(
        lints("VStack { Image(\"photo:42\") }", Trust::App).contains(&"unsized-picture")
    );

    assert!(
        lints(
            "state items = []\nScrollView { List { for row in items key row.id { Text(str(count(items, x => x.parent == row.id))) } } }",
            Trust::App
        )
        .contains(&"repeated-search")
    );

    assert!(
        lints("VStack { Button(\"Save\").color(.accent) }", Trust::App)
            .contains(&"invisible-button")
    );

    assert!(
        lints("VStack { VStack { Text(\"a\") }.contentTransition(.textMorph) }", Trust::App)
            .contains(&"text-transition")
    );

    assert!(
        lints(
            "VStack { Text(\"Saved\").keyframes(opacity: [1, 0], duration: 0.2) }",
            Trust::App
        )
        .contains(&"timeline-end")
    );

    assert!(
        lints("VStack { Text(\"hi\").fontWeight(.superBold) }", Trust::App)
            .contains(&"bad-constant")
    );

    assert!(
        lints("VStack { Text(str(regexMatches(\"a\", \"[\"))) }", Trust::App)
            .contains(&"bad-constant")
    );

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
    let compiled = compile("VStack { Text(\"a\\qb\") }", &options).unwrap();
    assert_eq!(compiled.warnings.first().and_then(|w| w.lint()), Some("string-escape"));
    let checked = compile_with_performance_checks(
        "VStack { Text(\"Saved\").keyframes(opacity: [1, 0], duration: 0.2) }",
        &options,
    )
    .unwrap();
    assert_eq!(checked.warnings.first().and_then(|w| w.lint()), Some("timeline-end"));
}

#[test]
fn a_smallest_or_largest_of_nothing_is_reported() {
    for call in ["max()", "min()", "max(1)", "min(\"a\")"] {
        let source = format!("Rectangle().frame(width: {call}, height: 10)");
        assert_eq!(lints(&source, Trust::App), ["bad-constant"], "{call}");
        assert_eq!(lints(&format!("Text(str({call}))"), Trust::App), ["bad-constant"], "{call}");
    }
    for call in ["max(1, 2)", "min([3, 1])", "max([])", "min(sizes)", "max(sizes[0], 4)"] {
        let source = format!("state sizes = [1, 2]\nText(str({call}))");
        assert!(lints(&source, Trust::App).is_empty(), "{call}");
    }
}

#[test]
fn arithmetic_on_a_true_or_false_value_is_reported() {
    for change in ["flag += 1", "flag -= 1", "flag *= 2"] {
        let source = format!("state flag: bool = false\nButton(\"go\") {{ {change} }}");
        assert_eq!(lints(&source, Trust::App), ["bad-constant"], "{change}");
    }
    for source in [
        "state flag = false\nButton(\"go\") { flag = 5; flag += 1 }",
        "state flag: any = false\nButton(\"go\") { flag += 1 }",
        "state flag = false\nButton(\"go\") { flag += \"x\" }",
        "state n = 0\nButton(\"go\") { n += 1 }",
        "state flag: bool = false\nButton(\"go\") { flag.toggle() }",
    ] {
        assert!(lints(source, Trust::App).is_empty(), "{source}");
    }
}
