#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, ModuleSource, Options, Resolver, Trust, compile};

fn warnings_with_module(source: &str, resolver: Option<Resolver<'_>>) -> Vec<CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver,
            source_id: None,
            lints: true,
            pixels: false,
        },
    )
    .unwrap()
    .warnings
}

fn warnings(source: &str) -> Vec<CompileError> {
    warnings_with_module(source, None)
}

fn messages(source: &str) -> Vec<String> {
    warnings(source).into_iter().map(|warning| warning.message).collect()
}

fn effect_warnings(modifier: &str) -> Vec<CompileError> {
    warnings(&format!("Rect()\n    {modifier}"))
}

fn descriptions(found: &[CompileError]) -> Vec<String> {
    found.iter().map(ToString::to_string).collect()
}

#[test]
fn padding_warns_only_after_a_fixed_frame_on_the_same_axis() {
    let found = warnings(r#"Text("a").frame(height: 20).padding(bottom: 4)"#);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("margin"));
    let quiet = warnings(
        r#"Text("a").padding(bottom: 4).frame(height: 20)
Text("b").frame(width: 20).padding(top: 4)
Text("c").frame(maxWidth: 20).padding(4)"#,
    );
    assert!(quiet.is_empty(), "{quiet:?}");
}

#[test]
fn misspelled_effect_options_are_reported() {
    for (modifier, column, message) in [
        (
            r#".shadow(colour: "black", radius: 4)"#,
            13,
            ".shadow has no colour:, so this argument does nothing (did you mean color:?)",
        ),
        (".animation(duratin: 0.3)", 16, ".animation has no duratin:, so this argument does nothing (did you mean duration:?)"),
        (
            ".keyframes(opacity: [0, 1], duration: 1, repeats: true)",
            46,
            ".keyframes has no repeats:, so this argument does nothing (did you mean repeat:?)",
        ),
        (".glass(raduis: 20)", 12, ".glass has no raduis:, so this argument does nothing (did you mean radius:?)"),
        (
            r#".gradient(colors: ["red", "blue"], angel: 90)"#,
            40,
            ".gradient has no angel:, so this argument does nothing (did you mean angle:?)",
        ),
        (
            r#".rotation3D(30, around: "x")"#,
            21,
            ".rotation3D has no around:, so this argument does nothing (`loomc docs rotation3D` lists the options)",
        ),
    ] {
        let found = effect_warnings(modifier);
        assert_eq!(descriptions(&found), [format!("2:{column}: {message}")], "{modifier}");
        assert!(found.iter().all(|w| w.strict), "{modifier}");
    }
}

#[test]
fn an_unknown_modifier_with_property_labels_is_reported() {
    for (modifier, description) in [
        (
            r#".dropShadow(color: "black", radius: 4)"#,
            "2:6: unknown modifier .dropShadow (did you mean .shadow?); its labels set properties of the view itself",
        ),
        (
            r#".hover(background: "track")"#,
            "2:6: unknown modifier .hover (did you mean .hoverColor, .hoverImage, .hoverTint?); its labels set properties of the view itself",
        ),
        (
            ".box(width: 20)",
            "2:6: unknown modifier .box; its labels set properties of the view itself",
        ),
    ] {
        assert_eq!(descriptions(&effect_warnings(modifier)), [description]);
    }
}

#[test]
fn misspelled_scene_options_are_reported() {
    for (source, description) in [
        (
            "Scene3D(camer: .perspective(fov: 40)) { Mesh(.box) }",
            "1:9: Scene3D has no camer:, so this argument does nothing (did you mean camera:?)",
        ),
        (
            "Scene3D(\n    camera: .perspective(fow: 40, position: [0, 2, 5])\n) { Mesh(.box) }",
            "2:5: the camera .perspective has no fow:, so this argument does nothing (did you mean fov:?)",
        ),
    ] {
        assert_eq!(descriptions(&warnings(source)), [description]);
    }
    let mut found = Vec::new();
    for camera in [
        ".perspective(50, position: [0, 2, 5], target: [0, 0, 0])",
        ".ortho(size: 9, position: [6, 4, 12], target: [0, 0, 0])",
        r#".follow("hero", offset: [0, 5, 5])"#,
    ] {
        found.extend(warnings(&format!("Scene3D(camera: {camera}) {{ Mesh(.box) }}")));
    }
    found.extend(warnings("Scene3D(perspective: 800) { Rect() }"));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn documented_effect_options_are_known() {
    for modifier in [
        r#".shadow(color: "black", radius: 4, x: 0, y: 1, opacity: 0.3, path: false)"#,
        r#".animation(duration: 0.3, curve: "easeInOut", delay: 0.1)"#,
        ".animation(mass: 1, stiffness: 300, damping: 30, springDuration: 0.5, duration: 0.4)",
        r#".animation(spring: 0.4, bounce: 0.2, appear: "fade")"#,
        r#".colorAnimation(duration: 0.2, curve: "linear")"#,
        r#".keyframes(maskWidth: [1, 2], maskCurve: "continuous", opacity: [0, 1], opacityCurve: "easeIn", foreground: ["red", "blue"], colorCurve: "linear", times: [0, 1], duration: 1, since: 0, settle: 0.2)"#,
        r#".gradient(type: "radial", colors: ["red", "blue"], stops: [0, 1], start: [0, 0], end: [1, 1])"#,
        r#".glass(radius: 20, tint: "accent", tintAlpha: 0.9, appearance: "dark", interactive: true, border: true, shadow: false)"#,
        r#".backdrop(material: "menu", blur: 20, saturation: 1.8)"#,
        r#".rotation3D(30, axis: "x", perspective: 800)"#,
        ".frame(width: 20, height: 20, alignment: .leading)",
    ] {
        assert!(effect_warnings(modifier).is_empty(), "{modifier}");
    }
}

#[test]
fn an_argument_that_replaces_another_is_reported() {
    let found = warnings(
        r#"state total = 5
VStack {
    Text("Total:", total)
    Image("one", "two")
    VStack(8, 12) { Spacer() }
}"#,
    );
    assert_eq!(
        found.iter().map(|w| format!("{}:{}", w.line, w.column)).collect::<Vec<_>>(),
        ["3:20", "4:18", "5:15"],
    );
    assert!(found.iter().all(|w| w.strict));
    assert!(found.first().is_some_and(|w| w.message.starts_with("Text takes one argument without a label")), "{found:?}");
}

#[test]
fn labels_bindings_and_actions_are_not_extra_arguments() {
    let found = warnings(
        r#"state name = ""
state on = true
VStack(8, alignment: .leading) {
    TextField("Name", $name)
    Toggle("Sound", $on)
    Button("Save", action: { emit("save") })
    Text("a", color: "secondary")
}"#,
    );
    assert!(found.is_empty(), "{found:?}");
}

fn value_warnings(source: &str) -> Vec<CompileError> {
    warnings(&format!("state wide = true\n{source}"))
}

#[test]
fn values_that_a_property_cannot_read_are_reported() {
    for (view, column, message) in [
        (
            r#"Text("a").padding(.horizontal)"#,
            19,
            ".padding needs a number, so .horizontal has no effect; write .padding(horizontal: 16)",
        ),
        (
            r#"Text("a").cornerRadius(.infinity)"#,
            24,
            ".cornerRadius needs a number, so .infinity has no effect",
        ),
        (
            r#"Text("a").opacity(wide ? "half" : 1)"#,
            19,
            r#".opacity needs a number, so "half" has no effect"#,
        ),
        (
            r#"Text("a").frame(maxWidth: .infinty)"#,
            17,
            ".frame needs a number or .infinity, so .infinty has no effect",
        ),
        (
            r#"Text("a").font(.system(size: 14, weight: .bold))"#,
            16,
            ".font takes a style such as .title, or size: and weight: as in .font(size: 14, weight: .bold), so .system(…) has no effect",
        ),
        (
            r#"Text("a").transition(.move(edge: "top"))"#,
            22,
            ".transition takes a name such as .fade or .slide, so .move(…) has no effect",
        ),
        ("VStack(spacing: .large) { Spacer() }", 8, "spacing: needs a number, so .large has no effect"),
        (
            "VStack(alignment: .leadin) { Spacer() }",
            8,
            "alignment: needs an alignment such as .leading, .center or .topTrailing, so .leadin centres the content",
        ),
    ] {
        let found = value_warnings(view);
        assert_eq!(descriptions(&found), [format!("2:{column}: {message}")], "{view}");
        assert!(found.iter().all(|w| w.strict), "{view}");
    }
}

#[test]
fn values_that_work_are_not_reported() {
    for view in [
        r#"Text("a").padding(12).padding(h: wide ? 8 : 4).padding("6").margin(nil)"#,
        r#"Text("a").frame(width: "50%", height: 20).frame(maxWidth: .infinity, minHeight: "fill")"#,
        r#"Text("a").font(.title).font(15).font(size: 14, weight: .bold)"#,
        r#"Text("a").transition("grow|shrink").transition(.fade)"#,
        r#"HStack(spacing: 8, alignment: .firstBaseline) { Text("a").alignSelf(.bottom) }"#,
        r#"ZStack(alignment: .topLeading) { Text("a") }.align("bottomTrailing")"#,
        "component Box(gap) { VStack(spacing: gap) { Spacer() } }\nBox(gap: .large)",
    ] {
        assert!(value_warnings(view).is_empty(), "{view}");
    }
}

#[test]
fn views_given_to_a_component_without_content_are_reported() {
    let found = warnings(
        r#"component Card(title) { VStack { Text(title) } }
VStack {
    Card(title: "One")
    Card(title: "Two") {
        Text("Details")
    }
}"#,
    );
    assert_eq!(found.iter().map(|w| w.line).collect::<Vec<_>>(), [4]);
    assert!(found.first().is_some_and(|w| w.message.starts_with("Card has no `content`")), "{found:?}");
    assert!(found.first().is_some_and(|w| w.strict));
}

#[test]
fn a_component_used_twice_reports_its_call_once() {
    let found = warnings(
        r#"component Card(title) { VStack { Text(title) } }
component Pair(title) { HStack { Card(title: title) { Spacer() } } }
VStack { Pair(title: "One"); Pair(title: "Two") }"#,
    );
    assert_eq!(found.iter().map(|w| w.line).collect::<Vec<_>>(), [2]);
}

#[test]
fn content_that_is_shown_or_only_passed_on_is_not_reported() {
    for source in [
        "component Card(title) { VStack { Text(title); content } }\nCard(title: \"One\") { Text(\"Details\") }",
        "component Card(title, open = false) { VStack { Text(title); if open { content } } }\nCard(title: \"One\") { Text(\"Details\") }",
        "component Card(title) { VStack { Text(title); slot footer { content } } }\nCard(title: \"One\") { slot footer { Text(\"End\") }; Text(\"Details\") }",
        "component Card(title) { VStack { Text(title) } }\ncomponent Row(title) { Card(title: title) { content } }\nRow(title: \"One\")",
    ] {
        assert!(warnings(source).is_empty(), "{source}");
    }
}

#[test]
fn a_module_reports_its_own_file() {
    let resolve = |path: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: path.into(),
            text: "component Card() { Text(\"One\") }\ncomponent Pair() {\n    Card() { Text(\"Two\") }\n}".into(),
        })
    };
    let found = warnings_with_module("import \"./cards.loom\"\nPair()", Some(&resolve));
    assert_eq!(
        found.iter().map(|w| format!("{}:{}", w.file.as_deref().unwrap_or(""), w.line)).collect::<Vec<_>>(),
        ["./cards.loom:3"],
    );
}

#[test]
fn a_timer_that_never_runs_its_block_is_reported() {
    let page = |timer: &str| {
        format!(
            r#"enum Work {{ search, save }}
state id: int = 1
state name: string = "chat"
state wait: string = "0.2"
state shown = 0
state slow: bool = false
Button("Go") {{
    {timer} {{ shown += 1 }}
}}"#
        )
    };
    let delay = |name: &str, shown: &str| format!("{name} needs a number of seconds, so with {shown} its block never runs");
    let key = |name: &str, ty: &str| format!("{name} needs a text key, so with a key of type {ty} its block never runs");
    for (timer, expected) in [
        (r#"after("2s")"#, delay("after", "\"2s\"")),
        (r#"after("")"#, delay("after", "\"\"")),
        ("after(.slow)", delay("after", ".slow")),
        (r#"after(slow ? "2s" : 1)"#, delay("after", "\"2s\"")),
        (r#"let job = every("1 s")"#, delay("every", "\"1 s\"")),
        (r#"debounce("k", [1])"#, delay("debounce", "this value")),
        (r#"throttle("k", "fast")"#, delay("throttle", "\"fast\"")),
        ("debounce(id, 0.3)", key("debounce", "int")),
        ("throttle(1, 0.3)", key("throttle", "int")),
        ("debounce([name], 0.3)", key("debounce", "[string]")),
        ("let k = 1\n    debounce(k, 0.3)", key("debounce", "int")),
        ("let k = id\n    debounce(k + 1, 0.3)", key("debounce", "int")),
    ] {
        let found = warnings(&page(timer));
        assert_eq!(found.iter().map(|w| w.message.as_str()).collect::<Vec<_>>(), [expected.as_str()], "{timer}");
        assert!(found[0].strict && found[0].line as usize == 8 + timer.matches('\n').count(), "{timer}");
    }
    for timer in [
        "after(2)",
        "after(0.2)",
        r#"after("0.2")"#,
        "after(wait)",
        "after(slow ? 2 : 0.2)",
        r#"debounce("k", 0.3)"#,
        "debounce(name, 0.3)",
        r#"debounce("chat-\(id)", 0.3)"#,
        "debounce(str(id), 0.3)",
        "debounce(Work.search, 0.3)",
        "throttle(.save, wait)",
        "var k = 1\n    k = \"a\"\n    debounce(k, 0.3)",
        "var k = 1\n    k = \"a\"\n    let j = k\n    debounce(j, 0.3)",
        "var k = 1\n    for i in [1, 2] { k = \"a\" }\n    let j = k\n    debounce(j, 0.3)",
    ] {
        let found = warnings(&page(timer));
        assert!(found.is_empty(), "{timer}: {found:?}");
    }
    let function = "state shown = 0\nfunc search(id: int) {\n    debounce(id, 0.3) { shown += 1 }\n}\nButton(\"Go\") { search(1) }";
    assert_eq!(descriptions(&warnings(function)), [format!("3:5: {}", key("debounce", "int"))]);
    let component = r#"component Find(id, named = false) {
    Button("Go") { if named { debounce(id, 0.3) { emit("find", id) } } else { emit("open", id) } }
}
Find(id: 1)
Find(id: "a", named: true)"#;
    assert!(warnings(component).is_empty());
}

#[test]
fn a_declared_type_compared_with_another_type_is_reported() {
    let header = "type User { id: int }\nenum Tab { all, unread }\nstate tab: Tab = .all\n\
        state count: int = 0\nstate name: string? = nil\nstate flag: bool = false\nstate user: User? = nil\n";
    let found = |condition: &str| {
        let source = format!("{header}state loose = 0\nif {condition} {{ Text(\"x\") }} else {{ Text(\"y\") }}");
        messages(&source)
    };
    for (condition, message) in [
        ("tab == \"al\"", "\"al\" is not a case of Tab (did you mean all?)"),
        ("\"All\" != tab", "\"All\" is not a case of Tab (did you mean all?)"),
        ("tab == 0", "this compares a declared Tab with a number"),
        ("count == \"0\"", "this compares a declared int with a string (did you mean 0?)"),
        ("count == \"none\"", "this compares a declared int with a string"),
        ("name != 0", "this compares a declared string with a number (did you mean \"0\"?)"),
        ("flag == \"false\"", "this compares a declared bool with a string (did you mean false?)"),
        ("flag == 1", "this compares a declared bool with a number"),
        ("user?.id == \"1\"", "this compares a declared int with a string (did you mean 1?)"),
    ] {
        assert_eq!(found(condition), [message], "{condition}");
    }
    for condition in [
        "tab == \"unread\"",
        "tab == .all",
        "count == 1.5",
        "name == \"\"",
        "name == nil",
        "flag == true",
        "user?.id != nil",
        "loose == \"1\"",
    ] {
        assert!(found(condition).is_empty(), "{condition}: {:?}", found(condition));
    }
}

#[test]
fn a_value_without_a_declared_type_on_both_sides_is_not_reported() {
    let tap = |body: &str| {
        format!("enum E {{ a, b }}\nstate r = 0\nButton(\"go\") {{ {body} }}\nif r == 1 {{ Text(\"hit\") }}")
    };
    for source in [
        tap("var x = E.a\nx = \"zz\"\nif x == \"zz\" { r = 1 }"),
        tap("var x = 0\nx = \"zz\"\nif x == \"zz\" { r = 1 }"),
        "state n: int? = nil\nVStack { let other = n ?? \"none\"\nif other == \"none\" { Text(\"x\") } }".to_owned(),
        "state n: int = 0\nstate host = nil\nif host == \"1\" || host?.id == 1 { Text(\"\\(n)\") }".to_owned(),
        "state n: int = 0\nfunc same(x) = x == \"1\"\nif same(\"1\") { Text(\"\\(n)\") }".to_owned(),
        "state n: int = 0\nstate list = [\"a\"]\nstate map: [string: value] = [\"k\": \"a\"]\n\
            if list[n] == 1 || map[\"k\"] == 1 || map.k == 1 { Text(\"x\") }"
            .to_owned(),
        "enum E { a, b }\nstate n: E = .a\nstate r = 0\nButton(\"go\") { var x = n\nx = 1\nif x == 1 { r = 1 } }\n\
            Text(\"\\(r)\")"
            .to_owned(),
    ] {
        assert!(messages(&source).is_empty(), "{source}: {:?}", messages(&source));
    }
}

#[test]
fn a_loose_value_that_reaches_a_typed_state_does_not_change_its_declared_type() {
    let typed = |state: &str| {
        format!(
            "enum E {{ a, b }}\nstate loose = \"zz\"\n{state}\n\
            Button(\"go\") {{ n = loose }}\nif n == \"zz\" {{ Text(\"hit\") }}"
        )
    };
    assert_eq!(messages(&typed("state n: E = .a")), ["\"zz\" is not a case of E; it knows a, b"]);
    assert_eq!(messages(&typed("state n: int = 0")), ["this compares a declared int with a string"]);
    assert_eq!(
        messages("enum E { a, b }\nstate n: E? = nil\nTextField(text: $n)\nif n == \"ab\" { Text(\"hit\") }"),
        ["\"ab\" is not a case of E; it knows a, b"],
    );
}
