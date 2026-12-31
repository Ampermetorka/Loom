#![forbid(unsafe_code)]

use loom_compiler::{
    ActionOp, CompileError, Document, ModuleSource, Options, Trust, compile,
    libraries::{Libraries, Library},
};

fn libraries() -> Libraries {
    let mut libs = Libraries::standard();
    libs.declare(
        Library::from_json(
            r#"{"name":"api","functions":[
                {"name":"ping","parameters":["message"],"kind":"action"},
                {"name":"fetch","parameters":["id"],"kind":"async"},
                {"name":"format","parameters":["value"],"kind":"pure"}
            ]}"#,
        )
        .unwrap(),
    );
    libs
}

fn compile_with_modules(
    source: &str,
    modules: &[(&str, &str)],
) -> Result<Document, CompileError> {
    let libs = libraries();
    let resolver = |path: &str, _: Option<&str>| {
        modules
            .iter()
            .find(|(candidate, _)| *candidate == path)
            .map(|(id, text)| ModuleSource {
                id: (*id).to_owned(),
                text: (*text).to_owned(),
            })
            .ok_or_else(|| format!("missing module {path}"))
    };
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: Some(&resolver),
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).map(|compiled| compiled.document)
}

fn has_host_call(document: &Document, function_name: &str) -> bool {
    let Some(target) = document
        .functions
        .iter()
        .position(|name| name.as_ref() == function_name)
    else {
        return false;
    };
    let target = target as i32;
    fn visits(ops: &[ActionOp], target: i32) -> bool {
        ops.iter().any(|op| match op {
            ActionOp::Host { function, .. } => *function == target,
            ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => visits(ops, target),
            ActionOp::IfElse { then, otherwise, .. } => visits(then, target) || visits(otherwise, target),
            _ => false,
        })
    }
    document.actions.iter().any(|action| visits(&action.ops, target))
}

#[test]
fn module_exports_remain_strictly_pure() {
    let kit = r#"import api
func title() = "Title"
func notify(message: string) { api.ping(message) }
func relay(message: string) { notify(message) }
func multi(message: string) {
    api.ping(message)
    api.ping(message)
}
func announce(message: string) { emit("note", message) }
async func refresh(id: int) { await api.fetch(id) }"#;
    let mid = r#"import Leaf from "./kit.loom"
func relay(message: string) { Leaf.notify(message) }"#;
    let modules = [("./kit.loom", kit), ("./mid.loom", mid)];
    let module_export_error = |alias: &str, name: &str| {
        format!(
            "{alias}.{name} is not a function {alias} exports: a module exports pure functions only, whose body is an expression or lets and ifs where every path returns"
        )
    };

    for (source, expected) in [
        (
            "import M from \"./kit.loom\"\non tap() { M.notify(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "notify"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { await M.notify(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "notify"),
        ),
        (
            "import M from \"./kit.loom\"\nText(M.notify(\"hi\"))",
            module_export_error("M", "notify"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.relay(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "relay"),
        ),
        (
            "import Mid from \"./mid.loom\"\non tap() { Mid.relay(\"hi\") }\nText(\"ok\")",
            module_export_error("Leaf", "notify"),
        ),
        (
            "import \"./kit.loom\"\non tap() { notify(\"hi\") }\nText(\"ok\")",
            "unknown function notify".to_owned(),
        ),
        (
            "import \"./kit.loom\"\non tap() { await notify(\"hi\") }\nText(\"ok\")",
            "unknown function notify".to_owned(),
        ),
        (
            "import \"./kit.loom\"\nText(notify(\"hi\"))",
            "unknown function notify".to_owned(),
        ),
        (
            "import M from \"./kit.loom\"\nfunc dispatch(msg: string) {\n  let text = upper(msg)\n  M.notify(text)\n}\non tap() { dispatch(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "notify"),
        ),
        (
            "import \"./kit.loom\"\nfunc dispatch(msg: string) {\n  let text = upper(msg)\n  notify(text)\n}\non tap() { dispatch(\"hi\") }\nText(\"ok\")",
            "unknown function notify".to_owned(),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.title() }\nText(\"ok\")",
            "M.title returns a value; use it in an expression".to_owned(),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { await M.title() }\nText(\"ok\")",
            "M.title is not async; remove `await`".to_owned(),
        ),
        (
            "import \"./kit.loom\"\non tap() { title() }\nText(\"ok\")",
            "title returns a value; use it in an expression".to_owned(),
        ),
        (
            "import \"./kit.loom\"\non tap() { await title() }\nText(\"ok\")",
            "title is not async; remove `await`".to_owned(),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.multi(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "multi"),
        ),
        (
            "import M from \"./kit.loom\"\nText(M.multi(\"hi\"))",
            module_export_error("M", "multi"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.announce(\"hi\") }\nText(\"ok\")",
            module_export_error("M", "announce"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { await M.refresh(1) }\nText(\"ok\")",
            module_export_error("M", "refresh"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.refresh(1) }\nText(\"ok\")",
            module_export_error("M", "refresh"),
        ),
        (
            "import M from \"./kit.loom\"\non tap() { M.missing() }\nText(\"ok\")",
            module_export_error("M", "missing"),
        ),
    ] {
        let err = compile_with_modules(source, &modules).unwrap_err();
        assert_eq!(err.message, expected, "{source}");
    }
}

#[test]
fn local_action_notify_runs_alongside_unaliased_import_of_pure_notify() {
    let direct_pure = "func notify(x: int) -> int = x + 1";
    let single_call_pure = "func bump(x: int) -> int = x + 1\nfunc notify(x: int) -> int { bump(x) }";
    let modules = [("./pure.loom", direct_pure), ("./single.loom", single_call_pure)];

    for path in ["./pure.loom", "./single.loom"] {
        compile_with_modules(
            &format!(
                "import \"{path}\"\nstate count = 0\nfunc notify() {{ count += 1 }}\non load() {{ notify() }}\nText(str(notify(count)))"
            ),
            &modules,
        )
        .unwrap_or_else(|e| panic!("{path} direct local action: {e}"));

        let host_doc = compile_with_modules(
            &format!(
                "import api\nimport \"{path}\"\nfunc notify(message: string) {{ api.ping(message) }}\non load() {{ notify(\"hi\") }}\nText(str(notify(1)))"
            ),
            &modules,
        )
        .unwrap_or_else(|e| panic!("{path} host local action: {e}"));
        assert!(has_host_call(&host_doc, "api.ping"));

        compile_with_modules(
            &format!(
                "import \"{path}\"\nstate count = 0\nfunc notify() {{ count += 1 }}\nfunc wrapper() {{ notify() }}\non load() {{ wrapper() }}\nText(str(notify(count)))"
            ),
            &modules,
        )
        .unwrap_or_else(|e| panic!("{path} local single-call wrapper: {e}"));

        compile_with_modules(
            &format!(
                "import \"{path}\"\nstate count = 0\nfunc notify() {{ count += 1 }}\nfunc dispatch() {{\n  let step = 1\n  notify()\n}}\non load() {{ dispatch() }}\nText(str(notify(count)))"
            ),
            &modules,
        )
        .unwrap_or_else(|e| panic!("{path} local bindings wrapper: {e}"));

        compile_with_modules(
            &format!(
                "import api\nimport \"{path}\"\nstate count = 0\nasync func notify() {{\n  await api.fetch(1)\n  count += 1\n}}\non load() {{ await notify() }}\nText(str(notify(count)))"
            ),
            &modules,
        )
        .unwrap_or_else(|e| panic!("{path} local async action: {e}"));

        let pure_call_err = compile_with_modules(
            &format!("import \"{path}\"\non load() {{ notify(1) }}\nText(\"ok\")"),
            &modules,
        )
        .unwrap_err();
        assert_eq!(pure_call_err.message, "notify returns a value; use it in an expression");

        let pure_await_err = compile_with_modules(
            &format!("import \"{path}\"\non load() {{ await notify(1) }}\nText(\"ok\")"),
            &modules,
        )
        .unwrap_err();
        assert_eq!(pure_await_err.message, "notify is not async; remove `await`");
    }
}

#[test]
fn pure_single_call_module_wrappers_promote_and_typecheck() {
    let leaf = r#"import api
enum Status { idle, done(string) }
func double(x: int) -> int = x * 2
func quad(x: int) -> int { double(double(x)) }
func formatted(value: string) -> string { api.format(value) }
func identity<T>(x: T) -> T = x
func apply(x: int, f: fn) -> int = f(x)"#;
    let mid = r#"import Leaf from "./leaf.loom"
func wrap(x: int) -> int { Leaf.quad(x) }
func make(x: string) -> Leaf.Status { Leaf.Status.done(x) }
func idWrap<T>(x: T) -> T { Leaf.identity(x) }
func applyWrap(x: int, f: fn) -> int { Leaf.apply(x, f) }"#;
    let bad = r#"func helper(x: string) -> string = x
func broken(item: MissingType) { helper(item) }"#;
    let modules = [("./leaf.loom", leaf), ("./mid.loom", mid), ("./bad.loom", bad)];

    compile_with_modules(
        r#"import Leaf from "./leaf.loom"
import Mid from "./mid.loom"
func localWrap(x: int) -> int { Leaf.double(x) }
func localMake(x: string) -> Leaf.Status { Leaf.Status.done(x) }
state s: Leaf.Status = Mid.make("ok")
state localS: Leaf.Status = localMake("ok")
Text("\(localWrap(3)):\(Mid.wrap(3)):\(Leaf.formatted("a")):\(Mid.idWrap(5)):\(Mid.applyWrap(4, n => n + 1))")"#,
        &modules,
    )
    .unwrap();

    for (source, expected) in [
        (
            "import Leaf from \"./leaf.loom\"\nText(str(Leaf.quad(\"bad\")))",
            "expected int, got string",
        ),
        (
            "import Leaf from \"./leaf.loom\"\nText(Leaf.formatted(42))",
            "expected string, got int",
        ),
        (
            "import Mid from \"./mid.loom\"\nText(str(Mid.wrap(\"bad\")))",
            "expected int, got string",
        ),
        (
            "import Leaf from \"./leaf.loom\"\nfunc wrap(x: int) -> int { Leaf.double(x) }\nText(str(wrap(\"bad\")))",
            "expected int, got string",
        ),
    ] {
        let err = compile_with_modules(source, &modules).unwrap_err();
        assert_eq!(err.message, expected, "{source}");
    }

    let missing = compile_with_modules("import M from \"./bad.loom\"\nText(\"ok\")", &modules).unwrap_err();
    assert_eq!(missing.message, "unknown type MissingType");
    assert_eq!(missing.file.as_deref(), Some("./bad.loom"));
}

#[test]
fn missing_module_constants_name_the_module_and_the_constant() {
    let theme = "let accent = \"red\"\nfunc twice(x: int) -> int = x * 2\nlet size = [width: 4]";
    let card = "import theme from \"./theme.loom\"\ncomponent Card() {\n  Text(theme.zz)\n}";
    let modules = [("./theme.loom", theme), ("./card.loom", card)];
    let import = "import theme from \"./theme.loom\"\n";
    for (body, member, line) in [
        ("Text(theme.zz)", "zz", 2),
        ("Text(\"\\(theme.zz)\")", "zz", 2),
        ("Text(\"a\")\n  .color(theme.acent)", "acent", 3),
        ("state x = 0\non tap() { x = theme.zz }\nText(str(x))", "zz", 3),
        ("func f() -> int = theme.zz + 1\nText(str(f()))", "zz", 2),
        ("Text(str(theme.zz.width))", "zz", 2),
        ("Text(str(theme.twice))", "twice", 2),
    ] {
        let source = format!("{import}{body}");
        let error = compile_with_modules(&source, &modules).unwrap_err();
        assert_eq!(error.message, format!("theme exports no constant {member}"), "{source}");
        assert_eq!(error.line, line, "{source}");
    }
    let error = compile_with_modules("import \"./card.loom\"\nCard()", &modules).unwrap_err();
    assert!(error.message.contains("theme exports no constant zz"), "{}", error.message);
    for body in [
        "Text(theme.accent + str(theme.size.width) + str(theme.twice(2)))",
        "state theme = [zz: 1]\nText(str(theme.zz))",
        "component C(theme) { Text(theme.zz) }\nC(theme: [zz: \"a\"])",
    ] {
        let source = format!("{import}{body}");
        assert!(compile_with_modules(&source, &modules).is_ok(), "{source}");
    }
}
