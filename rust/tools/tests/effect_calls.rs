#![forbid(unsafe_code)]

use std::{fs, process::Command};

const PAGE: &str = r#"import effects

state done = 0

on fly() {
    effects.fly("frames:builtin:still", [1, 2, 3, 4], "seat", ["then": "landed"])
}

on play() {
    effects.play("frames:builtin:once", "seat", ["size": 80, "then": "landed"])
}

on landed() { done = done + 1 }

VStack { Text("x").id("seat") }
"#;

const TEST: &str = r#"test "the host is asked to draw frames" {
    handle("fly")
    expectCall("effects.fly", args: ["frames:builtin:still", [1, 2, 3, 4], "seat", ["then": "landed"]], count: 1)
    handle("play")
    expectCall("effects.play", args: ["frames:builtin:once", "seat", ["size": 80, "then": "landed"]], count: 1)
    advance(1000)
    expect(state("done") == 2)
}
"#;

#[test]
fn effects_with_frames_are_recorded_and_finish() {
    let folder = std::env::temp_dir().join(format!("loom-effect-calls-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("page.loom");
    fs::write(&path, PAGE).unwrap();
    fs::write(path.with_extension("test.loom"), TEST).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools"))
        .arg("test")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("1 passed"), "{output}");
}
