use loom_compiler::{
    ModuleSource, Options, Trust, compile_with_performance_checks, libraries::Libraries,
};

fn found(library: &str, page: &str) -> Vec<(String, Vec<String>)> {
    let libraries = Libraries::standard();
    let resolver = |_: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: "kit.loom".into(),
            text: library.into(),
        })
    };
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile_with_performance_checks(page, &options)
        .unwrap_or_else(|e| panic!("{page}: {e}"))
        .warnings
        .into_iter()
        .filter(|w| w.message.contains("goes through the whole list "))
        .map(|w| {
            let edits = w.fix.map_or_else(Vec::new, |f| f.0.into_iter().map(|e| e.new).collect());
            (w.message.split(' ').next().unwrap().to_owned(), edits)
        })
        .collect()
}

fn page(import: &str, value: &str) -> String {
    format!(
        "{import}\nstate items = []\nVStack {{ List {{ for row in items key row.id {{ Text(\"\\({value}) \\(row.id)\") }} }} }}\n"
    )
}

const LIBRARY: &str = "let root = 0
func same(a, b) = a == b
";

#[test]
fn imported_names_keep_the_repeated_search_warning() {
    for (plain, aliased) in [
        ("count(items, x => same(x.parent, 0))", "count(items, x => k.same(x.parent, 0))"),
        ("count(items, x => x.parent == root)", "count(items, x => x.parent == k.root)"),
    ] {
        let pasted = found("", &page(LIBRARY, plain));
        assert_eq!(pasted.len(), 1, "{plain}");
        assert_eq!(found(LIBRARY, &page("import \"./kit.loom\"", plain)), pasted, "{plain}");
        let alias = found(LIBRARY, &page("import k from \"./kit.loom\"", aliased));
        assert_eq!(alias.len(), 1, "{aliased}");
        assert!(!alias[0].1.is_empty(), "{alias:?}");
    }
}

#[test]
fn imported_row_dependent_calls_stay_quiet() {
    let page = page("import \"./kit.loom\"", "count(items, x => same(x.parent, row.id))");
    assert!(found(LIBRARY, &page).is_empty());
}
