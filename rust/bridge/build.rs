#![forbid(unsafe_code)]

#[path = "../compiler/plans.rs"]
mod plans;

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut table = String::from("&[\n");
    for name in plans::NAMES {
        println!("cargo:rerun-if-changed=../compiler/plans/{name}.loom");
        let source = fs::read_to_string(format!("../compiler/plans/{name}.loom")).unwrap();
        let bytes = plans::compile(name, &source).unwrap_or_else(|error| panic!("{name}: {error}"));
        fs::write(out.join(format!("{name}.loomb")), bytes).unwrap();
        writeln!(
            table,
            r#"("{name}", include_bytes!("{name}.loomb") as &[u8]),"#
        )
        .unwrap();
    }
    table.push_str("]\n");
    fs::write(out.join("layout_plans.rs"), table).unwrap();
}
