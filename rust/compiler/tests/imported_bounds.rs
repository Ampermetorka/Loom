use loom_compiler::{ModuleSource, Options, Prelude, Trust, compile_with_performance_checks, libraries::Libraries};

const KIT: &str = r#"let PAGE = 20
func latest(rows) = slice(rows, 0, PAGE)
func newest(rows) = latest(rows)
component Latest(messages) { VStack { for m in slice(messages, 0, PAGE) { Text(str(m)) } } }
"#;

fn eager(page: &str) -> usize {
    let libraries = Libraries::standard();
    let prelude = Prelude::parse("let growingLists = [\"messages\"]").unwrap();
    let resolver = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "/kit.loom".into(), text: KIT.into() });
    let options = Options {
        trust: Trust::App,
        prelude: Some(&prelude),
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile_with_performance_checks(&format!("state messages = []\nstate shown = 5\n{page}"), &options)
        .unwrap()
        .warnings
        .iter()
        .filter(|w| w.message.starts_with("This for loop builds every row at once"))
        .count()
}

#[test]
fn imported_constants_bound_a_slice() {
    for (import, prefix) in [("import \"./kit.loom\"", ""), ("import kit from \"./kit.loom\"", "kit.")] {
        let page = |body: &str| eager(&format!("{import}\n{}", body.replace('§', prefix)));
        for items in [
            "slice(messages, 0, §PAGE)",
            "slice(messages, 5, §PAGE)",
            "slice(messages, 0, min(shown, §PAGE))",
            "slice(messages, 0, min(§PAGE, shown))",
            "§latest(messages)",
            "§newest(messages)",
        ] {
            assert_eq!(page(&format!("VStack {{ for m in {items} {{ Text(str(m)) }} }}")), 0, "{import} {items}");
        }
        assert_eq!(page("§Latest(messages: messages)"), 0, "{import}");
        for items in ["slice(messages, §PAGE, count(messages))", "slice(messages, 0, §PAGE * shown)"] {
            assert_eq!(page(&format!("VStack {{ for m in {items} {{ Text(str(m)) }} }}")), 1, "{import} {items}");
        }
    }
}
