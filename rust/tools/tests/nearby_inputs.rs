#![forbid(unsafe_code)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const PRELUDE: &str = "component Badge() { Text(\"Welcome\").id(\"badge\") }\n";
const TEST: &str = "test \"badge\" { expect(element(\"badge\").text == \"Welcome\") }\n";

fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("loom-nearby-{name}-{}", std::process::id()));
    for (name, text) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    folder
}

fn run(folder: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
        .current_dir(folder)
        .env_remove("LOOM_DEVELOPER_CLI")
        .args(args)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

#[test]
fn check_uses_the_prelude_that_test_uses() {
    let root = folder(
        "check",
        &[
            ("prelude.loom", PRELUDE),
            ("screens/page.loom", "Badge()\n"),
            ("screens/page.test.loom", TEST),
        ],
    );
    let page = root.join("screens/page.loom");
    for args in [
        ["test", page.to_str().unwrap()],
        ["check", page.to_str().unwrap()],
        ["check", "screens/page.loom"],
        ["check", "screens"],
        ["check", "."],
    ] {
        let (ok, text) = run(&root, &args);
        assert!(ok, "{args:?}: {text}");
    }
    let (ok, text) = run(&root, &["check", "screens/page.loom", "--trust", "user"]);
    assert!(!ok && text.contains("Badge"), "{text}");
    fs::write(
        root.join("given.loom"),
        "component Other() { Text(\"x\") }\n",
    )
    .unwrap();
    let (ok, text) = run(
        &root,
        &["check", "screens/page.loom", "--prelude", "given.loom"],
    );
    assert!(!ok && text.contains("Badge"), "{text}");
    fs::write(root.join("prelude.loom"), "component Badge( {\n").unwrap();
    let (ok, text) = run(&root, &["check", "screens/page.loom"]);
    assert!(!ok && text.contains("prelude.loom"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn folders_above_the_working_one_give_their_inputs() {
    let root = folder(
        "above",
        &[
            (
                "prelude.loom",
                "component Badge() { Text(l10n(\"Hello\")).id(\"badge\") }\n",
            ),
            ("Localizable.strings", "\"Hello\" = \"Welcome\";\n"),
            ("screens/page.loom", "Badge()\n"),
            ("screens/page.test.loom", TEST),
            ("screens/inner/empty", ""),
        ],
    );
    for (cwd, page) in [("screens", "page.loom"), ("screens/inner", "../page.loom")] {
        for command in ["test", "check"] {
            let (ok, text) = run(&root.join(cwd), &[command, page]);
            assert!(ok, "{cwd} {command} {page}: {text}");
        }
    }
    fs::remove_dir_all(root).unwrap();
}
