use crate::page::*;
use loom_compiler::{CompileError, NodeKind, Options, PropKey, PropValue, Trust, Value, libraries::Libraries};
use loom_runtime::session::{Event, Input, ListOp};

const GRADE: &str = "func grade(score) {
    let passed = score >= 50
    if !passed {
        return \"fail\"
    }
    if score >= 90 {
        return \"top\"
    } else if score >= 70 {
        return \"good\"
    } else {
        return \"pass\"
    }
}";

#[test]
fn a_function_that_returns_from_every_branch_is_pure() {
    assert_eq!(texts(&format!("{GRADE}\nText(join(map([10, 95, 75, 60], s => grade(s)), \",\"))")), ["fail,top,good,pass"]);
    let source = "import rules from \"./rules.loom\"\nstate out = \"\"\non run(v) { out = rules.grade(v) }\nText(rules.grade(75))";
    let mut page = Page::of(&built(source, None, &[("./rules.loom", GRADE)]).unwrap().0.document);
    assert_eq!(page.texts(), ["good"]);
    page.handle("run", &[20.into()]);
    assert_eq!(page.value("out"), "fail".into());
    let recursive = "func sumTo(n) {\n    if n <= 0 {\n        return 0\n    }\n    return n + sumTo(n - 1)\n}\nText(str(sumTo(10)))";
    assert_eq!(texts(recursive), ["55"]);
    let mut page = Page::new("state n = 0\nfunc bump(v) {\n    if v > 0 {\n        n = v\n    }\n}\non run(v) {\n    bump(v)\n}\nText(str(n))");
    page.handle("run", &[3.into()]);
    assert_eq!(page.value("n"), 3.into());
}

fn bytes(view: &str) -> Vec<u8> {
    compile(&format!("state on = true\nstate wide = true\nstate a = 7\n{view}")).encoded().unwrap()
}

#[test]
fn a_documented_label_sets_the_modifier_it_belongs_to() {
    for (labelled, plain) in [
        (".hidden(condition: on)", ".hidden(on)"),
        (".disabled(condition: on)", ".disabled(on)"),
        (".opacity(value: 0.5)", ".opacity(0.5)"),
        (".blur(radius: 8)", ".blur(8)"),
        (".tooltip(text: \"Close\")", ".tooltip(\"Close\")"),
        (".grow(weight: 2)", ".grow(2)"),
        (".textAlign(alignment: .center)", ".textAlign(.center)"),
        (".pressScale(scale: 0.9)", ".pressScale(0.9)"),
        (".matchedGeometry(id: \"photo\")", ".matchedGeometry(\"photo\")"),
        (".rotation(degrees: 45)", ".rotation(45)"),
        (".mask(shape: \"circle\")", ".mask(\"circle\")"),
        (".background(color: .red)", ".background(.red)"),
        (".tint(color: .red)", ".tint(.red)"),
        (".color(token: .red, opacity: 0.5)", ".color(.red, opacity: 0.5)"),
        (".background(.card, cornerRadius: 8)", ".background(.card).cornerRadius(8)"),
        (".lineLimit(lines: 2)", ".lineLimit(2)"),
    ] {
        assert_eq!(bytes(&format!("Text(\"Close\"){labelled}")), bytes(&format!("Text(\"Close\"){plain}")), "{labelled}");
    }
    assert_eq!(bytes("PieChart(items: [[\"value\": 1]])"), bytes("PieChart([[\"value\": 1]])"));
}

#[test]
fn a_percentage_may_stand_bare_in_both_branches() {
    let sized = |width: &str| bytes(&format!("Text(\"\\(a % 4)\").frame(width: {width}, height: 10)"));
    let quoted = sized("wide ? \"50%\" : \"100%\"");
    for width in ["wide ? 50% : 100%", "wide ? 50%:100%", "wide ? 50% /* Half. */ : 100%"] {
        assert_eq!(sized(width), quoted, "{width}");
    }
}

#[test]
fn an_import_does_not_forbid_a_state_and_a_function_of_one_name() {
    let document = "state total = 2\nfunc total(items) = count(items)\nText(\"\\(total) \\(total([1]))\")";
    let module = [("./shared.loom", "component Label(text) { Text(text) }")];
    for source in [document.to_owned(), format!("import \"./shared.loom\"\n{document}")] {
        assert_eq!(Page::of(&built(&source, None, &module).unwrap().0.document).texts(), ["2 1"]);
    }
}

#[test]
fn a_dictionary_keeps_its_keys_that_are_named_like_members_of_a_list() {
    let source = "state person: [string: string] = [\"first\": \"Ada\", \"last\": \"Lovelace\", \"count\": \"two\", \"isEmpty\": \"no\"]
func shout(s: string) -> string = upper(s)
VStack { Text(shout(person.first)); Text(shout(person.last)); Text(shout(person.count)); Text(shout(person.isEmpty)) }";
    assert_eq!(texts(source), ["ADA", "LOVELACE", "TWO", "NO"]);
    for member in ["first", "last", "count", "isEmpty"] {
        let source = format!("state data: [string: string]? = nil\nfunc read(d: [string: string]?) -> string = d.{member}\nText(read(data))");
        let message = refusal(&source);
        assert!(message.contains("expected string, got string?"), "{message}");
    }
    let source = "state data: [string: string]? = nil\nfunc read(d: [string: string]?) -> string? = d.first\nText(read(data) ?? \"none\")";
    assert_eq!(texts(source), ["none"]);
}

fn checked(source: &str) -> Result<Vec<CompileError>, String> {
    let libraries = Libraries::standard();
    let compiled = loom_compiler::compile(source, &Options { lints: true, ..options(&libraries) });
    compiled.map(|compiled| compiled.warnings).map_err(|error| error.to_string())
}

#[test]
fn a_text_and_a_comment_without_an_end_are_named_where_they_begin() {
    checked("Text(\"one\ntwo\")\nText(\"three\")").unwrap();
    let open = "Text(\"first line\nsecond line, it goes on\nand ends\")\nVStack {\n    Text(\"Hello)\n    Text(\"World\")\n    Text(\"again\").id(\"again\")\n}";
    assert_eq!(checked(open).unwrap_err(), "5:10: unterminated string");
    assert_eq!(checked("Text(\"one\ntwo\")\nText('three')").unwrap_err(), "3:6: unexpected character ''': write text in double quotes, as \"text\"");
    let warnings = checked("Text(\"One\")\n/* later\nText(\"Two\")").unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].to_string(), "2:1: this /* has no */, so the rest of the document is a comment");
    assert!(warnings[0].strict);
    assert!(checked("Text(\"One\") /* done */\n/* end **/").unwrap().is_empty());
}

#[test]
fn a_branch_that_is_never_shown_is_built_once() {
    let row = "component Row(title, icon = null) {
  if icon != null { HStack { Image(icon) Text(title) } } else { Text(title).padding(4) }
}
";
    let nodes = |count: usize| {
        let rows: String = (0..count).map(|n| format!("Row(\"row {n}\")\n")).collect();
        compile(&format!("{row}VStack {{\n{rows}}}")).nodes.len()
    };
    assert_eq!(nodes(40) - nodes(20), 20);
    for (body, shown) in [
        ("if n > 0 { Text(\"\\(n)\") Steps(n - 1) }", &["3", "2", "1"][..]),
        ("if n == 0 { Text(\"0\") } else { Text(\"\\(n)\") Steps(n - 1) }", &["3", "2", "1", "0"]),
    ] {
        assert_eq!(texts(&format!("component Steps(n) {{ {body} }}\nVStack {{ Steps(3) }}")), shown);
    }
}

#[test]
fn modifiers_of_a_component_and_of_its_caller_keep_their_last_places() {
    let document = compile(
        "component Label() { Text(\"hello\").opacity(0.1).frame(width: 10, height: 12).opacity(0.2) }
Label().frame(width: 30).id(\"label\").opacity(0.8)",
    );
    let props = &document.nodes[document.root as usize].props;
    let keys: Vec<_> = props.iter().map(|prop| prop.key).collect();
    assert_eq!(keys, [PropKey::Text, PropKey::Height, PropKey::Width, PropKey::Id, PropKey::Opacity]);
    assert_eq!(props.last().unwrap().value, PropValue::Constant(0.8.into()));
}

fn rows(page: &Page) -> Vec<(loom_runtime::identity::InstanceId, Value)> {
    let session = &page.session;
    session.instances().iter().filter_map(|row| Some((row.identity, read(session.values(), row.row_key?)))).collect()
}

#[test]
fn a_row_without_its_optional_id_is_known_by_its_key() {
    let mut page = Page::trusted("type Item { id: int?, key: string, title: string }\nstate items: [Item] = []\nVStack { for item in items { Text(item.title) } }");
    let item = |key: &str| record([("id", Value::Null), ("key", key.into()), ("title", key.into())]);
    page.set("items", list([item("a"), item("b")]));
    let before = rows(&page);
    assert_eq!(before.iter().map(|row| row.1.text()).collect::<Vec<_>>(), ["a", "b"]);
    page.set("items", list([item("b"), item("a")]));
    assert_eq!(rows(&page), [before[1].clone(), before[0].clone()]);
}

#[test]
fn a_changed_row_finds_its_place_in_a_sorted_list() {
    let mut page = Page::trusted("state rows = []\nVStack { for row in sortBy(rows, row => row.name) key row.id { Text(row.name) } }");
    let mut names: Vec<_> = (0..40).map(|n| format!("Имя {}", 100 - n)).collect();
    let row = |id: usize, name: &str| record([("id", (id as i64).into()), ("name", name.into())]);
    page.set("rows", Value::list(names.iter().enumerate().map(|(id, name)| row(id, name)).collect()));
    for (at, name) in [(3, "Аня"), (20, "Яна"), (39, "Имя 80"), (0, "Zoe")] {
        names[at] = name.into();
        let changed = row(at, name);
        let ops = [ListOp::Update { key: Input::Int(at as i64), record: input(&changed), at: Some(at) }];
        page.session.step(&[Event::ListOps { slot: loom_runtime::model::SlotId(0), field: None, generation: None, ops: &ops }]).unwrap();
        let mut expected = names.clone();
        expected.sort();
        assert_eq!(page.texts(), expected);
    }
}

#[test]
fn edits_in_a_loop_reach_the_page_and_equal_ones_do_not() {
    let mut page = Page::trusted(
        "state ents = map(range(40), i => [\"x\": i, \"v\": 1])
on step(dt) { for i in range(count(ents)) { ents[i].x = ents[i].x + ents[i].v * dt } }
on same(dt) { for i in range(count(ents)) { ents[i].v = 1 } }
on reshape(dt) { for i in range(count(ents)) { ents[i] = [\"x\": i, \"n\": [dt]] } }
on nest(dt) { ents = map(ents, e => [\"x\": e.x, \"n\": [dt]]) }
Text(\"\\(ents[3].x)\")",
    );
    for step in 1..=5 {
        page.handle("step", &[1.into()]);
        assert_eq!(page.texts(), [(3 + step).to_string()]);
        assert_eq!(page.session.changed().map(<[u32]>::len), Some(1));
    }
    for _ in 0..2 {
        page.handle("same", &[0.into()]);
        assert_eq!(page.session.changed().map(<[u32]>::len), Some(0));
    }
    let fourth = |page: &Page| page.value("ents").as_list().unwrap()[3].clone();
    assert_eq!(fourth(&page), record([("x", 8.into()), ("v", 1.into())]));
    for name in ["reshape", "nest"] {
        for n in (1..=18).chain([4, 4]) {
            page.handle(name, &[n.into()]);
            assert_eq!(fourth(&page), record([("x", 3.into()), ("n", list([n]))]), "{name}");
        }
    }
}

fn function_names(source: &str, prelude: &str) -> (Vec<String>, Vec<String>) {
    let (compiled, _) = built(source, Some(prelude), &[]).unwrap_or_else(|error| panic!("{source}: {error}"));
    let symbols = compiled.symbols.unwrap();
    let mut names: Vec<_> = symbols.expressions.values().filter(|symbol| !symbol.is_lambda).map(|symbol| symbol.name.clone()).collect();
    names.sort();
    names.dedup();
    (names, Page::of(&compiled.document).texts())
}

#[test]
fn only_functions_that_a_document_reaches_through_its_prelude_are_compiled() {
    let prelude = "func thrice(x) = x * 3
component Plain(title) { Text(title) }
component Sum() { Plain(title: \"\\(thrice(2))\") }
//@family rows
component Row() { Sum() }
component Other() { Plain(title: \"\\(unused(1))\") }
//@family sums
func unused(x) = x + 1
func total(x) = thrice(x) + 1";
    for (source, expected) in [
        ("Row()", &["thrice"][..]),
        ("Text(\"\\(total(2))\")", &["thrice", "total"]),
        ("Other()", &["unused"]),
        ("Plain(title: \"total thrice\")", &["thrice", "total"]),
        ("Plain(title: \"a\")", &[]),
    ] {
        assert_eq!(function_names(source, prelude).0, expected, "{source}");
    }
    let loud = "func tone(x) = low(x)
func low(x) = x + 1
func high(x) = x + 100
//@family loud
component Loud() { Text(\"loud\") }
func tone(x) = high(x)";
    let shown = |prelude: &str| function_names("Text(\"\\(tone(1))\")", prelude);
    let names = |names: [&str; 2], text: &str| (names.map(String::from).to_vec(), vec![text.to_owned()]);
    assert_eq!(shown(loud), names(["high", "tone"], "101"));
    assert_eq!(shown(&format!("{loud}\nfunc tone(x) = low(x) * 10")), names(["low", "tone"], "20"));
}

fn admitted(source: &str, trust: Trust) -> bool {
    let libraries = Libraries::standard();
    loom_compiler::compile(source, &Options { trust, ..options(&libraries) }).is_ok()
}

#[test]
fn the_passes_of_a_layer_effect_are_checked() {
    let passes = |passes: &str| format!("Rect().frame(width: 8, height: 8).layerEffect(\"identity\", passes: [{passes}])");
    for trust in [Trust::Untrusted, Trust::User, Trust::App] {
        assert!(admitted(&passes("[\"blur\": 4, \"scale\": 0.5]"), trust));
    }
    assert!(admitted(&passes("[\"blur\": [4, 0], \"edge\": \"extend\", \"scale\": [1, 0.5]]"), Trust::User));
    for refused in [
        "[\"blur\": 2, \"shader\": \"x\"]",
        "[\"blur\": 2, \"args\": [1]]",
        "[\"radius\": 2]",
        "[\"blur\": [1, 2, 3]]",
        "[\"blur\": 2, \"edge\": \"wrap\"]",
        "[\"shader\": \"grayscale\", \"edge\": \"extend\"]",
        &["[\"blur\": 1]"; 9].join(", "),
    ] {
        assert!(!admitted(&passes(refused), Trust::App), "{refused}");
    }
    assert!(!admitted(&passes("[\"shader\": \"grayscale\"]"), Trust::User));
    let soften = "shader soften \"\"\"\nLOOM_LAYER_EFFECT(soften) { return layer.sample(position) * half(loom_arg(u, 0, 1)); }\n\"\"\"\n";
    assert!(admitted(&format!("{soften}{}", passes("[\"shader\": \"soften\", \"args\": [0.5]]")), Trust::App));
    assert!(!admitted(&format!("{soften}{}", passes("[\"shader\": \"soften\", \"args\": [0.5, 2]]")), Trust::App));
}

#[test]
fn instances_go_with_a_shader_that_draws_them_and_have_a_limit() {
    let dot = "shader dot \"\"\"\nLOOM_INSTANCE(dot) { return half4(half(instance.opacity)); }\n\"\"\"\n";
    let one = "[[\"x\": 1, \"width\": 1, \"height\": 1]]";
    let many = format!("MetalView(\"quad\", instances: [{}])", ["[\"x\": 1]"; 513].join(", "));
    for (source, trust, expected) in [
        ("MetalView(\"quad\", \"#FF0000\", instances: [[\"x\": 4, \"y\": 4, \"width\": 2, \"height\": 2]]).frame(width: 8, height: 8)".into(), Trust::Untrusted, true),
        ("MetalView(\"gradient\", instances: [[\"x\": 1]])".into(), Trust::App, false),
        ("MetalView(\"quad\")".into(), Trust::App, false),
        ("Rect().layerEffect(\"identity\", instances: [[\"x\": 1]])".into(), Trust::App, false),
        (format!("{dot}MetalView(\"dot\")"), Trust::App, false),
        (format!("{dot}MetalView(\"dot\", instances: {one})"), Trust::App, true),
        (format!("MetalView(\"appGlyph\", instances: {one})"), Trust::App, true),
        ("MetalView(\"appGlyph\", instances: [[\"x\": 1]])".into(), Trust::User, false),
        ("MetalView(\"noise\", instances: [[\"x\": 1]])".into(), Trust::App, false),
        (many.clone(), Trust::User, false),
        (many, Trust::App, true),
    ] {
        assert_eq!(admitted(&source, trust), expected, "{}", &source[..source.len().min(90)]);
    }
}

#[test]
fn a_help_text_is_kept_in_the_file_under_both_names() {
    for source in ["Text(\"a\").tooltip(\"x\")", "Text(\"a\").help(\"x\")"] {
        let page = Page::new(source);
        assert_eq!(page.property(page.kinds(NodeKind::Text)[0], PropKey::Tooltip), Some("x".into()), "{source}");
    }
}

fn evaluated(expression: &str) -> Value {
    use loom_runtime::{
        environment::{Answer, Environment, FactHost, FormatBatch, Query, SystemHost, system_fields},
        values::{Result, Values},
    };

    struct CubeRoots;

    impl SystemHost for CubeRoots {
        fn ask(&self, _: u8, _: &[Input<'_>], _: &mut dyn FnMut(&[Input<'_>])) -> Result<()> {
            unreachable!()
        }
    }

    impl FactHost for CubeRoots {
        fn formats(&self, values: Values<'_>, queries: &[Query<'_>]) -> Result<Option<FormatBatch>> {
            let mut batch = FormatBatch::default();
            for query in queries {
                system_fields(self, values, query, &mut batch)?;
            }
            Ok(Some(batch))
        }

        fn resolve(&self, _: Values<'_>, _: &[Query<'_>]) -> Result<Vec<Answer<'_>>> {
            unreachable!()
        }
    }

    let document = compile(&format!("state out = nil\non run {{ out = {expression} }}\nText(\"\")"));
    let environment = Environment::default().with_fact_host(&[75], &CubeRoots);
    let mut page = Page::open(&document, loom_runtime::model::Trust::Untrusted, &[], &[], environment);
    page.handle("run", &[]);
    page.value("out")
}

#[test]
fn blends_of_colours_stay_colours_inside_blends_and_pairs() {
    for (expression, expected) in [
        (
            "mixColors(mixColors(.background, .text, 0.25), mixColors(.accent, .text, 0.5, \"hsb\"), 0.75)",
            "mix(mix(background,text,0.25),mixhsb(accent,text,0.5),0.75)",
        ),
        ("color(mixColors(.text, mixColors(.background, .accent, 0.5), 0.25), opacity: 0.5)", "mix(text,mix(background,accent,0.5),0.25)@0.5"),
        (
            "color(mixColors(color(light: \"#ffffff\", dark: \"#000000\"), .secondaryText, 0.06), opacity: 0.5)",
            "mix(#ffffffff,secondaryText,0.06)@0.5|mix(#000000ff,secondaryText,0.06)@0.5",
        ),
        ("color(light: .white, dark: .clear)", "white|#00000000"),
        ("color(light: .clear, dark: .white, opacity: 0.5)", "#00000000|white@0.5"),
        ("color(.clear, opacity: 0.5)", "#00000000"),
        ("mixColors(.clear, .accent, 0.25)", "mix(#00000000,accent,0.25)"),
        ("mixColors(.accent, .clear, 0.25, \"hsb\")", "mixhsb(accent,#00000000,0.25)"),
        ("color(light: color(light: \"#ffffff\", dark: \"#000000\"), dark: .accent)", "#ffffffff|accent"),
        ("color(light: .accent, dark: color(light: \"#ffffff\", dark: \"#000000\"))", "accent|#000000ff"),
    ] {
        assert_eq!(evaluated(expression), expected.into(), "{expression}");
    }
}

#[test]
fn a_colour_goes_to_oklch_and_back_and_fits_into_the_gamut() {
    let numbers = |expression: &str| -> Vec<f64> { evaluated(expression).as_list().unwrap().iter().map(|value| value.as_double().unwrap()).collect() };
    let near = |a: &[f64], b: &[f64], by: f64| assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by), "{a:?} {b:?}");
    near(&numbers("oklch([1, 1, 1])")[..2], &[1., 0.], 0.0001);
    near(&numbers("oklch([0, 136 / 255.0, 1])"), &[0.632054, 0.201787, -1.848515], 0.000001);
    near(&numbers("oklchToRGB(oklch([0.2, 0.5, 1]))"), &[0.2, 0.5, 1.], 0.000001);
    let fitted = numbers("oklchToRGB([0.7, 0.4, 2.5])");
    assert!(fitted.len() == 3 && fitted.iter().all(|channel| (0. ..=1.).contains(channel)));
    assert_ne!(fitted, numbers("oklchToRGB([0.7, 0.4, 2.5], 0)"));
    assert_ne!(fitted, numbers("oklchToRGB([0.7, 0.4, 2.5], 12, 0.85)"));
    for broken in ["oklch([1, 1])", "oklch([1, \"a\", 1])", "oklch(1 / 0)", "oklchToRGB([0.5, 0.1, 1], 12, 1)", "oklchToRGB([0.5, 0.1, 1], -1)"] {
        assert_eq!(evaluated(broken), Value::Null, "{broken}");
    }
    refusal("Text(str(oklch([1, 1, 1], 2)))");
    refusal("Text(str(oklchToRGB()))");
}

#[test]
fn another_anchor_of_a_transform_only_repaints() {
    let mut page = Page::new("state bottom = false\nRect().anchor(bottom ? .bottom : .top).scale(0.8)");
    page.session.host_changes(None);
    let revision = page.session.revision();
    page.set("bottom", true);
    let (changed, only_paint) = page.session.host_changes(Some(revision)).unwrap();
    assert_eq!((changed, only_paint), (&[0][..], true));
}
