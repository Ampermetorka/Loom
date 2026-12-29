#![forbid(unsafe_code)]

use loom_compiler::{
    Document, DocumentFunction, Options, PropKey, Trust as CompileTrust,
    command::driver::Profile,
    compile, compile_with_source_map,
    libraries::{Libraries, Library},
};
use loom_runtime::{binary::DecodeProfile, document::decode, model::Trust, session::Session};
use loom_tools::overrides::checks::ScreenContract;
use std::collections::BTreeMap;

fn options(libraries: &Libraries) -> Options<'_> {
    Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    }
}

fn written(source: &str) -> (loom_compiler::Compiled, Document) {
    let libraries = Libraries::standard();
    let opts = options(&libraries);
    let (whole, _) = compile_with_source_map(source, &opts, None, false).unwrap();
    let built = compile(source, &opts).unwrap().document;
    let bytes = built.encoded().unwrap();
    let decoded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    assert_eq!(decoded.program.expressions.len(), built.exprs.len());
    (whole, built)
}

fn texts(document: &Document) -> Vec<String> {
    let bytes = document.encoded().unwrap();
    let session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let values = session.values();
    let mut out = Vec::new();
    for instance in session.instances() {
        let props = instance.properties.slice(session.properties()).unwrap();
        if let Some(prop) = props
            .iter()
            .rev()
            .find(|p| p.action.is_none() && p.key == PropKey::Text as u16)
        {
            out.push(values.text(prop.value).unwrap());
        }
    }
    out
}

#[test]
fn a_written_document_holds_only_the_functions_it_calls() {
    let (whole, written) = written(
        r#"state n = 2
func double(x) = x * 2
func half(x) = x / 2
func unused(list) = map(list, x => half(x) + n)
VStack { Text(str(double(n))) }"#,
    );
    assert!(written.exprs.len() < whole.document.exprs.len());
    assert!(written.encoded().unwrap().len() < whole.document.encoded().unwrap().len());
    assert!(matches!(
        whole.document_functions.get("half"),
        Some(DocumentFunction::Pure { arity: 1, .. })
    ));
}

#[test]
fn functions_that_call_each_other_stay() {
    let source = r#"state n = 5
func unused(x) = x + 1
func even(x) = x == 0 ? "even" : odd(x - 1)
func odd(x) = x == 0 ? "odd" : even(x - 1)
VStack { Text(even(n)) Text(join(map([1, 2, 3], x => str(x + n)), ",")) }"#;
    let (whole, written) = written(source);
    assert!(written.exprs.len() < whole.document.exprs.len());
    assert_eq!(texts(&written), texts(&whole.document));
}

#[test]
fn every_kind_of_action_is_written_as_if_the_unused_parts_were_never_there() {
    let mut libraries = Libraries::standard();
    let api = Library::from_json(
        r#"{"name":"api","summary":"Test library.","functions":[{"name":"api.fetch","parameters":["id"],"kind":"async","access":"public","summary":"Async fetch."},{"name":"api.feed","parameters":["id"],"kind":"source","access":"public","summary":"A source."}]}"#,
    )
    .unwrap();
    libraries.declare(api);
    let start = r#"import api
state n = 0
state open = false
state rows = [["id": 1, "title": "a"], ["id": 2, "title": "b"]]
state live = null from api.feed(n + 40)
state error = null
"#;
    let unused = r#"func scaled(x) = x * 31 + 7
func allScaled(list) = map(list, x => scaled(x) - 9)
"#;
    let hidden = r#"if false { Text(str(n - 77)).onTap { n = n * 78 + 79 } }"#;
    let rest = |h: &str| {
        format!(
            r#"func twice(x) = x * 2
on load(id) {{
    try {{ let row = await api.fetch(id + 1); rows.append(row) }} catch problem {{ error = problem }}
}}
on both() {{ live = await(timeout: n + 15) all(api.fetch(n + 2), api.fetch(n + 3)) }}
on opened(name) {{
    let job = after(n + 4) {{ n = twice(n) }}
    debounce("save" + name, 1) {{ rows[0].title = name }}
    job.cancel()
    if n > 5 {{ withAnimation(0.2) {{ open = !open }} }} else {{ rows[n + 1] = ["id": n + 6, "title": name]; rows.remove(n) }}
    for value in [3, 4] {{ n += value + 11 }}
    emit("opened", name, n + 12)
}}
VStack {{
  {h}
  Text(str(twice(n))).onTap {{ n += 13; open.toggle() }}
  for row in rows {{ Text(row.title).id(str(row.id + 14)) }}
}}"#
        )
    };
    let opts = options(&libraries);
    let full_source = format!("{start}{unused}{}", rest(hidden));
    let clean_source = format!("{start}{}", rest(""));
    let (whole, _) = compile_with_source_map(&full_source, &opts, None, false).unwrap();
    let (expected, _) = compile_with_source_map(&clean_source, &opts, None, false).unwrap();
    let written = compile(&full_source, &opts).unwrap().document;
    let other = compile(&clean_source, &opts).unwrap().document;
    assert!(whole.document.exprs.len() > expected.document.exprs.len());
    assert!(whole.document.actions.len() > expected.document.actions.len());
    assert_eq!(written.actions.len(), expected.document.actions.len());
    assert_eq!(written.nodes.len(), other.nodes.len());
    assert_eq!(written.exprs.len(), other.exprs.len());
    assert_eq!(written.encoded().unwrap(), other.encoded().unwrap());
    let written_deps: Vec<&[usize]> = written.exprs.iter().map(|e| e.deps()).collect();
    let other_deps: Vec<&[usize]> = other.exprs.iter().map(|e| e.deps()).collect();
    assert_eq!(written_deps, other_deps);
    let encoded = written.encoded().unwrap();
    let decoded = decode(&encoded, DecodeProfile::Bundled).unwrap();
    assert_eq!(decoded.program.expressions.len(), written.exprs.len());
    assert_eq!(decoded.program.actions.len(), written.actions.len());
}

#[test]
fn a_screen_file_is_written_without_unused_functions() {
    let dir = std::env::temp_dir().join(format!("loom-unused-expr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("page.loom");
    let profile = Profile::load(None, None, None, &[]).unwrap();
    let screen = |source: &str| -> Vec<u8> {
        std::fs::write(&file, source).unwrap();
        profile.compile_screen(&file, |_| Ok(())).unwrap().binary.unwrap()
    };
    let page = "state n = 0\nVStack { Text(str(n + 1)) }";
    let with_unused = format!("func unused(x) = x * 3 + 4\n{page}");
    assert_eq!(screen(&with_unused), screen(page));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_contract_sees_the_events_of_a_view_that_is_not_shown() {
    let (whole, written) = written(
        r#"state n = 0
component Row(name, shown = false) {
  VStack {
    if shown {
      Text(name).id("title").onTap { emit("opened", name) }
      Text(name).onTap { if n > 1 { withAnimation(0.2) { emit("closed") } } else { after(1) { emit("closed", name, n) } } }
      Text(name).onTap { n += 1 }
    }
  }
}
func unused(x) = x * 3 + 4
Row("a")"#,
    );
    assert!(written.exprs.len() < whole.document.exprs.len());
    assert!(written.actions.len() < whole.document.actions.len());
    let contract_written = ScreenContract::new(&written);
    let contract_whole = ScreenContract::new(&whole.document);
    assert_eq!(contract_written, contract_whole);
    assert_eq!(
        contract_written.events,
        BTreeMap::from([
            ("closed".to_owned(), vec![0, 2]),
            ("opened".to_owned(), vec![1]),
        ])
    );
    assert_eq!(contract_written.ids, vec!["title".to_owned()]);
}
