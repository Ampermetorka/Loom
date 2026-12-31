#![forbid(unsafe_code)]

mod support;

use loom_compiler::{Record, Value, command::driver::Profile, json, screen_build::{Input, cache_inputs}, service};
use loom_runtime::{binary::DecodeProfile, document::decode, layout::tree::Kind, model::Trust, session::Session};
use std::{fs, path::Path};
use support::Folder;

fn module_source(source: &str) -> bool {
    let request = Value::Record(Record::from_pairs([
        ("operation".into(), "isModule".into()),
        ("source".into(), source.into()),
    ]));
    let bytes = service::request(json::encode(&request).unwrap().as_bytes(), &|_, _| None).unwrap();
    let newline = bytes.iter().position(|&b| b == b'\n').unwrap();
    let reply = json::read(&bytes[..newline], 1 << 20, 16, true).unwrap();
    reply.as_record().unwrap().get("result") == Some(&Value::Bool(true))
}

fn text(path: &Path) -> String {
    let bytes = fs::read(path).unwrap();
    let page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let root = page.instances().iter().find(|instance| instance.parent.is_none()).unwrap();
    assert_eq!(root.kind, Kind::Text as u8);
    let props = root.properties.slice(page.properties()).unwrap();
    let text = props.iter().find(|p| p.key == 0).unwrap();
    page.values().text(text.value).unwrap()
}

#[test]
fn screen_build_checks_module_declarations_without_prelude() {
    let root = Folder::new();
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, r#"component Badge { Text("New") }"#).unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let file = root.join("definition.loom");
    let compile = |source: &str| {
        fs::write(&file, source).unwrap();
        profile.compile_screen(&file, |_| Ok(()))
    };
    let module = "let answer = 42";
    assert!(module_source(module));
    assert!(compile(module).unwrap().binary.is_none());
    for (source, is_module, diagnostic) in [
        ("", false, "0:0: error: no views"),
        ("state answer = 42", false, "0:0: error: no views"),
        ("component {", false, "1:11: error: expected identifier"),
        ("let answer = 42\nlet answer = 43", true, "2:5: error: duplicate state answer"),
    ] {
        assert_eq!(module_source(source), is_module, "{source}");
        let failure = compile(source).unwrap_err();
        let file_name = file.to_string_lossy();
        let file_name = if cfg!(windows) { file_name.replace('\\', "/") } else { file_name.into_owned() };
        assert_eq!(failure, format!("{file_name}:{diagnostic}"), "{source}");
    }
}

#[test]
fn folder_build_rechecks_shared_input_after_change() {
    let root = Folder::new();
    let source = root.join("Loom");
    let imports = source.join("Shared");
    let output = root.join("Output");
    let cache = root.join("Cache");
    fs::create_dir_all(&imports).unwrap();
    let module = imports.join("title.loom");
    let set_module = |title: &str| {
        fs::write(&module, format!(r#"component Title {{ Text("{title}") }}"#)).unwrap();
    };
    set_module("First");
    for name in ["left", "right"] {
        fs::write(source.join(format!("{name}.loom")), format!("import {name} from \"./Shared/title.loom\"\n{name}.Title()")).unwrap();
    }
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let build = || {
        let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    let titles = || ["left", "right"].map(|name| text(&output.join(format!("{name}.loomb"))));
    assert_eq!(build(), ["left.loom", "right.loom"]);
    assert_eq!(titles(), ["First", "First"]);
    assert!(build().is_empty());
    set_module("Second");
    assert_eq!(build(), ["left.loom", "right.loom"]);
    assert_eq!(titles(), ["Second", "Second"]);
}

#[test]
fn cache_inputs_keep_distinct_bytes_and_conflicting_reads() {
    let root = Input::new("main.loom", Some("Spacer()"));
    let first = Input::new("Café.svg", Some("one"));
    let changed = Input::new(&first.path, Some("two"));
    let other = Input::new("Cafe\u{301}.svg", Some("one"));
    let expected = [root.clone(), first.clone(), other.clone(), changed.clone()];
    let recorded = cache_inputs(vec![root, first.clone(), first, other, changed.clone(), changed]);
    assert_eq!(recorded, expected);
    assert_eq!(recorded.iter().map(|i| i.path.as_bytes()).collect::<Vec<_>>(),
               expected.iter().map(|i| i.path.as_bytes()).collect::<Vec<_>>());
}

#[test]
fn folder_build_restores_missing_cache_files_with_escaped_names() {
    let root = Folder::new();
    let source = root.join("Loom");
    let output = root.join("Output");
    let cache = root.join("Cache");
    fs::create_dir_all(&source).unwrap();
    let name = "demo.100% #é";
    let entry = format!("{name}.loom");
    let binary = format!("{name}.loomb");
    fs::write(source.join(&entry), r#"Text("Current")"#).unwrap();
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let build = || {
        let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    assert_eq!(build(), [entry.clone()]);
    let expected = fs::read(output.join(&binary)).unwrap();
    for file in [binary.clone(), format!("{name}.inputs"), "identity".into()] {
        assert!(build().is_empty());
        assert_eq!(fs::read(output.join(&binary)).unwrap(), expected);
        fs::remove_file(cache.join(file)).unwrap();
        assert_eq!(build(), [entry.clone()]);
        assert_eq!(fs::read(cache.join(&binary)).unwrap(), expected);
    }
}

fn read_paths(inputs: &Path) -> Vec<String> {
    let bytes = fs::read(inputs).unwrap();
    let record = json::read(&bytes, 1 << 12, 8, true).unwrap();
    let inputs = record.as_record().unwrap().get("inputs").unwrap().as_list().unwrap();
    inputs.iter().map(|input| input.as_record().unwrap().get("path").unwrap().text()).collect()
}

#[test]
fn a_file_that_two_modules_import_is_an_input_once() {
    let root = Folder::new();
    let (source, output, cache) = (root.join("Loom"), root.join("Output"), root.join("Cache"));
    let parts = source.join("Parts");
    fs::create_dir_all(&parts).unwrap();
    for branch in ["left", "right"] {
        fs::write(parts.join(format!("{branch}.loom")), "import shared from \"./leaf.loom\"; func label() = shared.caption()").unwrap();
    }
    let screen = "import left from \"./Parts/left.loom\"\nimport right from \"./Parts/right.loom\"\nText(left.label() + right.label())";
    for name in ["a", "b"] {
        fs::write(source.join(format!("{name}.loom")), screen).unwrap();
    }
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    for caption in ["One", "Two"] {
        fs::write(parts.join("leaf.loom"), format!("func caption() = \"{caption}\"")).unwrap();
        for compiled in [2, 0] {
            let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            assert_eq!(result.compiled.len(), compiled);
        }
        for name in ["a", "b"] {
            let screen = profile.compile_screen(&source.join(format!("{name}.loom")), |_| Ok(())).unwrap();
            let names = |paths: Vec<String>| -> Vec<String> {
                paths.iter().filter_map(|path| Some(Path::new(path).file_name()?.to_str()?.to_owned())).collect()
            };
            let page = format!("{name}.loom");
            let read = screen.inputs.iter().map(|input| input.path.clone()).collect();
            assert_eq!(names(read), [&page, "left.loom", "leaf.loom", "right.loom", "leaf.loom"]);
            let kept = read_paths(&cache.join(format!("{name}.inputs")));
            assert_eq!(names(kept)[..4], [&page, "left.loom", "leaf.loom", "right.loom"]);
            assert_eq!(text(&output.join(format!("{name}.loomb"))), caption.repeat(2));
        }
    }
}

#[test]
fn a_module_that_changes_during_a_build_is_read_again_by_the_next_screen() {
    let root = Folder::new();
    let (source, output, cache) = (root.join("Loom"), root.join("Output"), root.join("Cache"));
    fs::create_dir_all(source.join("Parts")).unwrap();
    let (module, middle) = (source.join("Parts/title.loom"), source.join("b.loom"));
    let library = |title: &str| format!("component Title {{ Text(\"{title}\") }}\n{}", " ".repeat(4096));
    let (first, second) = ("Café/Cafe\u{301}", "Cafe\u{301}/Café");
    let (original, replacement) = (library(first), library(second));
    assert_eq!(original.len(), replacement.len());
    fs::write(&module, &original).unwrap();
    for id in ["a", "c"] {
        fs::write(source.join(format!("{id}.loom")), "import cards from \"./Parts/title.loom\"\ncards.Title()").unwrap();
    }
    fs::write(&middle, "Text(\"Before\")").unwrap();
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let build = |change: Option<&str>| {
        profile.build_folder(&source, &output, &cache, "test", |_| {
            change.iter().for_each(|text| fs::write(&module, text).unwrap());
            Ok(())
        })
    };
    let compiled = |change| {
        let result = build(change);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    let title = |id: &str| text(&output.join(format!("{id}.loomb")));
    assert_eq!(compiled(None), ["a.loom", "b.loom", "c.loom"]);
    assert!(compiled(None).is_empty());
    fs::write(&middle, "Text(\"After\")").unwrap();
    assert_eq!(compiled(Some(&replacement)), ["b.loom", "c.loom"]);
    assert_eq!((title("a"), title("c")), (first.into(), second.into()));
    assert_eq!(compiled(None), ["a.loom"]);
    assert!(compiled(None).is_empty());

    fs::write(&middle, "Text(\"Retry\")").unwrap();
    let failed = build(Some(&replacement.replace("Text(", "Text)")));
    assert_eq!(failed.compiled, ["b.loom"]);
    assert_eq!(failed.errors.len(), 1);
    assert!(failed.errors[0].contains("title.loom:1:"), "{:?}", failed.errors);
    assert!(!output.join("c.loomb").exists() && !cache.join("c.inputs").exists());
    fs::write(&module, &replacement).unwrap();
    assert_eq!(compiled(None), ["c.loom"]);
}

#[test]
fn a_changed_family_builds_only_the_screens_that_name_it_through_their_modules() {
    let root = Folder::new();
    let (source, output, cache) = (root.join("Loom"), root.join("Output"), root.join("Cache"));
    fs::create_dir_all(source.join("Shared")).unwrap();
    for (name, text) in [
        ("chat", "ChatBubble(text: \"hi\")"),
        ("plain", "Card(title: \"plain\")"),
        ("rows", "import badges from \"./Shared/badges.loom\"\ncomponent Row(n) { badges.Badge(n: n) }"),
        ("screen", "import rows from \"./rows.loom\"\nrows.Row(n: 4)"),
        ("Shared/badges", "component Badge(n) { StarBadge(count: n) }"),
    ] {
        fs::write(source.join(format!("{name}.loom")), text).unwrap();
    }
    let build = |core: &str, chat: &str, stars: &str| {
        let prelude = root.join("prelude.loom");
        fs::write(&prelude, format!("{core}\n//@family chat\n{chat}\n//@family stars\n{stars}")).unwrap();
        let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
        let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    let families = |name: &str| {
        let paths = read_paths(&cache.join(format!("{name}.inputs")));
        paths.into_iter().filter(|path| path.starts_with("prelude:")).collect::<Vec<_>>()
    };
    let core = "component Card(title) { Text(title).padding(20) }";
    let (chat, stars) = ("component ChatBubble(text) { Card(title: text) }", "component StarBadge(count) { Text(\"\\(count)\") }");
    assert_eq!(build(core, chat, stars), ["chat.loom", "plain.loom", "rows.loom", "screen.loom"]);
    assert_eq!(families("plain"), ["prelude:"]);
    for name in ["rows", "screen"] {
        assert_eq!(families(name), ["prelude:", "prelude:stars"]);
    }
    assert_eq!(text(&output.join("screen.loomb")), "4");
    assert!(build(core, chat, stars).is_empty());
    let star = "component StarBadge(count) { Text(\"★\") }";
    assert_eq!(build(core, chat, star), ["rows.loom", "screen.loom"]);
    assert_eq!(text(&output.join("screen.loomb")), "★");
    let plain_chat = "component ChatBubble(text) { Text(text) }";
    assert_eq!(build(core, plain_chat, star), ["chat.loom"]);
    assert_eq!(build(&core.replace("20", "16"), plain_chat, star), ["chat.loom", "plain.loom", "rows.loom", "screen.loom"]);
}
