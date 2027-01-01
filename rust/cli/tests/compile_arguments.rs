#![forbid(unsafe_code)]

mod program;

use program::{Folder, loomc, write};

#[test]
fn an_argument_that_does_nothing_is_named() {
    let folder = Folder::new();
    write(&folder, "page.loom", "Text(\"Tea\")\n");
    let ignored = |arg: &str| {
        format!("warning: loomc ignores {arg}, which it does not read when it compiles a file. Run loomc help.\n")
    };
    for arg in ["--output", "-o=page.loomb", "--dmup", "--json", "other.loom"] {
        let answer = loomc(&folder, &["page.loom", arg]);
        assert_eq!((answer.code, answer.stderr), (Some(0), ignored(arg)), "{arg}");
    }
    for arg in ["--prelude", "--library", "--profile"] {
        let answer = loomc(&folder, &["page.loom", arg]);
        let warning = format!("warning: {arg} has no value, so loomc ignores it\n");
        assert_eq!((answer.code, answer.stderr), (Some(0), warning), "{arg}");
    }
    let quiet = loomc(&folder, &["page.loom", "-o", "page.loomb", "--dump", "--skip-modules", "--host-prelude"]);
    assert_eq!((quiet.code, quiet.stderr.as_str()), (Some(0), ""));
}
