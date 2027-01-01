use super::*;
use crate::language_server::support::Folder;
use loom_compiler::{Options, Prelude, Trust, compile, libraries::Libraries};
use std::fs;

struct Host {
    folder: Folder,
    watch: Value,
    prelude: String,
    library: Option<String>,
    bundled: BTreeMap<String, String>,
    observed: BTreeSet<String>,
    documents: BTreeMap<String, Option<Vec<u8>>>,
    heard: Vec<String>,
    errors: Vec<String>,
}

const APP: &str = "packages/App/Sources/App";
const GREETING: &str = r#"{"name":"demo","functions":[{"name":"greeting","parameters":["name"],"kind":"pure","access":"app"}]}"#;
const GREETED: &str = "import kit from \"probe:kit\"\nimport demo\nChip(text: demo.greeting(kit.name))";

fn strings<'a>(items: impl IntoIterator<Item = &'a String>) -> Value {
    list(items.into_iter().cloned())
}

impl Host {
    fn new(prelude: &str) -> Self {
        let folder = Folder::new();
        fs::create_dir_all(folder.join(APP)).unwrap();
        fs::create_dir_all(folder.join("bundle")).unwrap();
        let watch = super::super::request(5, br#"{"action":"open","debounce":0.15,"longest":1}"#);
        assert_eq!(watch.state, crate::DONE);
        let host = Self {
            folder,
            watch: Value::Int(watch.id as i64),
            prelude: prelude.into(),
            library: None,
            bundled: BTreeMap::new(),
            observed: BTreeSet::new(),
            documents: BTreeMap::new(),
            heard: Vec::new(),
            errors: Vec::new(),
        };
        host.declare(&[], &[]);
        host.index();
        host
    }

    fn root(&self) -> String {
        inputs::root_path(&self.folder)
    }

    fn path(&self, name: &str) -> String {
        format!("{}/{name}", self.root())
    }

    fn screen(&self, id: &str) -> String {
        self.path(&format!("{APP}/{id}.loom"))
    }

    fn write(&self, id: &str, text: &str) -> String {
        let path = self.screen(id);
        fs::write(&path, text).unwrap();
        path
    }

    fn fields(&self, action: &str, fields: &[(&'static str, Value)]) -> Record {
        let mut request = Record::empty();
        request.set("action", Value::string(action));
        request.set("watch", self.watch.clone());
        request.set("root", Value::string(&self.root()));
        for (key, path) in [
            ("theme", "theme.json"),
            ("prelude", "Resources/prelude.loom"),
            ("libraries", "libraries.json"),
        ] {
            request.set(key, Value::string(&self.path(path)));
        }
        for (key, value) in fields {
            request.set(key, value.clone());
        }
        request
    }

    fn ask(&self, action: &str, fields: &[(&'static str, Value)]) -> Value {
        let reply = call(&Value::Record(self.fields(action, fields))).unwrap();
        json::read(reply.as_bytes(), 10_000, 8, true).unwrap()
    }

    fn send(&self, action: &str, fields: &[(&'static str, Value)], payload: &str) -> Vec<u8> {
        let mut text = String::new();
        json::write_value(&Value::Record(self.fields(action, fields)), &mut text);
        input(format!("{text}\0{payload}").as_bytes()).unwrap()
    }

    fn declare(&self, libraries: &[&str], modules: &[(&'static str, &str)]) {
        let mut host = Record::empty();
        if !libraries.is_empty() {
            let read = |text: &&str| json::read(text.as_bytes(), 100, 8, true).unwrap();
            host.set("libraries", Value::list(libraries.iter().map(read).collect()));
        }
        let modules = modules.iter().map(|(name, text)| ((*name).into(), Value::string(text)));
        host.set("modules", Value::Record(Record::from_pairs(modules)));
        let fields = [
            ("host", Value::Record(host)),
            ("bundledPrelude", Value::string(&self.prelude)),
        ];
        assert_eq!(self.ask("declare", &fields), Value::Bool(true));
    }

    fn index(&self) {
        self.ask("index", &[("poll", Value::Bool(true))]);
    }

    fn compilations(&self, id: &str) -> i64 {
        let Value::Int(count) = self.ask("compilations", &[("id", Value::string(id))]) else {
            panic!("no count of {id}");
        };
        count
    }

    fn register(&mut self, id: &str, bundled: &str) {
        let path = self.path(&format!("bundle/{id}.loom"));
        fs::write(&path, bundled).unwrap();
        self.bundled.insert(id.into(), path);
        self.reload(id, false);
    }

    fn reload(&mut self, id: &str, retry: bool) {
        let mut fields = vec![("id", Value::string(id)), ("retry", Value::Bool(retry))];
        if let Some(path) = self.bundled.get(id) {
            fields.push(("bundled", Value::string(path)));
        }
        match &*self.send("reload", &fields, "") {
            [] => {}
            [0, message @ ..] => self.errors.push(String::from_utf8(message.to_vec()).unwrap()),
            [1] => {
                self.documents.insert(id.into(), None);
            }
            [2, document @ ..] => {
                self.documents.insert(id.into(), Some(document.to_vec()));
            }
            other => panic!("{other:?}"),
        }
    }

    fn deliver(&mut self, paths: &[String], rescan: bool) {
        let fields = [
            ("changes", strings(paths)),
            ("rescan", Value::Bool(rescan)),
            ("now", Value::Int(0)),
        ];
        if self.ask("watch", &fields) != Value::Int(0) {
            self.flush();
        }
    }

    fn poll(&mut self) {
        let fields = [
            ("registered", strings(self.bundled.keys())),
            ("observed", strings(&self.observed)),
            ("now", Value::Int(0)),
        ];
        if self.ask("poll", &fields) != Value::Int(0) {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let effects = self.ask("effects", &[]);
        let reloads = |key| effects.field(key) == &Value::Bool(true);
        if reloads("reloadsPrelude") {
            let text = fs::read_to_string(self.path("Resources/prelude.loom"));
            let is_bundled = Value::Bool(text.is_err());
            self.send("prelude", &[("bundled", is_bundled)], &text.unwrap_or_default());
        }
        let library = fs::read_to_string(self.path("libraries.json")).ok();
        let libraries_changed = reloads("reloadsLibraries") && library != self.library;
        if libraries_changed {
            self.declare(library.as_deref().as_slice(), &[]);
            self.library = library;
        }
        if reloads("reloadsMocks") {
            self.heard.push(".mocks".into());
        }
        if reloads("reloadsAppearance") && self.ask("appearance", &[]) != Value::Null {
            self.heard.push(".appearance".into());
        }
        let known = self.bundled.keys().chain(self.documents.keys()).cloned();
        let fields = [
            ("known", list(known.collect::<BTreeSet<_>>())),
            ("observed", strings(&self.observed)),
            ("librariesChanged", Value::Bool(libraries_changed)),
        ];
        let plan = self.ask("plan", &fields);
        let ids = |key| {
            let items = plan.field(key).as_list().unwrap();
            items.iter().map(|id| id.as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        self.heard.extend(ids("notifications"));
        let retry = ids("retry");
        for id in ids("compile") {
            if self.bundled.contains_key(&id)
                || self.documents.contains_key(&id)
                || self.observed.contains(&id)
            {
                self.reload(&id, retry.contains(&id));
            }
        }
    }

    fn shows(&self, id: &str) -> Option<&[u8]> {
        self.documents.get(id)?.as_deref()
    }
}

fn built(source: &str) -> Vec<u8> {
    let options = Options {
        trust: Trust::App,
        prelude: Some(&Prelude::parse("").unwrap()),
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

#[test]
fn unchanged_source_is_not_compiled_again_and_a_change_publishes_once() {
    let mut host = Host::new("");
    let file = host.write("home", "Text(\"one\")");
    host.index();
    host.register("home", "");
    assert_eq!(host.compilations("home"), 1);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"one\")")));
    host.deliver(std::slice::from_ref(&file), false);
    host.deliver(&[], true);
    assert_eq!(host.compilations("home"), 1);
    host.write("home", "Text(\"two\")");
    host.deliver(&[file], false);
    assert_eq!(host.compilations("home"), 2);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"two\")")));
    assert_eq!(host.errors, [""; 0]);
}

#[test]
fn a_failed_compile_is_retried_on_a_rescan_and_keeps_the_last_document() {
    let mut host = Host::new("");
    let file = host.write("home", "Text(\"good\")");
    host.index();
    host.register("home", "");
    host.write("home", "Text(");
    host.deliver(&[file], false);
    assert_eq!(host.compilations("home"), 2);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"good\")")));
    host.deliver(&[], false);
    assert_eq!(host.compilations("home"), 2);
    host.deliver(&[], true);
    assert_eq!(host.compilations("home"), 3);
    assert_eq!(host.errors.len(), 2);
    assert!(host.errors[0].starts_with(&host.screen("home")), "{}", host.errors[0]);
}

#[test]
fn a_module_change_recompiles_the_screens_that_import_it() {
    let mut host = Host::new("");
    let words = host.write("words", "let word = \"one\"");
    host.write("parts", "import \"./words.loom\"\nlet label = word");
    host.write("home", "import parts from \"./parts.loom\"\nText(parts.label)");
    host.index();
    host.register("home", "");
    assert_eq!(host.compilations("home"), 1);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"one\")")));
    host.write("words", "let word = \"two\"");
    host.deliver(&[words], false);
    assert_eq!(host.compilations("home"), 2);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"two\")")));
}

#[test]
fn a_missing_module_is_named_and_its_arrival_compiles_the_screen() {
    let mut host = Host::new("");
    host.write("home", "import parts from \"./parts.loom\"\nText(parts.label)");
    host.index();
    host.register("home", "");
    assert_eq!(host.shows("home"), None);
    assert!(host.errors[0].contains("parts.loom"), "{}", host.errors[0]);
    let parts = host.write("parts", "let label = \"late\"");
    host.deliver(&[parts], false);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"late\")")));
}

#[test]
fn modules_stay_inside_the_folder_of_the_screen() {
    let mut host = Host::new("");
    fs::write(host.path("packages/App/Sources/secret.loom"), "let word = \"no\"").unwrap();
    host.write("home", "import \"../secret.loom\"\nText(word)");
    host.index();
    host.register("home", "");
    assert_eq!(host.shows("home"), None);
    assert!(
        host.errors[0].contains("module path leaves the source directory"),
        "{}",
        host.errors[0]
    );
}

#[test]
fn a_document_like_the_bundled_one_is_left_alone_until_a_module_changes() {
    let mut host = Host::new("");
    let source = "import \"./parts.loom\"\nText(label)";
    host.write("home", source);
    let parts = host.write("parts", "let label = \"one\"");
    fs::write(host.path("bundle/parts.loom"), "let label = \"one\"").unwrap();
    host.index();
    host.register("home", source);
    assert_eq!((host.compilations("home"), host.shows("home")), (0, None));
    host.write("parts", "let label = \"two\"");
    host.deliver(std::slice::from_ref(&parts), false);
    assert_eq!(host.shows("home"), Some(&*built("Text(\"two\")")));
    host.write("parts", "let label = \"one\"");
    host.deliver(&[parts], false);
    assert_eq!((host.compilations("home"), host.shows("home")), (1, None));
}

#[test]
fn an_edit_keeps_the_state_of_the_bundled_document() {
    let mut host = Host::new("");
    let source = |slot: &str, meta: &str| format!("{meta}state {slot} = 1\nText(\"{{{slot}}}\")");
    let secret = "meta sensitive = true\n";
    fs::write(host.path("bundle/home.loomb"), built(&source("count", secret))).unwrap();
    let file = host.write("home", &source("total", secret));
    host.index();
    host.register("home", "");
    host.write("home", &source("count", ""));
    host.deliver(std::slice::from_ref(&file), false);
    assert_eq!(host.shows("home"), None);
    assert_eq!(
        host.errors,
        ["missing state: count", "the bundled document requires sensitive metadata"]
    );
    host.write("home", &source("count", secret));
    host.deliver(&[file], false);
    assert_eq!(host.shows("home"), Some(&*built(&source("count", secret))));
}

#[test]
fn declared_libraries_modules_and_preludes_reach_the_compiler() {
    let mut host = Host::new("component Chip(text) { Text(text) }");
    host.write("home", GREETED);
    host.index();
    host.register("home", "");
    assert_eq!(host.shows("home"), None);
    host.declare(&[GREETING], &[("probe:kit", "let name = \"Ann\"")]);
    host.reload("home", false);
    let first = host.shows("home").expect("a document").to_vec();
    host.send("prelude", &[], "component Chip(text) { Text(text).bold() }");
    host.reload("home", false);
    assert_ne!(host.shows("home"), Some(&*first));
    host.send("prelude", &[], "component Chip(");
    host.reload("home", false);
    assert_eq!(host.errors.len(), 2);
    host.send("prelude", &[("bundled", Value::Bool(true))], "");
    host.reload("home", false);
    assert_eq!(host.shows("home"), Some(&*first));
}

#[test]
fn a_prelude_broken_at_the_start_is_named_and_its_fix_compiles_the_screens() {
    let mut host = Host::new("component Chip(");
    host.declare(&[GREETING], &[("probe:kit", "let name = \"Ann\"")]);
    host.write("home", GREETED);
    host.index();
    host.register("home", "");
    assert_eq!(host.shows("home"), None);
    let broken = Prelude::parse("component Chip(").err().unwrap().to_string();
    assert_eq!(host.errors, [broken]);
    host.send("prelude", &[], "component Chip(text) { Text(text) }");
    host.reload("home", false);
    let mut healthy = Host::new("component Chip(text) { Text(text) }");
    healthy.declare(&[GREETING], &[("probe:kit", "let name = \"Ann\"")]);
    healthy.write("home", GREETED);
    healthy.index();
    healthy.register("home", "");
    assert!(healthy.shows("home").is_some(), "{:?}", healthy.errors);
    assert_eq!(host.shows("home"), healthy.shows("home"));
}

#[test]
fn a_library_that_is_no_library_is_named() {
    let host = Host::new("");
    let mut fields = host.fields("declare", &[("bundledPrelude", Value::string(""))]);
    let library = Value::Record(Record::from_pairs([("name".into(), Value::Int(1))]));
    let libraries = Value::list(vec![library]);
    fields.set("host", Value::Record(Record::from_pairs([("libraries".into(), libraries)])));
    assert_eq!(call(&Value::Record(fields)).unwrap_err(), "name must be text");
}

#[test]
fn polling_imports_does_not_compile_the_directory_as_screens() {
    let mut host = Host::new("");
    host.write("parts", "let label = \"one\"");
    host.write("later", "Text(\"old\")");
    host.write("home", "import \"./parts.loom\"\nText(label)");
    host.index();
    host.register("home", "");
    host.poll();
    assert_eq!(host.compilations("home"), 1);

    host.write("parts", "let label = \"updated\"");
    host.write("later", "Text(\"newer\")");
    host.poll();
    let counts = ["home", "parts", "later"].map(|id| host.compilations(id));
    assert_eq!(counts, [2, 0, 0]);
    host.register("later", "");
    assert_eq!(host.shows("later"), Some(&*built("Text(\"newer\")")));
}

#[test]
fn source_observers_get_the_edit_without_requesting_a_document() {
    let mut host = Host::new("");
    let file = host.write("preview", "Text(\"first\")");
    host.index();
    host.observed.insert(".source:preview".into());
    host.deliver(std::slice::from_ref(&file), false);
    assert_eq!(host.heard, [".source:preview"]);
    assert_eq!(host.compilations("preview"), 0);

    host.observed.insert("preview".into());
    host.write("preview", "Text(\"second\")");
    host.deliver(std::slice::from_ref(&file), false);
    assert_eq!(host.heard, [".source:preview"; 2]);
    assert_eq!(host.compilations("preview"), 1);

    host.observed.remove("preview");
    fs::remove_file(&file).unwrap();
    host.deliver(std::slice::from_ref(&file), false);
    assert_eq!(host.documents["preview"], None);
    host.write("preview", "Text(\"third\")");
    host.deliver(&[file], false);
    assert_eq!(host.shows("preview"), Some(&*built("Text(\"third\")")));
}

#[test]
fn a_deleted_source_clears_its_document() {
    let mut host = Host::new("");
    let file = host.write("home", "Text(\"one\")");
    host.index();
    host.register("home", "");
    assert!(host.shows("home").is_some());
    fs::remove_file(&file).unwrap();
    host.deliver(&[file], false);
    assert_eq!(host.documents["home"], None);
}

#[test]
fn events_in_a_burst_are_flushed_once_after_the_quiet_time() {
    let host = Host::new("");
    let file = host.write("home", "Text(\"one\")");
    host.index();
    let due = |millis: i64| {
        let fields = [
            ("changes", list([file.clone()])),
            ("now", Value::Int(millis * 1_000_000)),
        ];
        let Value::Int(due) = host.ask("watch", &fields) else { panic!("no time") };
        due / 1_000_000
    };
    assert_eq!([0, 100, 900].map(due), [150, 250, 1000]);
}

#[test]
fn observers_hear_only_what_really_changed() {
    let mut host = Host::new("");
    host.write("home", "Text(\"one\")");
    fs::create_dir_all(host.path("Resources")).unwrap();
    host.index();
    host.register("home", "");
    let mut step = |name: &str, text: Option<&str>| {
        let path = host.path(name);
        match text {
            Some(text) => fs::write(&path, text).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        host.deliver(&[path], false);
        (std::mem::take(&mut host.heard).join(" "), host.compilations("home"))
    };
    let heard = |id: &str, compilations| (id.to_owned(), compilations);
    let theme = r##"{"colors": {"a": "#fff"}}"##;
    let longer = r##"{"colors": {"a": "#fff"}, "extra": [1, 2]}"##;
    assert_eq!(step("theme.json", Some(theme)), heard(".appearance", 1));
    assert_eq!(step("theme.json", Some(longer)), heard("", 1));
    assert_eq!(step("theme.json", Some("{")), heard("", 1));
    assert_eq!(step("theme.json", None), heard(".appearance", 1));
    let mock = "packages/App/Sources/App/home.mock.json";
    assert_eq!(step(mock, Some("{}")), heard(".mocks", 1));
    assert_eq!(step(mock, None), heard(".mocks", 1));
    assert_eq!(step("libraries.json", Some(GREETING)).1, 2);
    assert_eq!(step("libraries.json", Some(GREETING)).1, 2);
    assert_eq!(step("libraries.json", None).1, 3);
    let prelude = "Resources/prelude.loom";
    assert_eq!(step(prelude, Some("let inset = 20")).1, 4);
    assert_eq!(step(prelude, Some("let inset = 20")).1, 4);
    assert_eq!(step(prelude, None).1, 5);
}
