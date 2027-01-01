#![forbid(unsafe_code)]

use std::fs;
use std::process::Command;

fn check(name: &str, files: &[(&str, &str)]) -> String {
    let root = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let input = root.join(files[0].0.split('/').next().unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools")).arg("skin-check").arg(input).args(["--build", "300000"]).output().unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(!output.status.success());
    String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap()
}

fn manifest(id: &str, parent: &str) -> String {
    format!(r#"{{"formatVersion":2,"id":"{id}","name":"P","author":"P","version":"1.0.0","minimumBuild":0,"maximumBuild":99999999,"minimumLoom":9,"maximumLoom":10,"extends":"{parent}"}}"#)
}

#[test]
fn a_cycle_of_parent_skins_is_named() {
    let own = manifest("a", "a");
    let output = check("cycle-own", &[("a/manifest.json", &own)]);
    assert!(output.contains("manifest.extends makes a cycle: it names a again"), "{output}");
    let (a, b) = (manifest("a", "b"), manifest("b", "a"));
    let output = check("cycle-two", &[("a/manifest.json", &a), ("b/manifest.json", &b)]);
    assert!(output.contains("manifest.extends makes a cycle: it names a again"), "{output}");
}

#[test]
fn a_chain_of_five_skins_is_named() {
    let files: Vec<_> = (1..=5).map(|n| (format!("s{n}/manifest.json"), manifest(&format!("s{n}"), &format!("s{}", n + 1)))).collect();
    let files: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let output = check("chain", &files);
    assert!(output.contains("manifest.extends chains more than 4 skins: s5 is the fifth"), "{output}");
}
