mod support;

use loom_tools::check::Environment;
use std::{fs, process::Command};

#[test]
fn a_quoted_condition_fails_check_and_test() {
    let folder = support::Folder::new();
    fs::write(folder.join("page.loom"), "state n = 1\nText(\"{n}\")\n").unwrap();
    for (body, ok) in [
        ("expect(state(\"n\") == 1)", true),
        ("expect(\"state(n) == 2\")", false),
        ("expect(\"n is \\(state(\"n\"))\")", false),
    ] {
        fs::write(folder.join("page.test.loom"), format!("test \"t\" {{\n    {body}\n}}\n")).unwrap();
        let checked = Environment::default().check(folder.join("").as_path()).unwrap().json();
        assert_eq!(checked.contains("expect needs a condition, not a text"), !ok, "{checked}");
        let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
            .current_dir(&*folder)
            .args(["test", "page.loom"])
            .output()
            .unwrap();
        assert_eq!(output.status.success(), ok, "{body}");
    }
}
