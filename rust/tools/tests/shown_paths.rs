#![cfg(windows)]
#![forbid(unsafe_code)]

use std::{fs, path::Path, process::Command};

fn output(folder: &Path, arguments: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn write_pages(folder: &Path) {
    fs::create_dir_all(folder.join("modules")).unwrap();
    fs::write(folder.join("ok.loom"), "VStack { Text(\"a\").id(\"a\") }\n").unwrap();
    fs::write(folder.join("ok.test.loom"), "test \"fails\" {\n    expect(element(\"a\").text == \"b\")\n}\n").unwrap();
    fs::write(folder.join("ok.mock.json"), "{\"nothing\": 1}\n").unwrap();
    fs::write(folder.join("page.loom"), "import \"./modules/m.loom\"\nVStack { Text(a) }\n").unwrap();
    fs::write(folder.join("modules/m.loom"), "let a = missing\n").unwrap();
}

#[test]
fn messages_name_files_without_the_verbatim_prefix() {
    let folder = std::env::temp_dir().join(format!("loom-shown-paths-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    write_pages(&folder);
    for arguments in [
        &["check", "."][..],
        &["check", "page.loom"],
        &["check", "--json", "."],
        &["test", "."],
        &["test", "--json", "."],
        &["tree", "ok.loom"],
        &["validate", "ok.loom"],
        &["budget", "ok.loom"],
    ] {
        let text = output(&folder, arguments);
        assert!(text.contains(".loom") || text.contains(".mock.json"), "{arguments:?}: {text}");
        assert!(!text.contains(r"\\?\") && !text.contains(r"\\\\?\\"), "{arguments:?}: {text}");
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_long_path_is_opened_and_keeps_its_prefix() {
    let root = std::env::temp_dir().join(format!("loom-long-paths-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let folder = root.join("a".repeat(120)).join("b".repeat(120));
    write_pages(&folder);
    let text = output(&root, &["check", "."]);
    assert!(text.contains("unknown name missing"), "{text}");
    assert!(text.contains(r"\\?\"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_share_is_opened_and_named_as_a_share() {
    let folder = std::env::temp_dir().join(format!("loom-unc-paths-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    write_pages(&folder);
    let local = folder.to_str().unwrap();
    let (drive, rest) = local.split_once(r":\").unwrap();
    let share = format!(r"\\localhost\{drive}$\{rest}");
    for arguments in [["check", share.as_str()], ["test", share.as_str()]] {
        let text = output(&folder, &arguments);
        assert!(text.contains(r"\\localhost\"), "{arguments:?}: {text}");
        assert!(!text.contains(r"\\?\"), "{arguments:?}: {text}");
    }
    fs::remove_dir_all(folder).unwrap();
}
