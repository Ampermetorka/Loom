use super::*;
const HOME: &str = "import shop\nstate count = 1\nVStack {\n    PriceTag(label: \"Tea\")\n    Text(l10n(\"Cart.Title\")).id(\"title\").padding(8)\n    Button(\"Buy\") { shop.buy(\"tea\") }\n}\n";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("loom-agent-{}-{name}", std::process::id()));
        let screens = root.join("packages/Shop/Sources/ShopUI/Loom");
        fs::create_dir_all(&screens).unwrap();
        fs::write(screens.join("shop.home.loom"), HOME).unwrap();
        fs::write(screens.join("shop.empty.loom"), "Text(\"Nothing here\")\n").unwrap();
        fs::create_dir(root.join("overrides")).unwrap();
        fs::write(
            root.join("overrides/shop.empty.loom"),
            "Text(\"Changed\")\n",
        )
        .unwrap();
        fs::write(root.join("profile.json"),r#"{"name":"Shop","docs":{"checkout":"checkout.md"},"prelude":"prelude.loom","libraries":["shop.json"],"contracts":"contracts.json"}"#).unwrap();
        fs::write(root.join("contracts.json"),r#"{"version":1,"contracts":{"PriceTag":{"component":"PriceTag","family":"shop","parameters":["label"],"summary":"Price","sample":"label: \"Tea\"","version":1}}}"#).unwrap();
        fs::write(
            root.join("prelude.loom"),
            "let pageInset = 16\ncomponent PriceTag(label) { Text(label) }\n",
        )
        .unwrap();
        fs::write(
            root.join("checkout.md"),
            "# Checkout guide\n\nShow the currency.\n",
        )
        .unwrap();
        fs::write(root.join("shop.json"),r#"{"name":"shop","summary":"Shop helpers.","functions":[{"name":"shop.buy","parameters":["id"],"kind":"action","access":"user","optional":0,"summary":"Buys an item."},{"name":"shop.refund","parameters":["id"],"kind":"action","access":"app","optional":0,"summary":"Returns an item."}]}"#).unwrap();
        Self(root)
    }
    fn tool(&self, name: &str, args: &str) -> Value {
        let (text, ok) = command(
            "tool",
            &[
                format!("loom_{name}"),
                args.into(),
                "--repo".into(),
                self.0.display().to_string(),
                "--overrides".into(),
                self.0.join("overrides").display().to_string(),
                "--profile".into(),
                self.0.display().to_string(),
            ],
        )
        .unwrap();
        let value = json::parse(&text).unwrap();
        assert_eq!(value.field("ok"), &Value::Bool(ok));
        value
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

#[test]
fn portable_tools_publish_requirements() {
    let all = schemas(" Host topics: checkout (Checkout guide).");
    let tools = all.as_list().unwrap();
    let get = |name: &str| {
        tools
            .iter()
            .find(|v| v.string("name") == Some(name))
            .unwrap()
    };
    assert!(
        get("loom_docs")
            .string("description")
            .unwrap()
            .ends_with("Host topics: checkout (Checkout guide).")
    );
    let read = get("loom_read_screen").field("input_schema");
    assert_eq!(read.field("required"), &list(["id"].into_iter()));
    assert_eq!(
        read.field("properties").field("id").string("type"),
        Some("string")
    );
    assert_eq!(
        get("loom_write_screen")
            .field("input_schema")
            .field("required"),
        &list(["id", "source"].into_iter())
    );
    assert_eq!(
        get("loom_write_components")
            .field("input_schema")
            .field("required"),
        &list(["source"].into_iter())
    );
}

#[test]
fn reads_overrides_but_preserves_bundled_state_contracts() {
    let repo = Repo::new("read");
    let found = repo.tool("list_screens", "{}");
    assert_eq!(
        found.field("screens"),
        &json::parse(
            r#"[{"id":"shop.empty","origin":"override"},{"id":"shop.home","origin":"bundled"}]"#
        )
        .unwrap()
    );
    let home = repo.tool("read_screen", r#"{"id":"shop.home"}"#);
    assert_eq!(home.string("source"), Some(HOME));
    assert_eq!(
        home.field("contract"),
        &json::parse(r#"[{"name":"count","initial":1}]"#).unwrap()
    );
    assert_eq!(
        repo.tool("read_screen", r#"{"id":"shop.empty"}"#)
            .string("source"),
        Some("Text(\"Changed\")\n")
    );
    assert_eq!(
        repo.tool("read_screen", r#"{"id":"shop.gone"}"#)
            .string("error"),
        Some("unknown screen shop.gone; see loom_list_screens")
    );
    assert_eq!(
        repo.tool("read_screen", r#"{"id":7}"#).string("error"),
        Some("missing id")
    );
    assert_eq!(
        repo.tool("unknown", "[]").string("error"),
        Some("arguments must be a JSON object")
    );
    assert!(
        repo.tool("unknown", "{}")
            .string("error")
            .unwrap()
            .starts_with("unknown tool loom_unknown; tools: loom_docs")
    );
}

#[test]
fn check_compiler_errors_edits_and_missing_state() {
    let repo = Repo::new("check");
    let check = |text: &str| repo.tool("check", text);
    let good = check(&format!("{{\"source\":{}}}", docs::quote(HOME)));
    assert!(!good.contains("errors"), "{good:?}");
    assert_eq!(good.field("state"), &list(["count"].into_iter()));
    assert!(good.integer("nodes").unwrap() > 0);
    let broken = check(r#"{"source":"VStack {\r\n    Text(missing)\r\n}\r\n"}"#);
    let issue = &broken.field("errors").as_list().unwrap()[0];
    assert_eq!(issue.integer("line"), Some(2));
    assert_eq!(issue.string("text"), Some("    Text(missing)"));
    assert!(
        check(r#"{"source":"import shop\nButton(\"No\") { shop.refund(\"tea\") }\n"}"#)
            .contains("errors")
    );
    let result = check(r#"{"id":"shop.home","source":"Text(\"Tea\")\n"}"#);
    assert_eq!(result.string("contract"), Some("missing state: count"));
    assert!(result.string("diff").unwrap().contains("+Text(\"Tea\")"));
    let result = check(r#"{"id":"shop.home","edits":[{"old":"\"Tea\"","new":"\"Coffee\""}]}"#);
    assert!(!result.contains("errors"));
    assert!(
        result
            .string("diff")
            .unwrap()
            .contains("+    PriceTag(label: \"Coffee\")")
    );
    assert_eq!(
        fs::read_to_string(
            repo.0
                .join("packages/Shop/Sources/ShopUI/Loom/shop.home.loom")
        )
        .unwrap(),
        HOME
    );
    assert_eq!(
        check(r#"{"source":true}"#).string("error"),
        Some("missing source")
    );
    assert_eq!(
        check(r#"{"id":"shop.home","edits":"x"}"#).string("error"),
        Some("edits is a list of {\"old\": text, \"new\": text}")
    );
    assert_eq!(
        check(r#"{"id":"shop.home","edits":[{"old":"absent"}]}"#).string("error"),
        Some(
            "edit 1: old text is not in the screen; copy it exactly from loom_read_screen, including spaces"
        )
    );
    assert_eq!(
        check(r#"{"id":"shop.gone","source":"Text(\"Tea\")"}"#).string("error"),
        Some("no screen shop.gone")
    );
}

#[test]
fn graph_cursor_checks_type_and_range() {
    let repo = Repo::new("graph");
    let graph = |args: &str| repo.tool("graph", args);
    let home = graph(r#"{"query":"shop.home"}"#);
    assert_eq!(home.field("components"), &list(["PriceTag"].into_iter()));
    assert_eq!(home.field("actions"), &list(["shop.buy"].into_iter()));
    let users = graph(r#"{"query":"PriceTag"}"#);
    assert_eq!(
        users.field("users").as_list().unwrap()[0].string("screen"),
        Some("shop.home")
    );
    let offset = |n| graph(&format!(r#"{{"query":"PriceTag","offset":{n}}}"#));
    for (n, scanned) in [("0", 2), ("1", 1), ("1.0", 1), ("1000000", 0)] {
        assert_eq!(offset(n).integer("scanned"), Some(scanned))
    }
    for n in [
        "true", "false", "1.5", "-1", "1000001", "\"1\"", "null", "[1]",
    ] {
        assert_eq!(
            offset(n).string("error"),
            Some("offset must be a whole number")
        )
    }
    assert_eq!(
        graph(r#"{"query":"PriceTag","limit":true}"#).string("error"),
        Some("limit must be a whole number")
    )
}

#[test]
fn screen_ids_and_modules_cannot_leave_source_folders() {
    let repo = Repo::new("paths");
    let folder = repo.0.join("packages/Shop/Sources/ShopUI/Loom");
    fs::write(repo.0.join("secret.loom"), "Text(\"secret\")").unwrap();
    fs::write(
        folder.parent().unwrap().join("secret.loom"),
        "component Secret() { Text(\"secret\") }",
    )
    .unwrap();
    fs::write(
        folder.join("shop.parts.loom"),
        "component Part() { Text(\"part\") }",
    )
    .unwrap();
    fs::write(
        repo.0.join("overrides/components.loom"),
        "component Extra() { Text(\"extra\") }",
    )
    .unwrap();
    for id in [
        "../secret",
        "../../secret",
        "..",
        "/secret",
        "a/../../secret",
        r"..\secret",
        "components",
        repo.0.join("secret").to_str().unwrap(),
    ] {
        let args = format!(r#"{{"id":{},"source":"Text(\"a\")"}}"#, docs::quote(id));
        assert_eq!(
            repo.tool("read_screen", &args).string("error"),
            Some(format!("unknown screen {id}; see loom_list_screens").as_str())
        );
        assert_eq!(
            repo.tool("check", &args).string("error"),
            Some(format!("no screen {id}").as_str())
        )
    }
    let broken = repo.tool("check", r#"{"id":"../secret","source":"Text("}"#);
    assert!(broken.contains("errors"));
    assert!(!broken.contains("diff"));
    let check = |name: &str, path: &str| {
        repo.tool(
            "check",
            &format!(
                r#"{{"id":"shop.home","source":"import \"{path}\"\nstate count = 1\n{name}()\n"}}"#
            ),
        )
    };
    assert!(!check("Part", "./shop.parts.loom").contains("errors"));
    let escaped = check("Secret", "../secret.loom");
    assert!(
        escaped.field("errors").as_list().unwrap()[0]
            .string("message")
            .unwrap()
            .contains("module path leaves the source directory")
    );
    fs::write(
        folder.join("shop.large.loom"),
        format!("Text(\"{}\")", "a".repeat(1 << 20)),
    )
    .unwrap();
    assert_eq!(
        repo.tool("read_screen", r#"{"id":"shop.large"}"#)
            .string("error"),
        Some("no screen shop.large")
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(repo.0.join("secret.loom"), folder.join("shop.link.loom"))
            .unwrap();
        assert_eq!(
            repo.tool("read_screen", r#"{"id":"shop.link"}"#)
                .string("error"),
            Some("no screen shop.link")
        );
        std::os::unix::fs::symlink(
            folder.parent().unwrap().join("secret.loom"),
            folder.join("escape.loom"),
        )
        .unwrap();
        assert!(check("Secret", "./escape.loom").contains("errors"));
    }
}

#[test]
fn inspection_tools_answer_like_the_commands() {
    let repo = Repo::new("inspect");
    let tree = repo.tool("tree", r#"{"screen":"shop.empty"}"#);
    let rows = tree.field("elements").as_list().unwrap();
    assert!(!rows.is_empty());
    assert_eq!(rows[0].string("kind"), Some("text"));
    assert_eq!(rows[0].string("text"), Some("Changed"));
    let missing = repo.tool("tree", r#"{"screen":"shop.empty","element":"nope"}"#);
    assert_eq!(missing.field("ok"), &Value::Bool(false));
    assert!(missing.string("error").unwrap().starts_with("No element nope"));
    let query = repo.tool("query", r#"{"screen":"shop.empty","selector":"kind=text"}"#);
    assert_eq!(query.field("ok"), &Value::Bool(true));
    assert!(query.contains("matches") || query.contains("count") || query.contains("elements"));
    let why = repo.tool(
        "why",
        r#"{"screen":"shop.empty","element":"@0","question":"why this position"}"#,
    );
    assert!(why.field("elements").as_list().unwrap()[0].contains("why"));
    let budget = repo.tool("budget", r#"{"screen":"shop.empty"}"#);
    assert_eq!(budget.string("kind"), Some("screen"));
    assert!(budget.contains("limits") && budget.contains("measured"));
}

#[test]
fn inspection_tools_check_their_arguments() {
    let repo = Repo::new("inspect-args");
    for (name, args, error) in [
        ("tree", "{}", "missing screen"),
        ("tree", r#"{"screen":"nope"}"#, "unknown screen nope"),
        ("query", r#"{"screen":"shop.empty"}"#, "missing selector"),
        ("why", r#"{"screen":"shop.empty","element":"@0"}"#, "missing question"),
        ("why", r#"{"screen":"shop.empty","question":"why"}"#, "missing element"),
    ] {
        let answer = repo.tool(name, args);
        assert_eq!(answer.field("ok"), &Value::Bool(false), "{name} {args}");
        assert!(answer.string("error").unwrap().starts_with(error), "{name} {args}");
    }
}

#[test]
fn contract_test_diff_task_and_ast_tools() {
    let repo = Repo::new("part-two");
    let contract = repo.tool("contract_test", r#"{"component":"PriceTag"}"#);
    assert_eq!(contract.field("passed"), &Value::Bool(true), "{contract:?}");
    assert!(contract.contains("frames") && contract.contains("fired"));
    for (args, error) in [
        (r#"{"component":"Nope"}"#, "Unknown component"),
        (r#"{"component":"PriceTag","skin":"x"}"#, "Unknown skin"),
        ("{}", "missing component"),
    ] {
        let answer = repo.tool("contract_test", args);
        assert_eq!(answer.string("error"), Some(error));
    }
    let diff = repo.tool("diff", r#"{"id":"shop.empty","version":0}"#);
    assert!(!diff.field("changes").as_list().unwrap().is_empty());
    let same = repo.tool("diff", r#"{"id":"shop.home","version":0}"#);
    assert!(same.field("changes").as_list().unwrap().is_empty());
    let missing = repo.tool("diff", r#"{"id":"shop.empty","version":3}"#);
    assert_eq!(missing.string("error"), Some("No such version"));
    let task = repo.tool(
        "task",
        r#"{"screen":"shop.empty","goal":"truncation","budget":1}"#,
    );
    assert_eq!(task.string("stop"), Some("satisfied"));
    let task = repo.tool(
        "task",
        r#"{"screen":"shop.empty","goal":"truncation","budget":0}"#,
    );
    assert!(task.string("error").unwrap().starts_with("Use 1"));
    let bad = repo.tool(
        "ast",
        r#"{"id":"shop.home","edits":[{"old":"a","new":"b"}]}"#,
    );
    assert_eq!(bad.string("error"), Some("Expected structural operations"));
    let edit = r#"{"id":"shop.home","edits":[{"op":"addModifier","element":"title","value":"padding(3)"}]}"#;
    let good = repo.tool("ast", edit);
    assert_eq!(good.field("installed"), &Value::Bool(false));
    assert!(good.string("diff").unwrap().contains("padding(3)"));
}
