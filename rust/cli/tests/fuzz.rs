#![forbid(unsafe_code)]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{self, Command},
};

struct Folder(PathBuf);

impl Folder {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = Self(env::temp_dir().join(format!("loom-cli-fuzz-{}", process::id())));
        for (name, text) in files {
            folder.write(name, text);
        }
        folder
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(folder: &Path, args: &str) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_loomc")).current_dir(folder).args(args.split(' ')).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (output.status.code(), text(output.stdout), text(output.stderr))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn fuzz_takes_the_corpus_and_the_prelude_of_a_profile() {
    let profile = r#"{"name":"Shop","libraries":[],"prelude":"prelude.loom","tooling":{"fuzzCorpusDirectory":"corpus"}}"#;
    let regression = "Text(\"A saved regression\")";
    let folder = Folder::new(&[
        ("host/profile.json", profile),
        ("host/prelude.loom", "component Badge() { Text(\"From the prelude\") }\n"),
        ("repo/corpus/page.loom", regression),
        ("repo/packages/Shop/Sources/Shop/Loom/main.loom", "Badge()"),
    ]);
    let fuzz = |args: &str| run(&folder.0, args);
    let refused = |args: &str, message: &str| {
        let (code, output, error) = fuzz(args);
        assert_eq!((code, output.as_str()), (Some(2), ""), "{args}");
        assert!(error.contains(message), "{args}: {error}");
    };
    let host = "--repo repo --profile host";
    for (target, expected) in [("runtime", hex(regression)), ("compiler", hex("A saved")), ("decoder", hex("From the prelude"))] {
        let input = format!("fuzz-input {target} 7 0 60");
        assert!(!fuzz(&format!("{input} --repo repo")).1.contains(&expected), "{target}");
        let (code, output, error) = fuzz(&format!("{input} {host}"));
        assert_eq!((code, error.as_str()), (Some(0), ""), "{target}");
        assert!(output.contains(&expected), "{target}");
    }
    let (code, output, error) = fuzz(&format!("fuzz --targets runtime --seed 7 --seconds 1 --out out {host}"));
    assert_eq!((code, error.as_str()), (Some(0), ""), "{output}");
    assert!(output.contains(" cases, 0 failures") && !output.contains("runtime: 0 cases"), "{output}");

    for host in ["", " --repo repo"] {
        for target in ["runtime", "compiler", "decoder", "json"] {
            let (code, output, error) = fuzz(&format!("fuzz-run {target} 7 0 3{host}"));
            assert_eq!((code, output.as_str(), error.as_str()), (Some(0), "0\n1\n2\ndone\n", ""), "{target}{host}");
        }
    }
    refused("fuzz-run runtime 7 0 1 --repo repo --profile", "--profile requires one value");
    refused("fuzz-run runtime 7 0 1 --repo none --profile host", "--repo is not a directory");
    refused("fuzz-run runtime 7 0 1 --profile host", "host: fuzzCorpusDirectory needs --repo");
    refused("fuzz-run runtime 7 0 1 --repo repo --profile none", "none: ");
    fs::write(folder.0.join("repo/corpus/broken.loom"), [0xff]).unwrap();
    refused(&format!("fuzz-run runtime 7 0 1 {host}"), "broken.loom: ");
    fs::remove_file(folder.0.join("repo/corpus/broken.loom")).unwrap();
    folder.write("host/prelude.loom", "component {");
    for command in ["fuzz --targets runtime --seconds 1 --out out", "fuzz-run runtime 7 0 1", "fuzz-input runtime 7 0 1"] {
        refused(&format!("{command} {host}"), "the prelude of the host: ");
    }
    assert_eq!(fuzz(&format!("fuzz-run json 7 0 1 {host}")).0, Some(0));
    folder.write("host/prelude.loom", "");
    fs::remove_dir_all(folder.0.join("repo/corpus")).unwrap();
    refused(&format!("fuzz-run runtime 7 0 1 {host}"), "corpus: ");
}
