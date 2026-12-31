use crate::page::*;
use loom_compiler::{Record, Value, json, service};
use loom_runtime::{binary::DecodeProfile, document::decode};

const STEPS: &str = "the document takes more than 10000000 steps to compile";

fn numbers(count: usize) -> String {
    format!("[{}]", (0..count).map(|n| n.to_string()).collect::<Vec<_>>().join(", "))
}

fn joined(count: usize, separator: &str, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(separator)
}

fn nodes_read(source: &str) -> usize {
    let bytes = compile(source).encoded().unwrap();
    decode(&bytes, DecodeProfile::Bundled).unwrap().tree.nodes.len()
}

fn work_with(prelude: &str, source: &str) -> i64 {
    let request = record([
        ("operation", "compile".into()),
        ("trust", "app".into()),
        ("prelude", prelude.into()),
        ("source", source.into()),
        ("modules", false.into()),
        ("lints", false.into()),
        ("checks", false.into()),
        ("prune", false.into()),
        ("resources", false.into()),
    ]);
    let bytes = service::request(json::encode(&request).unwrap().as_bytes(), &|_, _| None).unwrap();
    let line = bytes.iter().position(|&byte| byte == b'\n').unwrap();
    let header = json::read(&bytes[..line], 1 << 20, 16, true).unwrap();
    let header: &Record = header.as_record().unwrap();
    let failure = header.get("failure").filter(|failure| **failure != Value::Null);
    assert!(failure.is_none(), "{failure:?}");
    header.get("spent").unwrap().as_int().unwrap()
}

fn work(source: &str) -> i64 {
    work_with("", source)
}

#[test]
fn components_that_double_stop_at_the_limit_of_views() {
    let doubling = |levels: usize, leaf: &str, body: &dyn Fn(String) -> String| {
        let components: String = (1..levels).map(|n| format!("component C{n}() {{ {} }}\n", body(format!("C{}", n - 1)))).collect();
        format!("component C0() {{ {leaf} }}\n{components}C{}() {{ Text(\"a\") }}", levels - 1)
    };
    let pages: [(&str, &dyn Fn(usize) -> String); 3] = [
        ("component C0", &|n| doubling(n, "Text(\"a\")", &|name| format!("VStack {{ {name}()\n{name}() }}"))),
        ("component C0", &|n| doubling(n, "", &|name| format!("{name}()\n{name}()"))),
        ("slot content", &|n| doubling(n, "content", &|name| format!("{name}() {{ content\ncontent }}"))),
    ];
    for (name, page) in pages {
        let error = built(&page(20), None, &[]).err().unwrap();
        assert_eq!(error.message, format!("{name} expands the document to more than 200000 views"));
        assert!(error.line > 0);
        nodes_read(&page(10));
    }
}

#[test]
fn a_document_just_under_the_limit_of_views_is_read() {
    let grid = |views| {
        let items = numbers(256);
        format!("VStack {{ inline for a in {items} {{ inline for b in {items} {{ {}}} }} }}", "Text(\"a\")\n".repeat(views))
    };
    assert_eq!(nodes_read(&grid(3)), 196_609);
    assert_eq!(refusal(&grid(4)), "inline for expands the document to more than 200000 views");
}

#[test]
fn parameters_that_double_the_work_of_the_one_before_stop_the_compile() {
    let chain = |count: usize, next: &dyn Fn(String) -> String| {
        joined(count, ", ", |n| if n == 0 { "p0 = [1]".into() } else { format!("p{n} = {}", next(format!("p{}", n - 1))) })
    };
    let types = |n: usize| {
        let parameters = chain(n, &|p| format!("{p} + {p}"));
        format!("component C({parameters}, last: [number] = p{}) {{ Text(\"a\") }}\nC()", n - 1)
    };
    let sizes = |n: usize| {
        let parameters = chain(n, &|p| format!("[{p}, {p}, {p}, {p}]"));
        format!("func one(x) = 1\ncomponent C({parameters}) {{ Text(str(one(p{}))) }}\nC()", n - 1)
    };
    let checks = |n: usize| {
        let parameters = chain(n, &|p| format!("[{p}, {p}]"));
        let kind = format!("{}number{}", "[".repeat(n), "]".repeat(n));
        format!("component C({parameters}, last: {kind} = p{}) {{ Text(\"a\") }}\nVStack {{ inline for a in [1] {{ C() }} }}", n - 1)
    };
    let closures = |n: usize| {
        let components: String = (1..n).map(|k| format!("component C{k}(p) {{ C{}(p: map(p, a => p)) }}\n", k - 1)).collect();
        format!("component C0(p) {{ Text(str(p)) }}\n{components}VStack {{ inline for i in [1] {{ C{}(p: [1, 2]) }} }}", n - 1)
    };
    let refused = [types(40), sizes(15), checks(24), closures(30)];
    let accepted = [types(10), sizes(5), checks(5), closures(5)];
    let deep = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        assert!(refused.iter().all(|source| refusal(source) == STEPS));
        accepted.iter().for_each(|source| drop(compile(source)));
    });
    deep.unwrap().join().unwrap();
}

#[test]
fn every_kind_of_compile_work_is_counted() {
    let list = |item: &str| format!("[{}]", joined(100, ", ", |_| item.into()));
    let lines = |line: &dyn Fn(usize) -> String| joined(100, "\n", line);
    let same = |line: &str| joined(100, "\n", |_| line.into());
    let name = format!("R{}", "a".repeat(1000));
    let parameters = joined(100, ", ", |n| format!("p{n}"));
    let record = |value: &str| format!("[{}]", joined(100, ", ", |n| format!("\"f{n}\": {value}")));
    let shape = format!("type R {{ {} }}\n", joined(100, ", ", |n| format!("f{n}: number")));
    let cases = joined(100, ", ", |n| format!("c{n}"));
    let ones = joined(100, ", ", |_| "1".into());
    let copies = |value: &str| format!("VStack {{\nlet v = {value}\n{}\nText(\"a\")\n}}", lines(&|n| format!("let w{n} = v")));
    let svg = |body: &str| format!("Svg(\"\"\"<svg viewBox='0 0 9 9'>{body}</svg>\"\"\")");
    let dashes = "1 ".repeat(500);
    let first_is_a_list = record("s").replace("\"f0\": s", "\"f0\": [1]");
    let kinds: &[(&str, i64, String)] = &[
        ("expression", 55, format!("state s = 1\nText(\"a\").opacity(count({}))", list("s"))),
        ("constant", 1000, "Text(str(sum(map(range(1000), x => x))))".into()),
        ("constant list", 60_000, "state s = [\"a\": range(100000)]\nText(\"a\")".into()),
        ("copied constant", 55_000, copies("range(1000)")),
        ("copied record that shares its parts", 25_000, copies("reduce(range(8), 1, (a, x) => [\"a\": a, \"b\": a])")),
        ("copied list that shares its parts", 25_000, copies("reduce(range(8), 1, (a, x) => [a, a])")),
        ("copied text", 2000, copies(&format!("\"{}\" + \"y\"", "x".repeat(1000)))),
        ("constant in an action", 55_000, format!("state t = 1\nVStack {{\nlet v = range(1000)\n{}\n}}", same("Text(\"a\").onTap { emit(\"e\", [v, t]) }"))),
        ("meta list that reads a state", 55_000, "state s = 1\nmeta k = slice(range(100000), 0, s * 90000)\nText(\"a\")".into()),
        ("meta value that reads a state", 1000, "state s = 1\nmeta k = sum(map(range(1000), x => x * s))\nText(\"a\")".into()),
        ("repeated argument", 5500, format!("state s = 1\ncomponent C(p) {{\n{}\n}}\nC(p: {})", same("Text(\"a\").onTap { emit(\"e\", p) }"), list("s"))),
        ("literal", 55, format!("for x in {} {{ Text(\"a\") }}", list("1"))),
        ("modifier", 55, format!("Text(\"a\"){}", ".opacity(1)".repeat(100))),
        ("statement", 150, format!("state t = false\nText(\"a\").onTap {{\n{}\n}}", same("t = !t"))),
        ("exclusive statement", 150, format!("state t = false\nText(\"a\").onTap(exclusive: true) {{\n{}\n}}", same("t = !t"))),
        ("condition", 150, format!("VStack {{\n{}\nText(\"a\")\n}}", same("if false { Text(\"a\") }"))),
        ("let", 100, format!("VStack {{\n{}\nText(\"a\")\n}}", lines(&|n| format!("let v{n} = 1")))),
        ("parameter", 55, format!("component C({}) {{ Text(\"a\") }}\nC()", joined(100, ", ", |n| format!("p{n} = 1")))),
        (
            "default value",
            5500,
            format!("component C({}) {{ Text(\"a\") }}\nC()", joined(100, ", ", |n| if n == 0 { "p0 = 1".into() } else { format!("p{n} = p{}", n - 1) })),
        ),
        ("enum cases", 55, format!("enum E {{ {cases} }}\nText(str(count(E.allCases)))")),
        ("enum case from text", 200, format!("enum E {{ {cases} }}\nstate s = \"a\"\nText(str(E.from(s)))")),
        ("argument name", 2500, format!("component C({parameters}) {{ Text(\"a\") }}\nC({})", joined(100, ", ", |n| format!("p{n}: 1")))),
        ("view call", 100, format!("VStack {{\n{}\n}}", same("Text(\"a\")"))),
        ("closure", 400, format!("Text(str(map([1], x => {})))", joined(100, " + ", |_| "x".into()))),
        ("inlined function", 950, format!("state s = 1\nfunc f(x) = x + 1\nVStack {{\n{}\n}}", same("Text(str(f(s)))"))),
        ("record argument of a function", 200, format!("state s = 1\nfunc f(r) = r.f0 + r.f1\nText(str(f({})))", record("s"))),
        ("looked-up list", 250, format!("component C(p) {{ VStack {{\n{}\n}} }}\nC(p: [1])", same("inline for a in p { Text(\"a\") }"))),
        ("binding", 100, format!("state t = 1\ncomponent W(v) {{ Text(\"a\").onTap {{ v = 2 }} }}\nVStack {{\n{}\n}}", same("W(v: $t)"))),
        ("type", 400, format!("component C(p: [number]) {{ Text(\"a\") }}\nC(p: {})", list("1"))),
        ("generic type", 650, format!("func id<T>(x: T) -> T = x\ncomponent C(p: [number]) {{ Text(\"a\") }}\nC(p: {})", list("id(1)"))),
        ("record type", 550, format!("{shape}component C(p: R) {{ Text(\"a\") }}\nC(p: {})", record("1"))),
        (
            "changed record type",
            1000,
            format!("{shape}component C(q: R) {{ D(p: mergeRecord(q, {0})) }}\ncomponent D(p: R?) {{ Text(\"a\") }}\nC(q: {0})", record("1")),
        ),
        (
            "record type as a dictionary",
            650,
            format!("{shape}component C(q: R) {{ D(p: mergeRecord([\"a\": 1], q)) }}\ncomponent D(p: [string: number]) {{ Text(\"a\") }}\nC(q: {})", record("1")),
        ),
        ("record field", 60, format!("state s = 1\ncomponent C(r) {{ Text(str(r.f0)) }}\nC(r: {})", record("s"))),
        (
            "record field in inline for",
            60,
            format!("state s = 1\ncomponent C(r) {{ Text(\"a\") }}\nVStack {{ inline for a in [{first_is_a_list}] {{ inline for b in a.f0 {{ Text(\"a\") }} }} }}"),
        ),
        (
            "record field in an action",
            100,
            format!("state s = 1\ncomponent W(v) {{ Text(\"a\").onTap {{ v = 2 }} }}\ncomponent C(r) {{ W(v: r.f0) }}\nC(r: {})", record("$s")),
        ),
        ("slice", 60, format!("state s = 1\ncomponent C(p) {{ inline for x in slice(slice(p, 0, 100), 0, 1) {{ Text(\"a\") }} }}\nC(p: {})", list("s"))),
        (
            "slot names",
            700,
            format!(
                "component C(isOpen) {{\nif isOpen {{ Text(\"a\") }}\n{}\n}}\n{}",
                lines(&|n| format!("slot p{n}()")),
                format!("C(isOpen: false) {{ {} }}\n", lines(&|n| format!("slot p{n} {{ Text(\"a\") }}"))).repeat(3)
            ),
        ),
        ("slot name", 150, format!("component C() {{\nText(\"b\")\nif false {{\n{}\n}}\n}}\nC() {{ Text(\"a\") }}", same("Text(\"a\")"))),
        ("copied component", 10_000, format!("component C() {{ VStack {{\n{}\n}} }}\nVStack {{\n{}\n}}", same("Text(\"a\")"), same("C()"))),
        (
            "argument of a copied component",
            10_000,
            format!("state s = 1\ncomponent C(p) {{ VStack {{ Text(\"a\") Text(\"b\") Text(\"c\") }} }}\nVStack {{\n{}\n}}", same(&format!("C(p: {})", list("s")))),
        ),
        ("child that is not shown", 55, format!("component C() {{ Text(\"b\") }}\nC() {{\n{}\n}}", same("Text(\"a\")"))),
        (
            "slot parameter",
            2500,
            format!("component C() {{ VStack {{ slot row({ones}) }} }}\nC() {{ slot row({parameters}) {{ Text(\"a\") }} }}"),
        ),
        (
            "slot argument",
            8000,
            format!("component C() {{ VStack {{\n{}\n}} }}\nC() {{ slot row({parameters}) {{ Text(\"a\") }} }}", same(&format!("slot row({ones})"))),
        ),
        ("declared type", 60, format!("VStack {{\nlet v: {}number{} = []\nText(\"a\")\n}}", "[".repeat(100), "]".repeat(100))),
        (
            "JSON schema of an enum",
            550,
            format!("enum E {{ {cases} }}\ntype R {{ {} }}\nfunc read(x) = jsonDecode(x, R)\nText(\"a\")", joined(10, ", ", |n| format!("f{n}: E"))),
        ),
        (
            "long type name",
            4000,
            format!(
                "type {name} {{ v: number }}\nfunc make() -> [{name}] = []\ncomponent C(p: [{name}], n: number) {{ Text(\"a\") }}\nVStack {{\n{}\n}}",
                lines(&|n| format!("C(p: make(), n: {n})"))
            ),
        ),
        (
            "closure that reads a state",
            7000,
            format!("state s = 1\nfunc f() = [{ones}, s]\nVStack {{\n{}\n}}", lines(&|n| format!("Text(str(map([1], x => [{n}, f()])))"))),
        ),
        ("drawing", 900, svg(&"<rect width='1' height='1'/>".repeat(100))),
        (
            "drawn elements",
            2700,
            svg(&format!(
                "<defs><g id='a0'><g opacity='0.{}'/></g>{}</defs><use href='#a7'/>",
                "5".repeat(98),
                (1..8).map(|n| format!("<g id='a{n}'><use href='#a{0}'/><use href='#a{0}'/></g>", n - 1)).collect::<String>()
            )),
        ),
        ("points of a drawing", 20_000, svg(&format!("<defs><path id='p' d='M0 0{}'/></defs>{}", "h1".repeat(100), "<use href='#p'/>".repeat(100)))),
        (
            "style sheet of a drawing",
            7000,
            svg(&format!("<style>{}</style>{}", ".c{fill:red}".repeat(100), "<path class='c'/>".repeat(100))),
        ),
        (
            "declarations of a drawing",
            14_000,
            svg(&format!("<style>.c{{{}}}</style>{}", "fill:red;".repeat(1000), "<path class='c'/>".repeat(100))),
        ),
        (
            "important declarations of a drawing",
            12_000,
            svg(&format!("<style>.c{{stroke-dasharray:{dashes}!important}}</style>{}", "<path class='c'/>".repeat(100))),
        ),
        (
            "markers of a drawing",
            12_000,
            svg(&format!(
                "<g stroke-dasharray='{dashes}'><marker id='m'><path d='M0 0h1'/></marker></g>{}",
                "<path marker-start='url(#m)' d='M0 0h1'/>".repeat(100)
            )),
        ),
        (
            "gradients of a drawing",
            12_000,
            svg(&format!(
                "<linearGradient id='c'><stop offset='0.{}'/></linearGradient>{}",
                "0".repeat(1000),
                "<path fill='url(#c)' d='M0 0h1'/>".repeat(100)
            )),
        ),
        (
            "attributes without a value",
            12_000,
            svg(&format!("<defs><g id='s' {}/></defs>{}", joined(200, " ", |n| format!("a{n}=''")), "<use href='#s'/>".repeat(100))),
        ),
        (
            "referenced symbols of a drawing",
            12_000,
            svg(&format!("<symbol id='s' width='0' stroke-dasharray='{dashes}'/>{}", "<use href='#s'/>".repeat(100))),
        ),
        (
            "tiles of a pattern",
            900,
            "Svg(\"\"\"<svg viewBox='0 0 30 30'><pattern id='p' width='1' height='1' patternUnits='userSpaceOnUse'><path d='M0 0h1v1z'/></pattern><path fill='url(#p)' d='M0 0h30v30h-30z'/></svg>\"\"\")".into(),
        ),
        (
            "entities of a drawing",
            25_000,
            format!(
                "Svg(\"\"\"<!DOCTYPE svg [<!ENTITY e '{}'>]><svg viewBox='0 0 9 9'>{}</svg>\"\"\")",
                "a".repeat(1000),
                "<g data-a='&e;'/>".repeat(100)
            ),
        ),
        (
            "shapes that a mask cuts out",
            10_000,
            svg(&format!(
                "<mask id='m'><path fill='#fff' d='M0 0h9v9h-9z'/><path d='M1 1h1v1z'/></mask>{}",
                "<path mask='url(#m)' d='M0 0h9v9h-9z'/>".repeat(10)
            )),
        ),
    ];
    for (kind, least, source) in kinds {
        let spent = work(source);
        assert!(spent >= *least, "{kind}: {spent}");
    }
    assert!(work("Text(\"a\")") < 100);
}

#[test]
fn the_same_document_takes_the_same_work_in_a_later_compile() {
    let prelude = "let base = 100\nlet gap = base * 2";
    let source = "component Row(p = gap) { Text(\"a\").padding(p + sum(map(range(gap), x => x))) }\nVStack { Row()\nRow() }";
    let first = work_with(prelude, source);
    assert!(first > 100);
    assert_eq!([work_with(prelude, source), work_with(prelude, source)], [first, first]);
}

#[test]
fn a_type_with_too_many_levels_is_refused() {
    let result = format!("{}T{}", "[".repeat(90), "]".repeat(90));
    for calls in 1..=6 {
        let value = format!("{}1{}", "wrap(".repeat(calls), ")".repeat(calls));
        refusal(&format!("func wrap<T>(x: T) -> {result} = []\ncomponent C(name: string) {{ Text(name) }}\nC(name: {value})"));
    }
}

#[test]
fn a_list_around_the_deepest_declared_type_compiles() {
    let kind = format!("{}int?{}", "[".repeat(125), "]?".repeat(125));
    let list = format!("{}x{}", "[".repeat(60), "]".repeat(60));
    compile(&format!("state x: {kind} = null\nVStack {{ let y = {list}\nText(\"a\") }}"));
}

#[test]
fn a_long_chain_of_functions_keeps_the_kind_of_its_last_function() {
    let chain = |last: &str, shown: &str| {
        let calls: String = (1..2000).map(|n| format!("func f{n}(x) {{\nlet a = x\nf{}(x)\n}}\n", n - 1)).collect();
        format!("state s = 1\nfunc f0(x) {last}\n{calls}{shown}")
    };
    let action = "{ emit(\"done\", x) }";
    compile(&chain(action, "Text(\"a\").onTap { f1(s) }"));
    compile(&chain("= x", "Text(str(f1999(s)))"));
    assert_eq!(refusal(&chain(action, "Text(str(f1999(s)))")), "f1999 is an action function; call it inside an action");
}
