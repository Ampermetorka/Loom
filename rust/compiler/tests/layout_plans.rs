#![forbid(unsafe_code)]

#[path = "../plans.rs"]
mod plans;

use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn the_nine_layout_plans_compile() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("plans");
    let names = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|ext| ext == "loom"))
        .map(|file| file.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect::<BTreeSet<_>>();
    assert_eq!(names, BTreeSet::from(plans::NAMES.map(String::from)));
    for name in plans::NAMES {
        let source = fs::read_to_string(folder.join(format!("{name}.loom"))).unwrap();
        let bytes = plans::compile(name, &source).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(bytes.starts_with(b"LOOM"), "{name}");
    }
}

#[test]
fn invalid_layout_source_is_rejected() {
    assert!(plans::compile("test", "state =").is_err());
}
