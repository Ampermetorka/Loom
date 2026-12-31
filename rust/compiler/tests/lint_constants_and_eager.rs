#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, ModuleSource, Options, Trust, compile, compile_with_performance_checks};

fn warnings(source: &str, trust: Trust, perf: bool) -> Vec<CompileError> {
    let libraries = Libraries::standard();
    let options = Options {
        trust,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    (if perf { compile_with_performance_checks(source, &options) } else { compile(source, &options) })
        .unwrap_or_else(|e| panic!("{source}: {e}")).warnings
}

fn constant_warnings(source: &str) -> Vec<CompileError> {
    warnings(&format!("state wide = true\nstate name = \"a\"\n{source}"), Trust::App, false)
}

#[test]
fn unknown_constant_names_report_exact_locations_and_messages() {
    for (modifier, column, message) in [
        (".keyframes(opacity: [0, 1], duration: 1, curve: \"easeInEaseOut\")", 51, ".keyframes doesn't know the curve \"easeInEaseOut\" and runs with \"linear\" (did you mean easeInOut?)"),
        (".keyframes(x: [0, 1], duration: 1, xCurve: .spring)", 45, ".keyframes doesn't know the curve \"spring\" and runs with \"linear\"; it knows linear, easeIn, easeOut, easeInOut, default"),
        (".animation(duration: 0.3, curve: \"ease-in-out\")", 36, ".animation doesn't know the curve \"ease-in-out\" and runs with \"default\" (did you mean easeInOut?)"),
        (".animation(.easeOutt, delay: 1)", 21, ".animation doesn't know the curve \"easeOutt\" and runs with \"default\" (did you mean easeOut?)"),
        (".animation(\"easeInOt\")", 21, ".animation doesn't know the curve \"easeInOt\", so nothing animates (did you mean easeInOut?)"),
        (".colorAnimation(duration: 0.3, curve: wide ? \"snapy\" : \"linear\")", 41, ".colorAnimation doesn't know the curve \"snapy\" and runs with \"default\" (did you mean snappy?)"),
        (".colorAnimation(duration: 0.3, curve: wide ? \"linear\" : \"snapy\")", 41, ".colorAnimation doesn't know the curve \"snapy\" and runs with \"default\" (did you mean snappy?)"),
        (".font(size: 12, weight: .italic)", 26, ".font doesn't know the weight \"italic\" and shows regular text; write Text { Span(text).italic() }"),
        (".font(size: 12, weight: 700)", 26, ".font doesn't know the weight \"700\" and shows regular text (did you mean bold?)"),
        (".fontWeight(\"Bold\")", 22, ".fontWeight doesn't know the weight \"Bold\" and shows regular text (did you mean bold?)"),
        (".font(size: 12, weight: \"extraordinary\")", 26, ".font doesn't know the weight \"extraordinary\" and shows regular text; it knows ultraLight, thin, light, regular, medium, semibold, bold, heavy, black"),
        (".textAlign(\"right\")", 21, ".textAlign doesn't know the alignment \"right\" and aligns to the leading edge (did you mean trailing?)"),
        (".textAlign(.justified)", 21, ".textAlign doesn't know the alignment \"justified\" and aligns to the leading edge; it knows leading, center, trailing, natural"),
        (".transition(.fadeIn)", 22, ".transition doesn't know the name \"fadeIn\" and only fades (did you mean fade?)"),
        (".transition(\"grow|shrnk\")", 22, ".transition doesn't know the name \"shrnk\" and only fades (did you mean shrink?)"),
        (".transition(wide ? \"slideTrailing/0.2\" : \"fade\")", 22, ".transition doesn't know the name \"slideTrailing\" and only fades (did you mean slideLeading?)"),
        (".justify(.spaceAround)", 19, ".justify doesn't know the justification \"spaceAround\" and centres the content; it knows start, center, end, spaceBetween"),
        (".justify(\"spacebetween\")", 19, ".justify doesn't know the justification \"spacebetween\" and centres the content (did you mean spaceBetween?)"),
        (".justify(wide ? .start : .cemter)", 19, ".justify doesn't know the justification \"cemter\" and centres the content (did you mean center?)"),
    ] {
        let found = constant_warnings(&format!("Text(\"a\"){modifier}"));
        assert_eq!(found.iter().map(ToString::to_string).collect::<Vec<_>>(), [format!("3:{column}: {message}")], "{modifier}");
        assert!(found.iter().all(|w| !w.strict), "{modifier}");
    }
}

#[test]
fn supported_and_dynamic_constant_names_do_not_warn() {
    for modifier in [
        ".animation(0.3)",
        ".animation(1, delay: 2)",
        ".animation(\"0.3\")",
        ".animation(true)",
        ".animation(\"none\")",
        ".animation(wide ? .bouncy : nil)",
        ".animation(.spring(response: 0.4))",
        ".animation(0.3, curve: \"cubic-bezier(0.1, 0.2, 0.3, 1)\")",
        ".animation(duration: 0.3, curve: [0.42, 0, 0.58, 1])",
        ".animation(duration: 0.3, curve: name)",
        ".keyframes(opacity: [0, 1], duration: 1, curve: [0.42, 0, 0.58, 1])",
        ".keyframes(opacity: [0, 1], opacityCurve: \"easeIn\", duration: 1, curve: \"\\(name)\")",
        ".keyframes(maskWidth: [1, 2], maskCurve: \"continuous\", duration: 1)",
        ".font(size: 12, weight: wide ? .black : nil)",
        ".font(size: 12, weight: name)",
        ".fontWeight(.regular)",
        ".textAlign(.natural)",
        ".textAlign(\"end\")",
        ".textAlign(name)",
        ".transition(.pop)",
        ".transition(.slideLeading)",
        ".transition(\"opacity\")",
        ".transition(\"none|none\")",
        ".transition(\"|shrink@0.01+x20\")",
        ".transition(\"springGrow@0.1/0.2|\")",
        ".transition(\"slideBottomFade@12/0.15/easeOut|slideTopFade\")",
        ".transition(\"softGrowHold|nativeSoftShrink\")",
        ".transition(\"nativeSoftGrow|softShrink/0.2+below\")",
        ".transition(\"springGrow|springShrink+lift\")",
        ".transition(\"slideRight|slideLeftFade\")",
        ".transition(\"scale|bounce\")",
        ".transition(\"\\(name)|fade\")",
        ".transition(name)",
        ".justify(.start)",
        ".justify(.center)",
        ".justify(.end)",
        ".justify(.spaceBetween)",
        ".justify(.top)",
        ".justify(.bottom)",
        ".justify(\"leading\")",
        ".justify(\"trailing\")",
        ".justify(.middle)",
        ".justify(wide ? .center : nil)",
        ".justify(name)",
    ] {
        assert!(constant_warnings(&format!("Text(\"a\"){modifier}")).is_empty(), "{modifier}");
    }
    assert!(constant_warnings("let curve = \"easeInEaseOut\"\nText(\"a\").animation(0.3, curve: curve).onTap { curve = \"linear\" }").is_empty());
    assert!(constant_warnings("component Label(weight) { Text(\"a\").fontWeight(weight) }\nLabel(weight: \"italic\")").is_empty());
}

#[test]
fn eager_repeat_uses_rendered_list_parent() {
    let source = r#"state items = []
state visible = true
component Rows(items) {
    for row in items { Text(row) }
}
VStack {
    List { if visible { Rows(items: items) } }
    HList { Rows(items: items) }
    List { VStack { Rows(items: items) } }
    for row in [1, 2] { Text(row) }
    for row in slice(items, 0, 5) { Text(row) }
}"#;
    let found = warnings(source, Trust::App, true);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].line, 4);
    assert!(found[0].message.starts_with("This for loop builds every row at once and its collection has no compile-time bound."));
    assert!(found[0].message.contains("slice(items, 0, 50)"));
}

#[test]
fn user_bare_list_without_scroll_warns_but_app_does_not() {
    let source = r#"state items = []
VStack {
    List { for row in items key row { Text(row) } }.grow()
    ScrollView { List { for row in items key row { Text(row) } } }.grow()
    ScrollView { VStack { List { for row in items key row { Text(row) } } } }.grow()
}"#;
    let user = warnings(source, Trust::User, true);
    let unscrolled: Vec<_> = user.iter().filter(|w| w.message.starts_with("This List doesn't scroll by itself")).collect();
    assert_eq!(unscrolled.iter().map(|w| w.line).collect::<Vec<_>>(), [3]);
    assert!(!unscrolled[0].strict);
    assert!(warnings(source, Trust::App, true).iter().all(|w| !w.message.starts_with("This List doesn't scroll by itself")));
}

#[test]
fn top_level_let_list_is_bounded_only_if_unwritten() {
    for (source, expected) in [
        ("let names = [\"All\", \"Missed\", \"Outgoing\"]\nVStack { for n in names { Text(n) } }", &[][..]),
        ("let names = [\"All\"]\nVStack { for n in names { Text(n) }\n Button(\"x\") { names.append(\"y\") } }", &[2][..]),
        ("let names = [\"All\"]\non add() { names = names + [\"z\"] }\nVStack { for n in names { Text(n) } }", &[3][..]),
        ("let names = [\"All\"]\nstate t = nil\nVStack { for n in names { Text(n) }\n Button(\"x\") { names = after(1) { emit(\"done\") } } }", &[3][..]),
        ("state names = [\"All\"]\nVStack { for n in names { Text(n) } }", &[2][..]),
        ("let names = []\nVStack { for n in names { Text(n) } }", &[][..]),
    ] {
        let found = warnings(source, Trust::App, true);
        let lines: Vec<_> = found.iter().filter(|w| w.message.starts_with("This for loop builds every row at once")).map(|w| w.line).collect();
        assert_eq!(lines, expected, "{source}");
    }
}

fn eager_lines(source: &str) -> Vec<u32> {
    warnings(source, Trust::App, true).iter().filter(|w| w.message.starts_with("This for loop builds every row at once")).map(|w| w.line as u32).collect()
}

#[test]
fn a_func_that_returns_a_literal_list_is_bounded() {
    let warned: Vec<_> = [
        "func rows() = [len(items)]",
        "func rows() = count(items) > 4 ? [0, 1] : [0]",
        "func rows() = slice([1, 2], 0, len(items))",
        "func rows() = filter([len(items) > 0 ? \"a\" : nil], x => x != nil)",
        "func rows() {\n let all = [len(items)]\n return all\n}",
        "func rows() {\n let some = len(items)\n return filter([some, 2], x => x > 0)\n}",
        "func rows() {\n if len(items) > 0 { return [len(items)] }\n return [0]\n}",
        "func base() = [len(items)]\nfunc rows() = map(base(), x => x)",
    ]
    .into_iter()
    .filter(|funcs| {
        !eager_lines(&format!("state items = []\n{funcs}\nVStack {{ for row in rows() {{ Text(\"\\(row)\") }} }}")).is_empty()
    })
    .collect();
    assert_eq!(warned, [""; 0]);
}

#[test]
fn a_func_without_a_literal_bound_still_warns() {
    for funcs in [
        "func rows() = items",
        "func same(x) = x\nfunc rows() = same(items)",
        "func rows() = len(items) > 0 ? [\"a\"] : items",
        "func rows() {\n if len(items) > 0 { return items }\n return [\"b\"]\n}",
        "func rows() {\n let all = items\n return all\n}",
        "func rows() {\n let all = [\"a\"]\n let all = all + items\n return all\n}",
        "func rows() = filter(items, x => x != nil)",
        "func map(list, make: fn) = make(items)\nfunc rows() = map([\"a\"], x => x)",
    ] {
        let source = format!("state items = []\n{funcs}\nVStack {{ for row in rows() {{ Text(\"\\(row)\") }} }}");
        let line = source.lines().count() as u32;
        assert_eq!(eager_lines(&source), [line], "{source}");
    }
    let parameter = "state items = []\nfunc same(x) = x\nVStack { for row in same(items) { Text(row) } }";
    assert_eq!(eager_lines(parameter), [3]);
    let closure = "state items = []\nfunc make(x) = [\"a\"]\nfunc pick(x, make: fn) = make(x)\nVStack { for row in pick(items, v => v) { Text(row) } }";
    assert_eq!(eager_lines(closure), [4]);
    let component = "state items = []\nfunc rows() = [\"a\"]\ncomponent Box(rows) { VStack { for row in rows() { Text(row) } } }\nBox(rows: () => items)";
    assert_eq!(eager_lines(component), [3]);
    for (name, rest, closure) in [
        ("map", ", x", "(a, b) => b"),
        ("filter", ", x", "(a, b) => b"),
        ("sortBy", ", x", "(a, b) => b"),
        ("slice", ", x, 1", "(a, b, c) => b"),
        ("slice", ", 0, 1", "(a, b, c) => items"),
    ] {
        let source = format!("state items = []\nfunc pick(x, {name}: fn) = {name}([\"a\"]{rest})\nVStack {{ for row in pick(items, {closure}) {{ Text(row) }} }}");
        assert_eq!(eager_lines(&source), [3], "{source}");
        let source = format!("state items = []\ncomponent Box(x, {name}) {{ VStack {{ for row in {name}([\"a\"]{rest}) {{ Text(row) }} }} }}\nBox(x: items, {name}: {closure})");
        assert_eq!(eager_lines(&source), [2], "{source}");
    }
}

#[test]
fn a_loop_that_a_func_bounds_keeps_its_row_effects() {
    for (func, rows, blurred) in [
        ("x > 2 ? [\"s\"] : []", "for x in items { VStack { Text(\"a\")\n for b in badges(x) { Text(b).blur(4) } } }", false),
        ("filter([\"s\"], b => x > 2)", "for x in items { VStack { Text(\"a\")\n for b in badges(x) { Text(b).blur(4) } } }", false),
        ("[len(items) + x]", "for b in badges(1) { Text(\"\\(b)\").blur(4) }", true),
    ] {
        let source = format!("state items = [1, 2, 3]\nfunc badges(x) = {func}\nScrollView {{ List {{ {rows} }} }}");
        assert_eq!(eager_lines(&source), [0; 0], "{source}");
        let found = warnings(&source, Trust::App, true);
        assert_eq!(found.iter().any(|w| w.message.starts_with("blur in every row of a List")), blurred, "{source}: {found:?}");
    }
}

#[test]
fn a_module_func_that_returns_a_literal_list_is_bounded() {
    let libraries = Libraries::standard();
    let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource {
        id: "/modules/rows.loom".into(),
        text: "func base(n) = [n]\nexport func rows(n) = base(n)\nexport component Rows(n) { for row in rows(n) { Text(\"\\(row)\") } }".into(),
    });
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolve),
        source_id: None,
        lints: true,
        pixels: false,
    };
    let found = compile_with_performance_checks("import m from \"./rows.loom\"\nstate items = []\nVStack { m.Rows(n: len(items))\n for row in m.rows(len(items)) { Text(\"\\(row)\") } }", &options).unwrap().warnings;
    assert!(found.iter().all(|w| !w.message.starts_with("This for loop builds")), "{found:?}");
}

#[test]
fn eager_repeat_warning_identifies_module_file() {
    let libraries = Libraries::standard();
    let resolve = |_: &str, _: Option<&str>| Ok(ModuleSource {
        id: "/modules/rows.loom".into(),
        text: "component Rows(items) { for row in items { Text(row) } }".into(),
    });
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolve),
        source_id: None,
        lints: true,
        pixels: false,
    };
    let found = compile_with_performance_checks("import \"./rows.loom\"\nstate items = []\nVStack { Rows(items: items) }", &options).unwrap().warnings;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file.as_deref(), Some("/modules/rows.loom"));
    assert_eq!(found[0].line, 1);
}

#[test]
fn unknown_weights_of_spans_and_symbols_report_like_view_weights() {
    for (view, column, message) in [
        ("Text { Span(\"a\").weight(.semiBold) }", 18, ".weight doesn't know the weight \"semiBold\" and shows regular text (did you mean semibold?)"),
        ("Text { Span(\"a\").fontWeight(\"600\") }", 18, ".weight doesn't know the weight \"600\" and shows regular text (did you mean semibold?)"),
        ("Text { Span(\"a\").font(size: 12, weight: wide ? .bold : .blod) }", 18, ".weight doesn't know the weight \"blod\" and shows regular text (did you mean bold?)"),
        ("Text { Span(\"a\").weight(\"ultralight\") }", 18, ".weight doesn't know the weight \"ultralight\" and shows regular text (did you mean ultraLight?)"),
        ("Image(\"symbol:star\").symbol(weight: .semiBold)", 29, ".symbol doesn't know the weight \"semiBold\" and draws the regular weight (did you mean semibold?)"),
        ("Image(\"symbol:star\").symbol(weight: \"ultralight\")", 29, ".symbol doesn't know the weight \"ultralight\" and draws the regular weight (did you mean ultraLight?)"),
    ] {
        let found = constant_warnings(view);
        assert_eq!(found.iter().map(ToString::to_string).collect::<Vec<_>>(), [format!("3:{column}: {message}")], "{view}");
    }
    for view in [
        "Text { Span(\"a\").weight(.semibold) }",
        "Text { Span(\"a\").weight(name) }",
        "Text { Span(\"a\").bold() }",
        "Text { Span(\"a\").bold(wide) }",
        "Text { Span(\"a\").font(size: 12, weight: .medium) }",
        "Image(\"symbol:star\").symbol(size: 12, weight: .ultraLight)",
        "Image(\"symbol:star\").symbol(weight: name)",
    ] {
        assert!(constant_warnings(view).is_empty(), "{view}");
    }
}
