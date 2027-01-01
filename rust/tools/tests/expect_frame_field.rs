mod support;

use loom_tools::{json, protocol::Fields};
use std::{fs, process::Command};

#[test]
fn a_misspelled_frame_field_fails_the_test() {
    let folder = support::Folder::new();
    fs::write(folder.join("page.loom"), "Text(\"Page\").id(\"title\")\n").unwrap();
    for (body, error) in [
        ("expect(element(\"title\").frame.width > 0)", None),
        (
            "expect(element(\"title\").frame.wdith != 100)",
            Some("element(\"title\").frame has no wdith; it has "),
        ),
    ] {
        fs::write(folder.join("page.test.loom"), format!("test \"t\" {{\n    {body}\n}}\n")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
            .current_dir(&*folder)
            .args(["test", "--json", "page.loom"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let report = json::read(&output.stdout, 8192, 24, true).unwrap();
        match error {
            None => assert!(output.status.success(), "{text}"),
            Some(error) => {
                assert!(!output.status.success(), "{text} {report:?}");
                assert!(text.replace("\\\"", "\"").contains(error), "{text}");
            }
        }
    }
}
