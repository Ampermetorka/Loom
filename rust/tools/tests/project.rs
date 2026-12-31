#![forbid(unsafe_code)]
use loom_tools::{json, mcp::project::Project, protocol::Fields};
use std::fs;
#[test]
fn serves_only_current_project_files_and_handles_invalid_calls() {
    let tmp = std::env::temp_dir().join(format!("loom-tools-project-test-{}", std::process::id()));
    let game = tmp.join("game");
    fs::create_dir_all(&game).unwrap();
    fs::write(tmp.join("other.loom"), "Text(\"PRIVATE\")").unwrap();
    fs::write(
        game.join("test.loom"),
        r#"Button("Save") { emit("saved") }.id("save")"#,
    )
    .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(tmp.join("other.loom"), game.join("link.loom")).unwrap();
    let server = Project::open(&game, None).unwrap();
    let mut input = String::from(
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"tools/list"}
"#,
    );
    for (i, (tool, params)) in [
        (
            "loom_drive",
            r#"{"screen":"test.loom","steps":[{"press":{"role":"button","text":"Save"}}]}"#,
        ),
        (
            "loom_survey",
            r#"{"screens":["test.loom"],"cases":["default"],"jobs":1}"#,
        ),
        ("loom_drive", r#"{"screen":"../other.loom"}"#),
        ("loom_drive", r#"{"screen":"link.loom"}"#),
        ("loom_drive", r#"{"screen":"/absolute.loom"}"#),
        (
            "loom_drive",
            r#"{"screen":"main.loom","strip":"attack.svg"}"#,
        ),
        ("loom_survey", r#"{"screens":["../other.loom"]}"#),
        (
            "loom_drive",
            r#"{"screen":"main.loom","request":"../token"}"#,
        ),
        ("loom_drive", r#"{"screen":"main.loom","steps":"--all"}"#),
    ]
    .iter()
    .enumerate()
    {
        input.push_str(&format!(r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{tool}","arguments":{params}}}}}"#,i+2));
        input.push('\n')
    }
    let mut output = vec![];
    server.serve(input.as_bytes(), &mut output).unwrap();
    fs::remove_dir_all(tmp).unwrap();
    let text = String::from_utf8(output).unwrap();
    assert!(!text.contains("PRIVATE"));
    let replies = text
        .lines()
        .map(|s| json::parse(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(replies.len(), 11);
    assert_eq!(
        replies[0].field("result").string("protocolVersion"),
        Some("2025-03-26")
    );
    let names = replies[1]
        .field("result")
        .field("tools")
        .as_list()
        .unwrap()
        .iter()
        .filter_map(|v| v.string("name"))
        .collect::<Vec<_>>();
    assert_eq!(names, ["loom_drive", "loom_survey"]);
    for (i, msg) in replies.iter().enumerate() {
        assert_eq!(msg.integer("id"), Some(i as i64));
        if i >= 2 {
            assert_eq!(msg.field("result").field("isError").is_truthy(), i >= 4)
        }
    }
    let content = |i: usize| {
        replies[i]
            .field("result")
            .field("content")
            .as_list()
            .unwrap()[0]
            .string("text")
            .unwrap()
    };
    assert!(content(2).contains("saved"));
    assert!(content(3).contains("\"actions\": 1"));
}
#[test]
fn oversized_input_does_not_break_the_next_request() {
    let server = Project::open(&std::env::current_dir().unwrap(), None).unwrap();
    let input = format!(
        "{}\n{}",
        " ".repeat(1 << 20),
        r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#
    );
    let mut output = vec![];
    server.serve(input.as_bytes(), &mut output).unwrap();
    let text = String::from_utf8(output).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.starts_with(r#"{"jsonrpc": "2.0", "id": null, "error": {"code": -32700"#));
    assert!(text.ends_with("\"result\": {}}\n"));
}

#[test]
fn a_project_drive_reads_the_strings_beside_the_screen() {
    let project = std::env::temp_dir().join(format!(
        "loom tools project strings é {}",
        std::process::id()
    ));
    for (folder, catalog) in [("beside", "beside"), ("kept", "kept/assets"), ("up/page", "up")] {
        fs::create_dir_all(project.join(folder)).unwrap();
        fs::create_dir_all(project.join(catalog)).unwrap();
        fs::write(
            project.join(folder).join("main.loom"),
            r#"Text(l10n("Greeting"))"#,
        )
        .unwrap();
        fs::write(
            project.join(catalog).join("Localizable.strings"),
            "\"Greeting\" = \"Good morning\";\r\n",
        )
        .unwrap();
    }
    let server = Project::open(&project, None).unwrap();
    let mut input =
        String::from(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#) + "\n";
    for (i, screen) in ["beside/main.loom", "kept/main.loom", "up/page/main.loom"]
        .iter()
        .enumerate()
    {
        input.push_str(&format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"loom_drive","arguments":{{"screen":"{screen}"}}}}}}"#,
            i + 1
        ));
        input.push('\n');
    }
    let mut output = vec![];
    server.serve(input.as_bytes(), &mut output).unwrap();
    fs::remove_dir_all(project).unwrap();
    for line in String::from_utf8(output).unwrap().lines().skip(1) {
        let reply = json::parse(line).unwrap();
        let content = &reply.field("result").field("content").as_list().unwrap()[0];
        let text = content.string("text").unwrap();
        assert!(text.contains("Good morning"), "{text}");
    }
}

#[test]
fn a_large_catalog_does_not_stop_the_project_server() {
    let project =
        std::env::temp_dir().join(format!("loom-tools-project-catalog-{}", std::process::id()));
    fs::create_dir_all(project.join("en.lproj")).unwrap();
    let page = project.join("main.loom");
    fs::write(&page, r#"Text("Ready")"#).unwrap();
    fs::write(
        project.join("en.lproj/Localizable.strings"),
        "\"Greeting\" = \"Good morning\";\n".repeat(80_000),
    )
    .unwrap();
    let direct = loom_tools::runner::drive::command(&[page.display().to_string()]).unwrap();
    assert!(direct.contains("Ready"), "{direct}");
    let server = Project::open(&project, None).unwrap();
    let input = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"loom_drive","arguments":{"screen":"main.loom"}}}"#;
    let mut output = vec![];
    server.serve(input.as_bytes(), &mut output).unwrap();
    fs::remove_dir_all(project).unwrap();
    let reply = json::parse(String::from_utf8(output).unwrap().trim()).unwrap();
    let content = &reply.field("result").field("content").as_list().unwrap()[0];
    let text = content.string("text").unwrap();
    assert!(text.contains("Ready"), "{text}");
}
