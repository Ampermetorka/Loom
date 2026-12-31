#![forbid(unsafe_code)]

mod language;

use loom_compiler::{
    CompileError, Document, ModuleSource, Resolver, Trust, json,
    language::{
        Hints,
        completion::Data,
        entries::{Entry, Library},
        index::{Index, Item},
        symbols::{Scope, Symbols},
        units::Units,
    },
    libraries::Libraries,
};
use loom_runtime::{binary::DecodeProfile, document::decode, model, session::Session};
use loom_tools::docs::catalog;
use std::{collections::HashSet, sync::Arc};

fn build(source: &str, resolver: Option<Resolver<'_>>) -> Result<Document, CompileError> {
    language::compile(source, Trust::App, &Libraries::standard(), resolver)
}

fn query<T>(source: &str, cursor: usize, read: impl FnOnce(&Data<'_>) -> T) -> T {
    query_with(source, cursor, None, read)
}

fn query_with<T>(source: &str, cursor: usize, resolver: Option<Resolver<'_>>, read: impl FnOnce(&Data<'_>) -> T) -> T {
    thread_local! {
        static INDEX: Index = catalog::with(|catalog| {
               let libraries = catalog.manifests.iter().map(|m| Arc::new(Library::read(m)));
               let entries = catalog.entries.iter().map(Entry::bundled).collect();
               Index::new("", "", "", libraries, entries)
           });
    }
    let units = Units::new(source);
    let symbols = Symbols::new(source, &units);
    INDEX.with(|index| {
        read(&Data {
            source,
            units: &units,
            symbols: &symbols,
            index,
            hints: &Hints::default(),
            localized_keys: &|| &[],
            trust: Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            modules: &Default::default(),
            resolver: resolver.unwrap_or(&|path, _| Err(path.into())),
            has_modules: resolver.is_some(),
            source_id: None,
            cursor,
        })
    })
}

fn position(source: &str, marker: &str) -> usize {
    source
        .split_once(marker)
        .expect(marker)
        .0
        .encode_utf16()
        .count()
}

fn hover(source: &str, reference: &str, declaration: &str, offset: usize) -> String {
    let start = position(source, reference);
    let target = position(source, declaration);
    let (range, entry) = query(source, start + offset, |data| {
        data.documentation().expect(reference)
    });
    let length = reference
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .count();
    assert_eq!(range, start..start + length, "{reference}");
    assert_eq!(
        entry.declaration,
        Some(target..target + length),
        "{reference}"
    );
    entry.signature.clone()
}

fn complete(start: &str, rest: &str) -> Vec<Item> {
    query(
        &format!("{start}{rest}"),
        start.encode_utf16().count(),
        |data| data.complete().1,
    )
}

fn labels(start: &str, rest: &str) -> Vec<String> {
    complete(start, rest).into_iter().map(|i| i.label).collect()
}

#[test]
fn hover_after_a_colon_in_a_one_line_component_uses_the_parameter() {
    let source = r#"enum tab { all, unread }
component Title(tab) { Text(tab == "all" ? "All chats" : tab) }"#;
    let at = source.rfind("tab)").unwrap();
    let (_, entry) = query(source, at, |data| data.documentation().unwrap());
    assert_eq!(entry.signature, "let tab");
}

#[test]
fn annotations_in_one_line_declarations_offer_types() {
    for annotation in [
        "func f(a: ",
        "func f(a: int, b: [string: ",
        "func f<T, U>(a: T, b: ",
        "func f(a: int) -> [",
        "async func f(a) -> ",
        "component C(a: int = max(0, 1), b: ",
        "component C(a = color(.text, opacity: 1), b: ",
        r#"component C(a = ")", b: ["#,
        "component C(a: int = 1) { let b: ",
        "component C { let a: int = 1; let b: [string: ",
        "func f(a: int) { var b: ",
    ] {
        for (before, after) in [("", ""), ("Text(\"Unclosed)\n", " = 1 }\nText(\"Unclosed)")] {
            let start = format!("{before}{annotation}st");
            assert_eq!(labels(&start, after), ["string"], "{start}{after}");
        }
    }
}

#[test]
fn hover_finds_a_timer_handle_inside_its_own_body() {
    let source = r#"state ticks = 0
on start(delay) {
    let ticker = every(1) {
        ticks += 1
        if ticks > 3 { ticker.cancel() }
    }
    let delay = after(delay + 1) { delay.cancel() }
}
Text("")"#;
    build(source, None).unwrap();
    for (reference, declaration) in [
        ("ticker.cancel()", "ticker = every"),
        ("delay + 1", "delay) {"),
        ("delay.cancel()", "delay = after"),
    ] {
        hover(source, reference, declaration, 1);
    }
}

#[test]
fn local_visibility_across_completed_nested_sibling_and_open_scopes() {
    let source = r#"state entries: [string] = ["A"]
async func refresh(seed: int) {
    for entry, position in entries {
        let label = str(position)
        emit inside(label)
    }
    emit outside(seed)
}
VStack {
    let outer = "A"
    HStack {
        let inner = outer
        Text(insideView)
    }
    Text(afterSibling)
}
VStack {
    let unfinished = "B"
    Text(atEnd)"#;
    let symbols = Symbols::new(source, &Units::new(source));
    for (marker, expected) in [
        ("inside(label)", vec!["seed", "entry", "position", "label"]),
        ("outside(seed)", vec!["seed"]),
        ("insideView", vec!["outer", "inner"]),
        ("afterSibling", vec!["outer"]),
        ("atEnd", vec!["unfinished"]),
    ] {
        let names = symbols
            .locals_at(position(source, marker))
            .into_iter()
            .map(|l| l.name.as_str())
            .collect::<HashSet<_>>();
        assert_eq!(names, expected.into_iter().collect(), "{marker}");
    }
}

#[test]
fn function_parameters_are_visible_only_in_their_expression() {
    let source = r#"import kit from "./kit.loom"
func area(width: int, height) -> kit.Size = kit.size(width, inExpression)

func caption(card: kit.Card, limit: int?) -> [kit.Card]? =
    limit > 3 ? card : onTheNextLine
func open(value) = max(value,
func next(other) { return afterOpenCall }
func empty() = withoutParameters
Text(afterBodies)"#;
    let symbols = Symbols::new(source, &Units::new(source));
    let visible = |offset| {
        symbols
            .locals_at(offset)
            .into_iter()
            .map(|l| Symbols::local_entry(l).signature)
            .collect::<Vec<_>>()
    };
    let end = position(source, "inExpression)") + "inExpression)".len();
    assert_eq!(visible(end), ["let width: int", "let height"]);
    assert!(visible(end + 1).is_empty());
    for (marker, expected) in [
        ("inExpression", vec!["let width: int", "let height"]),
        (
            "onTheNextLine",
            vec!["let card: kit.Card", "let limit: int?"],
        ),
        ("afterOpenCall", vec!["let other"]),
        ("withoutParameters", vec![]),
        ("afterBodies", vec![]),
    ] {
        assert_eq!(visible(position(source, marker)), expected, "{marker}");
    }
}

#[test]
fn comparing_a_function_parameter_offers_the_cases_of_its_enum() {
    let source = "enum Tab { all, unread }\nfunc isUnread(tab: Tab) = tab == .";
    assert_eq!(labels(source, ""), ["all", "unread"]);
}

#[test]
fn document_symbols_scan_components_functions_types_and_deepest_scope() {
    let source = r#"type Row {
    id: string,
    meta: [string: int]?
}
enum Status { idle, busy }
state items: [Row] = []
func helper(a: [string], b: int?) -> string {
    return "ok"
}
component Badge(label: string, config: [string: any] = ["n": fn(1, 2), "k": [3, 4]], active: bool = true) {
    VStack {
        Text(label).onTap {
            let tapped = active
        }
    }
}
VStack {
    Badge(label: "hi")
}"#;
    let units = Units::new(source);
    let symbols = Symbols::new(source, &units);
    assert_eq!(
        symbols.scope(position(source, "let tapped"), &units),
        Scope::Action
    );
    assert_eq!(
        symbols.scope(position(source, "Text(label)"), &units),
        Scope::View
    );
    assert_eq!(symbols.scope(0, &units), Scope::TopLevel);
    let nested = r#"state x: string
state y from store.
VStack {
    Text {
        Span("hi")
    }
    Scene3D {
        Box()
    }
}"#;
    let units = Units::new(nested);
    let symbols = Symbols::new(nested, &units);
    for (marker, delta, expected) in [
        ("string", 3, Scope::TypeAnnotation),
        ("store.", 6, Scope::Source),
        ("Span", 0, Scope::TextSpans),
        ("Box", 0, Scope::Scene3D),
    ] {
        assert_eq!(
            symbols.scope(position(nested, marker) + delta, &units),
            expected
        );
    }
}

#[test]
fn completion_offers_generic_functions() {
    let items = complete("func identity<T>(value: T) -> T = value\nText(iden", ")");
    assert_eq!(
        items
            .iter()
            .find(|i| i.label == "identity")
            .unwrap()
            .doc
            .signature,
        "func identity(value: T) -> T"
    );
}

#[test]
fn function_below_an_unclosed_block_keeps_parameters_and_actions() {
    let items = labels(
        "VStack {\n    Text(\"Chat\")\nfunc open(chat) {\n    ",
        "\n}",
    );
    assert_eq!(items.first().unwrap(), "chat");
    assert!(items.iter().any(|i| i == "emit"));
    assert!(!items.iter().any(|i| i == "VStack"));
}

#[test]
fn hover_finds_parameters_of_functions_with_return_types() {
    let source = r#"import kit from "./kit.loom"
func join(first: string, last: kit.Name?) -> kit.Name {
    return kit.name(first + " ", last)
}"#;
    for (reference, declaration, signature) in [
        ("first +", "first:", "let first: string"),
        ("last)", "last:", "let last: kit.Name?"),
    ] {
        assert_eq!(hover(source, reference, declaration, 0), signature);
    }
}

#[test]
fn completion_offers_enum_cases_without_their_payload_types() {
    let selection = r#"import parts from "./parts.loom"
type Ticket { title: string }
enum Selection { empty, date(date), ticket(Ticket?), tile(parts.Tile), notes([string: Ticket]), closed }
"#;
    let cases = ["empty", "date", "ticket", "tile", "notes", "closed"];
    assert_eq!(
        labels(&format!("{selection}Text(Selection."), ""),
        ["empty", "date", "ticket", "tile", "notes", "closed", "allCases"]
    );
    assert_eq!(
        labels(&format!("{selection}state selection: Selection = ."), ""),
        cases
    );
    for source in [
        "enum Tab { all, unread(int, archived }\nText(Tab.",
        "enum Tab { all, unread(int) archived }\nText(Tab.",
    ] {
        assert_eq!(labels(source, ""), ["all", "unread", "archived", "allCases"]);
    }
}

#[test]
fn type_validation_and_module_remapping_pin_record_enum_and_import_semantics() {
    build(
        r#"type Card {
    title: string,
    subtitle: string?
}
enum Kind { plain, accent }
state kind: Kind = Kind.plain
state card: Card = ["title": "Hello"]
VStack {
    Text(card.title)
}"#,
        None,
    )
    .unwrap();
    for (source, message) in [
        (
            r#"type Card {
    title: string,
    count: int
}
state card: Card = ["title": "Hello"]
VStack { Text(card.title) }"#,
            "5:7: missing field count on Card",
        ),
        (
            r#"type Card { title: string }
state card: Card = ["title": "Hello", "extra": 1]
VStack { Text(card.title) }"#,
            "2:7: unknown field extra on Card",
        ),
        (
            r#"enum Kind { plain, accent }
state kind: Kind = Kind.missing
VStack { Text("x") }"#,
            "2:25: unknown case missing on Kind",
        ),
    ] {
        assert_eq!(build(source, None).unwrap_err().to_string(), message);
    }
    let resolve = |path: &str, _: Option<&str>| {
        assert_eq!(path, "./mod.loom");
        Ok(ModuleSource {
            id: "mod.loom".into(),
            text: r#"type Box { label: string }
let defaultLabel: string = "FromModule"
func formatLabel(box: Box) -> string {
    return box.label
}
component Pill(box: Box) {
    Text(formatLabel(box))
}"#
            .into(),
        })
    };
    let bytes = build(
        r#"import m from "./mod.loom"
state item: m.Box = ["label": m.defaultLabel]
VStack {
    m.Pill(box: item)
}"#,
        Some(&resolve),
    )
    .unwrap()
    .encoded()
    .unwrap();
    let page = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        model::Trust::App,
    )
    .unwrap();
    assert_eq!(
        language::state(&page, "item"),
        json::parse(r#"{"label":"FromModule"}"#).unwrap()
    );
    let label = page
        .instances()
        .iter()
        .position(|i| i.kind == loom_compiler::NodeKind::Text as u8)
        .unwrap();
    assert_eq!(language::text(&page, label), "FromModule");
}

#[test]
fn hover_entries_carry_document_declaration_ranges() {
    let source = concat!(
        "type Song { title: string }\n",
        "enum Tab { all, unread }\n",
        "state song: Song = [\"title\": \"a\"]\n",
        "on reload() { }\n",
        "VStack {\n",
        "    Text(song.title)\n",
        "    Text(Tab.unread)\n",
        "    Text(str(Tab.allCases.count))\n",
        "}.onTap { reload() }\n",
    );
    let song_type = position(source, "Song {");
    let tab_enum = position(source, "Tab {");
    let song_state = position(source, "song: Song");
    let reload_handler = position(source, "reload()");

    for (marker, offset, expected_decl, expected_sig) in [
        ("song.title", 1, song_state..song_state + 4, "state song: Song"),
        ("song: Song", 7, song_type..song_type + 4, "type Song { title: string }"),
        ("Tab.unread", 1, tab_enum..tab_enum + 3, "enum Tab { all, unread }"),
        ("Tab.unread", 5, tab_enum..tab_enum + 3, "Tab.unread"),
        ("Tab.allCases", 5, tab_enum..tab_enum + 3, "Tab.allCases: [Tab]"),
        ("song.title", 6, song_type..song_type + 4, "title: string"),
        ("reload() }", 1, reload_handler..reload_handler + 6, "on reload()"),
    ] {
        let at = position(source, marker) + offset;
        let (_, entry) = query(source, at, |data| data.documentation().expect(marker));
        assert_eq!(entry.signature, expected_sig, "{marker}");
        assert_eq!(entry.declaration, Some(expected_decl), "{marker}");
    }
}

fn last(source: &str, marker: &str) -> usize {
    source.rsplit_once(marker).expect(marker).0.encode_utf16().count()
}

fn found(source: &str, reference: usize, declaration: usize, name: &str) -> String {
    let (range, entry) = query(source, reference + 1, |data| data.documentation()).expect(name);
    let length = name.encode_utf16().count();
    assert_eq!((range, entry.declaration.clone()), (reference..reference + length, Some(declaration..declaration + length)), "{name}");
    entry.signature.clone()
}

#[test]
fn hover_follows_the_nearest_binding_of_a_name() {
    let shadowed = r#"state title: int = 1
component Badge(title: string) {
    VStack {
        Text(title + "/before")
        VStack {
            let title =
                title + "/initializer"
            Text(title + "/inside")
        }
        Text(title + "/after")
    }
}
VStack {
    Badge(title: "parameter")
    VStack {
        let title = title + 1
        Text(title)
    }
    Text(str(title))
}"#;
    let incomplete = "state title: int = 1\nVStack {\n    let title = title +\n    ¿";
    let default = "state title: int = 1\ncomponent Badge(label: int = max(0, title), suffix) {\n    Text(str(title))\n}";
    let changed = "state total: int = 1\non increment() {\n    var total = total + 1\n    emit(\"changed\", total)\n}";
    let functions = "state width: int = 1\nfunc area(width: int, height: int) = width * height\nfunc scaled(height: int) -> int = height * width\nText(str(width))";
    for (source, name, reference, declaration, signature) in [
        (shadowed, "title", "title + \"/before\"", "title: string", "let title: string"),
        (shadowed, "title", "title + \"/initializer\"", "title: string", "let title: string"),
        (shadowed, "title", "title + \"/inside\"", "title =\n", "let title"),
        (shadowed, "title", "title + \"/after\"", "title: string", "let title: string"),
        (shadowed, "title", "title + 1", "title: int", "state title: int"),
        (shadowed, "title", "title))", "title: int", "state title: int"),
        (incomplete, "title", "title +", "title: int", "state title: int"),
        (default, "title", "title))", "title: int", "state title: int"),
        (changed, "total", "total +", "total: int", "state total: int"),
        (changed, "total", "total)", "total =", "let total"),
        (functions, "width", "width * height", "width: int, height", "let width: int"),
        (functions, "height", "height\nfunc", "height: int) = width", "let height: int"),
        (functions, "height", "height * width", "height: int) ->", "let height: int"),
        (functions, "width", "width\nText", "width: int = 1", "state width: int"),
        (functions, "width", "width))", "width: int = 1", "state width: int"),
    ] {
        assert_eq!(found(source, position(source, reference), position(source, declaration), name), signature, "{reference}");
    }
    let types = "type Row { title: string }
enum Style { compact, regular }
state row: Row?
VStack {
    let Row = 1
    let Style = 2
    let value: Row? = row
    let style: Style? = nil
    Text(str(Row))
}";
    for (name, signature) in [("Row", "type Row { title: string }"), ("Style", "enum Style { compact, regular }")] {
        let (reference, declaration) = (last(types, &format!("{name}? =")), position(types, &format!("{name} {{")));
        assert_eq!(found(types, reference, declaration, name), signature);
    }
    assert_eq!(found(types, position(types, "Row))"), position(types, "Row ="), "Row"), "let Row");
}

#[test]
fn a_declaration_on_one_line_completes_like_a_wrapped_one() {
    for (header, typed, expected) in [
        ("func toggle(id) {", "selected = contains(selected, id) ? filter(selected, x => x != id) : sel", "selected"),
        ("func money(n) {", "return \"€\" + (floor(n) == n ? str(n) : fix", "fixed"),
        ("func width(wide: bool) -> int =", "wide ? 1 : ma", "max"),
        ("func size(n) =", "[\"width\": n, \"height\": ma", "max"),
        ("func route(from, to) =", "from + \" -> \" + st", "str"),
        ("component Day(n, out) {", "Text(out ? \"\" : str(n)).frame(width: ma", "max"),
        ("component Chosen {", "for id, i in compact ? [] : sel", "selected"),
        ("component Day(n) {", "let width: int = n > 9 ? 40 : ma", "max"),
        ("component Day(n) {", "let width: in", "int"),
        ("component Day(size: [string: int] =", "[\"width\": ma", "max"),
        ("component Day(n, tint =", "color(.text, opacity: ma", "max"),
    ] {
        let [inline, wrapped] = [" ", "\n"].map(|between| labels(&format!("state selected = []\n{header}{between}{typed}"), ""));
        assert!(inline.iter().any(|label| label == expected), "{header} {typed}");
        assert_eq!(inline, wrapped, "{header} {typed}");
    }
}

#[test]
fn the_parameters_of_a_function_are_offered_while_its_expression_is_typed() {
    let typed = [
        ("", "width"),
        ("wid", "width"),
        ("width * ", "height"),
        ("width * hei", "height"),
        ("max(width, ", "height"),
        ("shop.cart.size(width, ", "height"),
        ("[width, hei", "height"),
        ("\"\\(wid", "width"),
        ("map(range(width), row => row * hei", "height"),
        ("width > 8 ? width : hei", "height"),
        ("/* 🗺️ */ \"area: \\(hei", "height"),
    ];
    for header in ["func area(width, height) = ", "func area(width, height) =\n    ", "func area(width, height) -> [string: int]? = "] {
        for (code, parameter) in typed {
            for rest in ["", "\n\nfunc twice(value) = value * 2\nText(str(twice(4)))"] {
                let start = format!("import shop\n{header}{code}");
                let items = complete(&start, rest);
                let offered = items.iter().find(|item| item.label == parameter).map(|item| item.doc.signature.as_str());
                assert_eq!(offered, Some(&*format!("let {parameter}")), "{start}{rest}");
            }
        }
    }
}

#[test]
fn the_components_of_a_prelude_are_listed_with_their_parameters() {
    let lines: String = (1..=11).map(|n| format!("        Text(\"{n}\")\n")).collect();
    let source = format!(
        r#"component Empty {{
    Spacer()
}}

component Card(
    title: string,
    counts: [string: int] = ["a": 1, "b": (2 + 3)],
    tags: [string]? = [fmt("x", "y"), "z"],
    flag: bool = false
) {{
    VStack {{
        Text(title)
{lines}    }}
}}"#
    );
    let entries = loom_compiler::language::entries::prelude(&source, "", "");
    let [empty, card] = &entries[..] else { panic!("{} entries", entries.len()) };
    assert_eq!((empty.name.as_str(), empty.signature.as_str(), empty.parameters.len()), ("Empty", "Empty()", 0));
    assert_eq!(empty.insert.as_deref(), Some("Empty()"));
    assert_eq!(card.name, "Card");
    let parameters: Vec<_> = card.parameters.iter().map(|p| (p.name.as_str(), p.ty.as_deref(), p.default.as_deref(), p.is_optional)).collect();
    let expected = [
        ("title", Some("string"), None, false),
        ("counts", Some("[string: int]"), Some("[\"a\": 1, \"b\": (2 + 3)]"), true),
        ("tags", Some("[string]?"), Some("[fmt(\"x\", \"y\"), \"z\"]"), true),
        ("flag", Some("bool"), Some("false"), true),
    ];
    assert_eq!(parameters, expected);
}

#[test]
fn the_body_of_a_function_completes_like_a_handler() {
    let labels = |declaration: &str, typed: &str| -> Vec<String> {
        let start = format!("import scroll\nimport time\nstate unread = 3\n{declaration} {{\n    unread = 0\n    {typed}");
        labels(&start, "\n}\nVStack { Text(str(unread)) }").into_iter().filter(|label| label != "jumpToBottom").collect()
    };
    let handler = "on jumpToBottom()";
    assert_eq!(labels(handler, "scroll.to"), ["to", "toOffset"]);
    assert_eq!(labels(handler, "await time."), ["sleep"]);
    let statements = labels(handler, "");
    for name in ["unread", "scroll", "after", "emit", "withAnimation", "return", "if", "for"] {
        assert!(statements.iter().any(|label| label == name), "{name}");
    }
    for name in ["VStack", "component", "state", "import"] {
        assert!(!statements.iter().any(|label| label == name), "{name}");
    }
    for declaration in ["func jumpToBottom()", "func jumpToBottom() -> bool", "async func jumpToBottom()"] {
        for typed in ["", "e", "scroll.", "scroll.to", "unread.", "await ", "await time.", "if unread > 0 { scroll."] {
            assert_eq!(labels(declaration, typed), labels(handler, typed), "{declaration} {{ {typed}");
        }
    }
}

fn labels_with(source: &str, cursor: usize, resolver: Resolver<'_>) -> Vec<String> {
    query_with(source, cursor, Some(resolver), |data| data.complete().1).into_iter().map(|item| item.label).collect()
}

#[test]
fn an_action_is_offered_the_functions_and_constants_of_its_modules() {
    let modules: Resolver<'_> = &|path, _| {
        let text = "component Tile { Text(1) }\nlet longest = 3\nfunc shorten(text) = slice(text, 0, longest)";
        Ok(ModuleSource { id: path.into(), text: text.into() })
    };
    for declaration in ["on rename(text)", "func rename(text)"] {
        let start = format!("import kit from \"./kit.loom\"\nimport \"./parts.loom\"\nstate title = \"\"\n{declaration} {{\n    title = ");
        let source = format!("{start}shorten(text) + kit.shorten(text) + str(longest)\n}}\nText(title)");
        assert!(build(&source, Some(modules)).is_ok(), "{declaration}");
        let labels = labels_with(&source, start.encode_utf16().count(), modules);
        assert!(["kit", "shorten", "longest"].iter().all(|name| labels.iter().any(|label| label == name)), "{declaration}");
        assert!(!labels.iter().any(|label| label == "Tile"), "{declaration}");
    }
}

#[test]
fn a_date_offers_its_members_when_only_an_annotation_names_a_type() {
    for declaration in [
        "state seed: int = 0",
        "let seed: int = 0",
        "var seed: int = 0",
        "func read(d: date) = d",
        "func one() -> int = 1",
        "func identity<T>(a) = a",
    ] {
        for rest in [")", "", ")\nText(\""] {
            assert_eq!(labels(&format!("{declaration}\nText(dateParse(\"type\").se"), rest), ["seconds"], "{declaration}");
        }
    }
}

#[test]
fn hover_on_an_enum_lists_its_cases_without_their_types() {
    let source = "type Ticket { title: string }\nenum Selection { empty, ticket(Ticket) }\nstate selection: Selection = Selection.Ticket";
    let (_, entry) = query(source, position(source, "Selection ="), |data| data.documentation()).unwrap();
    assert_eq!(entry.summary, "Document enum with cases: empty, ticket.");
    let payload = query(source, position(source, "Selection.Ticket") + "Selection.Ticke".len(), |data| data.documentation());
    assert!(payload.is_none_or(|(_, entry)| entry.kind != "enumCase"));
}

#[test]
fn an_import_is_read_again_for_each_question() {
    let source = "import parts from \"./parts.loom\"
type Item { label: string }
type Wrapper { item: Item }
state box: Wrapper = [\"item\": [\"label\": \"Value\"]]
Text(box.item.";
    let labels = |module: &'static str| {
        let resolver: Resolver<'_> = &|path, _| Ok(ModuleSource { id: path.into(), text: module.into() });
        labels_with(&format!("{source}l)"), source.encode_utf16().count() + 1, resolver)
    };
    assert_eq!(labels("component Tile { Text(1) }"), ["label"]);
    assert!(!labels("component Tile {").iter().any(|label| label == "label"));
}

#[test]
fn a_module_is_read_from_its_first_whole_import() {
    let line = "import parts from \"./one.loom\"\r\n";
    let next = "import parts from \"./two.loom\"\r\n";
    let labels = |name: &str, imports: &str| {
        let resolver: Resolver<'_> = &|path, _| {
            let component = if path == "./one.loom" { name } else { "Second" };
            Ok(ModuleSource { id: path.into(), text: format!("component {component} {{ Text(1) }}") })
        };
        let text = format!("{imports}parts.");
        labels_with(&text, text.encode_utf16().count(), resolver)
    };
    assert_eq!(labels("First", &format!("{line}{next}")), ["First"]);
    assert_eq!(labels("Revised", &format!("{line}{next}")), ["Revised"]);
    assert_eq!(labels("Revised", &format!("{line}¿\r\n{next}")), ["Revised"]);
    assert!(!labels("First", &format!("¿\r\n{next}")).iter().any(|label| label == "Second"));
    assert_eq!(labels("First", next), ["Second"]);
}

#[test]
fn the_help_of_a_function_follows_the_path_of_its_import() {
    let prefix = format!("{}\n", " ".repeat(300));
    let parameters = |code: &str, one: &str| -> Option<(Vec<String>, Vec<String>)> {
        let resolver: Resolver<'_> = &|path, _| {
            let field = if path == "./one.loom" { one } else { "other" };
            Ok(ModuleSource { id: path.into(), text: format!("func captionFor({field}: string) -> string = {field}") })
        };
        let cursor = code.encode_utf16().count();
        let names = |entry: &Entry| entry.parameters.iter().map(|parameter| parameter.name.clone()).collect();
        let help = query_with(code, cursor, Some(resolver), |data| data.help(cursor).map(|help| names(&help.entry)));
        let hover = query_with(code, cursor - 2, Some(resolver), |data| data.documentation().map(|(_, entry)| names(&entry)));
        assert_eq!(help.is_some(), hover.is_some());
        help.zip(hover)
    };
    for one in ["first", "second", "third"] {
        let code = format!("{prefix}import \"./one.loom\"\nText(captionFor(");
        assert_eq!(parameters(&code, one), Some((vec![one.into()], vec![one.into()])));
    }
    let code = format!("{prefix}import \"./two.loom\"\nText(captionFor(");
    assert_eq!(parameters(&code, "first").unwrap().0, ["other"]);
    assert_eq!(parameters(&format!("{prefix}¿\nimport \"./two.loom\"\nText(captionFor("), "first"), None);
}

#[test]
fn the_functions_of_a_built_in_module_are_offered_without_a_file() {
    let source = "import vectors from \"loom:vec2\"\nText(vectors.dot([1, 2], [3, 4]))";
    let member = position(source, "dot");
    let qualified = |entry: &Entry| entry.title().to_owned();
    let offered = |source: &str, cursor| query(source, cursor, |data| data.complete().1);
    assert!(offered(source, member + 2).iter().any(|item| item.label == "dot" && qualified(&item.doc) == "vectors.dot"));
    let help = query(source, position(source, "[3, 4]"), |data| data.help(position(source, "[3, 4]")).unwrap().entry.signature.clone());
    assert_eq!(help, "vectors.dot(a, b)");
    assert_eq!(query(source, member + 1, |data| qualified(&data.documentation().unwrap().1)), "vectors.dot");
    assert!(query(source, member, |data| data.browser_modules()).iter().any(|item| qualified(&item.doc) == "vectors.dot"));
    let plain = "import \"loom:vec2\"; Text(madd([1, 2], [3, 4], 2))";
    assert!(offered(plain, position(plain, "madd") + 3).iter().any(|item| item.doc.signature == "madd(a, b, k)"));
    let unknown = "import vectors from \"loom:unknown\"; Text(vectors.dot([1, 2], [3, 4]))";
    assert!(!offered(unknown, position(unknown, "dot") + 2).iter().any(|item| qualified(&item.doc) == "vectors.dot"));
    assert_eq!(build(source, None).unwrap().nodes.len(), 1);
}

#[test]
fn fields_cases_and_members_of_a_module_are_offered() {
    let message = "type Message { text: string, date: int? }\nstate messages: [Message] = [[\"text\": \"Hello\"]]\n";
    assert_eq!(labels(&format!("{message}VStack {{ for message in messages {{ Text(message.te"), ") } }"), ["text", "date"]);
    let envelope = "type Message { text: string }\ntype Envelope { message: Message }\nstate envelope: Envelope = [\"message\": [\"text\": \"Hello\"]]\n";
    assert_eq!(labels(&format!("{envelope}Text(envelope[\"message\"].te"), ")"), ["text"]);
    assert_eq!(labels("enum Tab { all, unread }\nText(Tab.", ")"), ["all", "unread", "allCases"]);
    assert_eq!(labels("enum Mode { idle, busy }\nstate mode: Mode = .idle\nButton(\"Go\") { mode = .", " }"), ["idle", "busy"]);
    assert_eq!(labels("type Item { title: string }\nstate item: Item = [\"title\": \"a\"]\nText(item?.", ")"), ["title"]);
    let resolver: Resolver<'_> = &|path, _| Ok(ModuleSource { id: path.into(), text: "component Tile { Text(1) }; let title = \"Inbox\"".into() });
    let source = "import parts from \"./parts.loom\"\nparts.";
    assert_eq!(labels_with(source, source.len(), resolver), ["Tile", "title"]);
    let shown = query_with(source, 0, Some(resolver), |data| {
        data.browser_modules().iter().map(|item| (item.doc.title().to_owned(), item.doc.insert.clone())).collect::<Vec<_>>()
    });
    assert_eq!(shown.iter().map(|item| item.0.as_str()).collect::<Vec<_>>(), ["parts.Tile", "parts.title"]);
    assert_eq!(shown[1].1.as_deref().unwrap_or("parts.title"), "parts.title");
}
