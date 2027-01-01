#![forbid(unsafe_code)]

mod program;

use loom_compiler::ThemeVocabulary;
use loom_tools::{Value, check::Environment, find, json, protocol::Fields};
use program::{Folder, loomc, write};
use std::{collections::HashMap, fs};

fn report(folder: &Folder, args: &[&str]) -> (Option<i32>, Value) {
    let answer = loomc(folder, &[args, &["--json"]].concat());
    (answer.code, json::parse(&answer.stdout).unwrap())
}

fn issues(report: &Value) -> Vec<(Option<i64>, &str)> {
    let issues = report.field("issues").as_list().unwrap().iter();
    issues.map(|issue| (issue.integer("line"), issue.string("message").unwrap())).collect()
}

#[test]
fn a_check_uses_the_supplied_theme_in_screens_and_imports() {
    let folder = Folder::new();
    write(
        &folder,
        "screen.loom",
        "import kit from \"probe:kit\"\nVStack {\nText(\"a\").color(.secondry)\nkit.Badge()\n}",
    );
    let badge = r#"export component Badge() { Text("Open").font(.hugeTitle) }"#;
    let mut environment = Environment::default();
    environment.modules.insert("probe:kit".into(), badge.into());
    let check = |theme: Option<(&str, &str)>| {
        let theme = theme.map(|(color, font)| ThemeVocabulary {
            colors: [color.to_owned()].into(),
            fonts: [font.to_owned()].into(),
        });
        let files = [folder.join("screen.loom")];
        let report = environment.run_files_with_theme(&files, &folder, false, false, theme.as_ref());
        json::parse(&report.unwrap().json()).unwrap()
    };
    assert_eq!(check(None).field("ok"), &Value::Bool(true));
    assert_eq!(check(Some(("secondry", "hugeTitle"))).field("ok"), &Value::Bool(true));
    let report = check(Some(("secondary", "largeTitle")));
    assert_eq!(report.field("ok"), &Value::Bool(false));
    let issues = report.field("issues").as_list().unwrap();
    assert_eq!(issues.len(), 2);
    for (file, line, column, hint) in [
        ("screen.loom", 3, 17, ".secondary"),
        ("probe:kit", 1, 46, ".largeTitle"),
    ] {
        let named = |issue: &&Value| {
            issue.string("file").unwrap().ends_with(file)
                && issue.integer("line") == Some(line)
                && issue.integer("column") == Some(column)
                && issue.string("severity") == Some("error")
                && issue.string("message").unwrap().contains(hint)
        };
        assert!(issues.iter().find(named).is_some(), "{file}: {issues:?}");
    }
}

#[test]
fn a_check_validates_literal_strings_when_the_host_has_a_catalog() {
    let folder = Folder::new();
    let strings = "Telegram-Mac/en.lproj/Localizable.strings";
    write(&folder, "profile.json", r#"{"name":"Telegram","libraries":[]}"#);
    write(&folder, "fixture.loom", r#"Text(l10n("Fixture.Title"))"#);
    write(&folder, "fixture.mock.json", r#"{"width": 320, "height": 240}"#);
    let check = |name: &str| report(&folder, &["check", name, "--repo", ".", "--profile", "."]);
    assert_eq!(check("fixture.loom").0, Some(0));

    write(&folder, strings, r#""Fixture.Other" = "Other";"#);
    let (code, missing) = check("fixture.loom");
    assert_eq!(code, Some(1));
    assert_eq!(issues(&missing), [(Some(1), "unknown localization key Fixture.Title")]);

    write(&folder, strings, r#""Fixture.Title" = "Title";"#);
    assert_eq!(check("fixture.loom").0, Some(0));

    write(
        &folder,
        "lib.loom",
        r#"export component FixtureTitle() { Text(l10n("Fixture.Module")) }"#,
    );
    let (code, module) = check("lib.loom");
    assert_eq!(code, Some(1));
    assert_eq!(issues(&module), [(Some(1), "unknown localization key Fixture.Module")]);

    write(
        &folder,
        "localized.loom",
        r#"state suffix = "Value"
VStack {
    Text(l10n("Fixture.Title"))
    Text(tr("Missing.First"))
    Text(l10n("Dynamic.\(suffix)"))
    Text(l10n("Missing.Second", suffix))
}
"#,
    );
    let (code, localized) = check("localized.loom");
    assert_eq!(code, Some(1));
    let mut found = issues(&localized);
    found.retain(|issue| issue.1.starts_with("unknown localization key"));
    assert_eq!(
        found,
        [
            (Some(4), "unknown localization key Missing.First"),
            (Some(6), "unknown localization key Missing.Second"),
        ]
    );
}

#[test]
fn a_check_of_a_repository_needs_a_screen() {
    let folder = Folder::new();
    let empty = loomc(&folder, &["check", "--repo", "."]);
    assert_eq!(empty.code, Some(1));
    assert!(empty.stderr.contains("no Loom screens in "), "{}", empty.stderr);
    write(&folder, "packages/App/Sources/App/Loom/home.loom", "Text(\"Ready\")");
    let (code, checked) = report(&folder, &["check", "--repo", "."]);
    assert_eq!((code, checked.integer("checked")), (Some(0), Some(1)));
}

#[test]
fn a_check_names_each_wrong_step_of_a_test_and_of_a_scenario() {
    let folder = Folder::new();
    write(&folder, "screen.loom", "Text(\"Ready\")");
    write(
        &folder,
        "screen.test.loom",
        r#"test "typo" {
    exepct(true)
}
test "late selection" {
    expect(true)
    fixture("default")
}"#,
    );
    let (code, wrong) = report(&folder, &["check", "screen.loom"]);
    assert_eq!((code, wrong.integer("checked")), (Some(1), Some(1)));
    let found = issues(&wrong);
    assert_eq!(found.iter().map(|issue| issue.0).collect::<Vec<_>>(), [Some(2), Some(6)]);
    assert!(found[0].1.starts_with("unknown test command exepct"), "{found:?}");
    assert_eq!(found[1].1, "fixture must be the first step of a test");
    let files = wrong.field("issues").as_list().unwrap();
    assert!(files.iter().all(|issue| issue.string("file").unwrap().ends_with("screen.test.loom")));
    write(
        &folder,
        "screen.test.loom",
        r#"test "alias" { fixture("default"); expect(true) }
test "canonical" { scenario("default"); expect(true) }"#,
    );
    assert_eq!(report(&folder, &["check", "screen.loom"]).0, Some(0));

    for (mock, message) in [
        (r#"{"actions": [{"expect": "true false"}]}"#, "unexpected token after test expression"),
        (
            r#"{"scenarios": {"bad": {"actions": [{"handle": "move", "args": [1, 2]}]}}}"#,
            r#"bad: each scenario action is one command, such as {"tap": "id"}, {"key": "down"} or {"handle": {"name": "move", "args": [2, 5]}}; actions: advance, expect, expectCall, expectEvent, focus, handle, key, menu, move, scroll, select, set, swipe, tap, type"#,
        ),
    ] {
        write(&folder, "screen.mock.json", mock);
        let (code, wrong) = report(&folder, &["check", "screen.loom"]);
        assert_eq!(code, Some(1), "{mock}");
        let found = issues(&wrong);
        assert!(found.iter().any(|issue| issue.1.contains(message)), "{found:?}");
    }
}

#[test]
fn a_screen_error_is_shown_once_under_the_screen() {
    let folder = Folder::new();
    write(
        &folder,
        "a.screen.loom",
        "state status = 1\n\nVStack {\n    Progress(Double(status) / 3.0)\n}\n",
    );
    write(&folder, "a.screen.mock.json", r#"{"scenarios": {"dark": {"theme": "dark"}}}"#);
    write(&folder, "a.screen.test.loom", "test \"t\" { expect(true) }\n");
    let text = loomc(&folder, &["check", "a.screen.loom"]).stdout;
    let first = "Checked 1/3 files (1 screens, 2 sidecars), 1 errors, 0 warnings, 1 skipped\n";
    assert!(text.starts_with(first), "{text}");
    assert_eq!(text.matches("unknown function Double").count(), 1, "{text}");
    assert!(
        text.contains("a.screen.loom:4:14 unknown function Double. Numbers need no casts"),
        "{text}"
    );
    let skipped = "a.screen.mock.json skipped: a.screen.loom does not compile";
    assert!(text.lines().any(|line| line.ends_with(skipped)), "{text}");
    let text = loomc(&folder, &["check", "a.screen.mock.json"]).stdout;
    assert!(text.contains("a.screen.loom:4:14 unknown function Double"), "{text}");
    assert!(!text.contains("a.screen.mock.json:"), "{text}");
}

#[test]
fn a_prelude_reaches_the_check_the_edit_the_graph_and_the_reference() {
    let folder = Folder::new();
    write(&folder, "skin.loom", "component Chip(title) { Text(title).id(\"chip\") }\n");
    write(&folder, "card.loom", "VStack { Chip(title: \"Ready\").id(\"card\") }\n");
    write(
        &folder,
        "packages/App/Sources/App/Loom/home.loom",
        "VStack { Chip(title: \"Home\") }\n",
    );
    let run = |args: &[&str]| report(&folder, &[args, &["--prelude", "skin.loom"]].concat());
    let (code, alone) = report(&folder, &["check", "card.loom"]);
    assert_eq!(code, Some(1), "{alone:?}");
    assert_eq!(run(&["check", "card.loom"]).0, Some(0));
    let edit = r#"[{"op":"addModifier","element":"card","value":"padding(6)"}]"#;
    let (code, edited) = run(&["ast", "card.loom", edit]);
    assert_eq!(code, Some(0));
    assert!(edited.string("source").unwrap().contains(".padding(6)"));
    let (code, graph) = run(&["graph", "Chip", "--repo", "."]);
    assert_eq!(code, Some(0));
    let users = graph.field("users").as_list().unwrap().iter();
    assert_eq!(users.map(|user| user.string("screen")).collect::<Vec<_>>(), [Some("home")]);
    let named = (1..=8).any(|part| {
        let part = part.to_string();
        let words = if part == "1" { vec!["docs", "reference"] } else { vec!["docs", "reference", &part] };
        let (code, page) = run(&words);
        code == Some(0) && page.string("text").is_some_and(|text| text.contains("Chip("))
    });
    assert!(named);
}

#[test]
fn docs_without_the_command_line_guide_do_not_offer_it() {
    let folder = Folder::new();
    write(&folder, "packages/App/Sources/App/Loom/home.loom", "Text(\"Ready\")");
    let (code, list) = report(&folder, &["docs", "--repo", "."]);
    assert_eq!(code, Some(0));
    let topics = list.field("topics").as_list().unwrap();
    assert!(topics.iter().all(|topic| topic.as_str() != Some("cli")));
    assert_eq!(report(&folder, &["docs", "cli", "--repo", "."]).0, Some(1));
}

#[test]
fn find_keeps_package_sources_apart_and_matches_whole_quoted_names() {
    let names = |screens: &[Value], field: &str| -> Vec<Vec<String>> {
        let name = |path: &Value| path.as_str().unwrap().rsplit('/').next().unwrap().to_owned();
        let list = |screen: &Value| screen.field(field).as_list().unwrap().iter().map(name).collect();
        screens.iter().map(list).collect()
    };
    let screens = |folder: &Folder, hosts: &[&str]| {
        let strings = HashMap::from([("Demo.Title".to_owned(), "Shelf".to_owned())]);
        let (text, ok) = find::find(folder, "Shelf", &strings, hosts, true).unwrap();
        assert!(ok);
        let found = json::parse(&text).unwrap();
        found.field("matches").as_list().unwrap()[0].field("screens").as_list().unwrap().to_vec()
    };
    let page = |folder: &Folder, package: &str, id: &str, module: &str| {
        let path = format!("packages/{package}/Sources/{package}/Loom/{id}.loom");
        write(folder, &path, &format!("import {module}\nText(l10n(\"Demo.Title\"))"));
    };

    let folder = Folder::new();
    for (package, id, module) in [("A", "alpha", "text"), ("A", "gamma", "shape"), ("B", "beta", "text")] {
        page(&folder, package, id, module);
    }
    for (path, source) in [
        ("packages/A/Sources/A/Both.swift", r#"let ids = ["alpha", "beta", "gamma"]"#),
        ("packages/A/Sources/A/HelpersLoomLibrary.swift", r#"let name = "text.label""#),
        ("Host/Definitions.swift", r#"registry.implement("shape.name")"#),
        ("Host/Strings.swift", r#"let name = "shape.name""#),
        ("Host/Views.swift", r#"let ids = ["beta", "gamma"]"#),
    ] {
        write(&folder, path, source);
    }
    let found = screens(&folder, &["Host"]);
    assert_eq!(
        found.iter().map(|screen| screen.string("id").unwrap()).collect::<Vec<_>>(),
        ["alpha", "beta", "gamma"]
    );
    assert_eq!(
        names(&found, "hosts"),
        [&["Both.swift"][..], &["Views.swift"], &["Both.swift", "Views.swift"]]
    );
    assert_eq!(
        names(&found, "libraries"),
        [&["HelpersLoomLibrary.swift"][..], &[], &["Definitions.swift"]]
    );
    let repeated = screens(&folder, &["Host", "packages/A/Sources/A"]);
    assert_eq!(names(&repeated, "hosts")[0], ["Both.swift", "Both.swift"]);

    let folder = Folder::new();
    for (id, module) in [("card", "icons"), ("card.detail", "icons"), ("item-2", "item"), ("panel", "icon"), ("sheet", "badge")] {
        page(&folder, "A", id, module);
    }
    for (path, source) in [
        ("packages/A/Sources/A/Routes.swift", r#"["card.detail", "card.detail", "item-20", "icons.other"]"#),
        ("packages/A/Sources/A/UILoomLibrary.swift", r#"["icons.first", "icons.second", "iconic.title"]"#),
        ("Host/Buttons.swift", r#"registry.implement("item.action"); show("card")"#),
        ("Host/Escapes.swift", r#""unused"panel" \"card.detail""#),
        ("Host/Labels.swift", r#"["café", "item-2", "panel"]"#),
        ("Host/PartialLoomLibrary.swift", r#""badge."#),
    ] {
        write(&folder, path, source);
    }
    fs::write(folder.join("Host/Unreadable.swift"), [255]).unwrap();
    let found = screens(&folder, &["Host"]);
    assert_eq!(
        names(&found, "hosts"),
        [
            &["Buttons.swift"][..],
            &["Routes.swift", "Escapes.swift"],
            &["Labels.swift"],
            &["Escapes.swift", "Labels.swift"],
            &[],
        ]
    );
    assert_eq!(
        names(&found, "libraries"),
        [
            &["UILoomLibrary.swift"][..],
            &["UILoomLibrary.swift"],
            &["Buttons.swift"],
            &[],
            &["PartialLoomLibrary.swift"],
        ]
    );
}
