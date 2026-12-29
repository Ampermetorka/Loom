#![forbid(unsafe_code)]

mod program;

use loom_tools::{Value, json, protocol::Fields};
use program::{Folder, loomc, write};

#[test]
fn a_tool_call_tells_its_result_by_the_exit_code() {
    let folder = Folder::new();
    let listed = loomc(&folder, &["tools"]);
    assert_eq!((listed.code, listed.stderr.as_str()), (Some(0), ""));
    let schemas = json::parse(&listed.stdout).unwrap();
    assert_eq!(
        schemas.as_list().unwrap()[0].string("name"),
        Some("loom_docs")
    );

    for (topic, code) in [("Toggle", 0), ("no_such_topic_xyz", 1)] {
        let args = format!(r#"{{"topic": "{topic}"}}"#);
        let answer = loomc(&folder, &["tool", "loom_docs", &args]);
        assert_eq!((answer.code, answer.stderr.as_str()), (Some(code), ""));
        let report = json::parse(&answer.stdout).unwrap();
        assert_eq!(report.field("ok"), &Value::Bool(code == 0), "{topic}");
    }

    write(
        &folder,
        "packages/Shop/Sources/ShopUI/Loom/shop.home.loom",
        "Text(\"Tea\")\n",
    );
    write(&folder, "overrides/shop.home.loom", "Text(\"Coffee\")\n");
    let page = r#"{"id": "shop.home"}"#;
    let folders = ["--repo", ".", "--overrides", "overrides"];
    let args = [&["tool", "loom_read_screen", page], &folders[..]].concat();
    let read = loomc(&folder, &args);
    assert_eq!((read.code, read.stderr.as_str()), (Some(0), ""));
    let read = json::parse(&read.stdout).unwrap();
    assert_eq!(read.string("source"), Some("Text(\"Coffee\")\n"));

    let option = loomc(&folder, &["tool", "loom_docs", "--out", "x"]);
    assert_eq!((option.code, option.stdout.as_str()), (Some(1), ""));
    assert_eq!(option.stderr, "unknown option --out for loomc tool\n");
}
