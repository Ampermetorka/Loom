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

#[test]
fn a_broken_json_file_of_a_skin_names_the_place() {
    let broken = "{\n  \"a\": 1,,\n}";
    for name in ["manifest.json", "theme.json", "style.json", "palette.json"] {
        let manifest = ("skin/manifest.json", "{}");
        let file = format!("skin/{name}");
        let files = if name == "manifest.json" { vec![(file.as_str(), broken)] } else { vec![manifest, (file.as_str(), broken)] };
        let output = check("json-place", &files);
        assert!(output.contains(&format!("Make {name} a JSON object. It stops being JSON at line 2, column ")), "{output}");
    }
    let output = check("json-place-packed", &[("skin.tgskin", broken)]);
    assert!(output.contains("Expected a source skin package. It stops being JSON at line 2, column "), "{output}");
    let output = check("json-place-list", &[("skin/manifest.json", "[]")]);
    assert!(output.trim_end().ends_with("Make manifest.json a JSON object."), "{output}");
}
