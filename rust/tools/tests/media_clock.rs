#![forbid(unsafe_code)]

use std::{fs, process::Command};

const PAGE: &str = r#"import time

state start = 0.0
state passed = 0.0

on begin() { start = time.media() }
on read() { passed = time.media() - start }
on mark() { start = time.media() - 1 / 60 }

Text(passed)
"#;

const TEST: &str = r#"test "the media clock moves with advance and with nothing else" {
    handle("begin")
    handle("read")
    expect(state("passed") == 0)
    advance(5000)
    handle("read")
    expect(abs(state("passed") - 5) < 0.000001)
    handle("mark")
    expect(state("start") > 0)
}
"#;

#[test]
fn media_clock_follows_the_test_clock() {
    let folder = std::env::temp_dir().join(format!("loom-media-clock-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("page.loom");
    fs::write(&path, PAGE).unwrap();
    fs::write(path.with_extension("test.loom"), TEST).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_loom-tools")).arg("test").arg(&path).output().unwrap();
    fs::remove_dir_all(&folder).unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("1 passed"), "{output}");
}
