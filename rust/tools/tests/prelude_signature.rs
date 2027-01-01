#![forbid(unsafe_code)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const SIGNATURE: &str = "\u{feff}";
const TILE: &str = "component Tile() { Text(\"Tile\") }\n";

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("loom-signed-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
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
    (output.status.success(), String::from_utf8(text).unwrap())
}

/// Runs the command with each file saved without and then with a UTF-8 signature.
/// The signature changes nothing that is printed and stays in the files.
fn same_with_signature(folder: &Path, files: &[(&str, &str)], args: &[&str]) {
    let save = |signature: &str| {
        for (name, text) in files {
            fs::write(folder.join(name), format!("{signature}{text}")).unwrap();
        }
        run(folder, args)
    };
    let plain = save("");
    let signed = save(SIGNATURE);
    assert_eq!(signed, plain, "{args:?}");
    for (name, text) in files {
        let saved = fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(saved, format!("{SIGNATURE}{text}"), "{name}");
    }
}

#[test]
fn prelude_option_takes_one_signature() {
    let root = folder("option");
    fs::write(root.join("card.loom"), "Tile()\n").unwrap();
    let args = ["check", "card.loom", "--prelude", "prelude.loom"];
    same_with_signature(&root, &[("prelude.loom", TILE)], &args);
    assert!(run(&root, &args).0);
    same_with_signature(&root, &[("prelude.loom", "component Tile( {\n")], &args);
    assert!(!run(&root, &args).0);
    fs::write(
        root.join("prelude.loom"),
        format!("{SIGNATURE}{SIGNATURE}{TILE}"),
    )
    .unwrap();
    let (ok, text) = run(&root, &args);
    assert!(!ok && text.contains("1:1: an invisible character (U+FEFF) is here"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn prelude_beside_the_screen_takes_one_signature() {
    let root = folder("nearby");
    fs::write(root.join("card.loom"), "Tile()\n").unwrap();
    let args = ["tree", "card.loom"];
    same_with_signature(&root, &[("prelude.loom", TILE)], &args);
    let (ok, text) = run(&root, &args);
    assert!(ok, "{text}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn profile_prelude_takes_one_signature() {
    let root = folder("profile-prelude");
    fs::write(root.join("card.loom"), "Tile()\n").unwrap();
    fs::write(
        root.join("profile.json"),
        r#"{"name":"Sample","libraries":[],"prelude":"prelude.loom"}"#,
    )
    .unwrap();
    let args = ["check", "card.loom", "--profile", "."];
    same_with_signature(&root, &[("prelude.loom", TILE)], &args);
    assert!(run(&root, &args).0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn profile_pages_take_one_signature() {
    let root = folder("pages");
    fs::write(
        root.join("profile.json"),
        r#"{"name":"Sample","libraries":[],"preludeDocs":"prelude.md","docs":{"shopguide":"guide.md"}}"#,
    )
    .unwrap();
    let files = [
        ("prelude.md", "# Shop prelude\n\nUse Tile().\n"),
        ("guide.md", "## Checkout\n\nAlways show the currency.\n"),
    ];
    for topic in ["shopguide Checkout", "shopguide", "prelude"] {
        let args = ["docs", "--profile", ".", topic];
        same_with_signature(&root, &files, &args);
        let (ok, text) = run(&root, &args);
        assert!(ok, "{text}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contract_reference_takes_one_signature() {
    let root = folder("reference");
    let action = "component Action() { Text(\"Open\").id(\"press\") }\n";
    fs::write(root.join("prelude.loom"), action).unwrap();
    fs::write(
        root.join("catalog.json"),
        r#"{"Action":{"family":"test","version":1,"summary":"","parameters":[],"sample":"","ids":["press"]}}"#,
    )
    .unwrap();
    fs::write(
        root.join("profile.json"),
        r#"{"name":"Sample","libraries":[],"referencePrelude":"reference.loom"}"#,
    )
    .unwrap();
    let shared = [
        "contract-test",
        "--contracts",
        "catalog.json",
        "--prelude",
        "prelude.loom",
    ];
    for source in [["--reference", "reference.loom"], ["--profile", "."]] {
        let args = [&shared[..], &source[..]].concat();
        same_with_signature(&root, &[("reference.loom", action)], &args);
        let (ok, text) = run(&root, &args);
        assert!(ok, "{text}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// An exported profile loads, whichever way its signed prelude came in.
#[test]
fn exported_profile_of_a_signed_prelude_loads() {
    let root = folder("export");
    fs::write(root.join("card.loom"), "Tile()\n").unwrap();
    fs::write(root.join("prelude.loom"), format!("{SIGNATURE}{TILE}")).unwrap();
    fs::write(
        root.join("profile.json"),
        r#"{"name":"Sample","libraries":[],"prelude":"prelude.loom"}"#,
    )
    .unwrap();
    for (out, option, from) in [
        ("by-option", "--prelude", "prelude.loom"),
        ("by-profile", "--profile", "."),
    ] {
        let (ok, text) = run(&root, &["export-profile", out, option, from]);
        assert!(ok, "{text}");
        let exported = fs::read_to_string(root.join(out).join("prelude.loom")).unwrap();
        assert_eq!(exported, TILE, "{out}");
        let (ok, text) = run(&root, &["check", "card.loom", "--profile", out]);
        assert!(ok, "{out}: {text}");
    }
    fs::remove_dir_all(root).unwrap();
}
