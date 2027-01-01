#![forbid(unsafe_code)]

mod program;

use program::{Folder, loomc};

#[test]
fn a_refused_option_says_what_is_wrong_with_it() {
    let folder = Folder::new();
    for (args, message) in [
        (&["check", "--repo=."][..], "unknown option --repo=. for loomc check; write it as --repo ."),
        (&["test", "page.loom", "--filter=tea"], "unknown option --filter=tea for loomc test; write it as --filter tea"),
        (&["check", "--bogus=1"], "unknown option --bogus=1 for loomc check"),
        (&["check", "--repo", ".", "--repo", "."], "--repo is given twice"),
        (&["check", "--repo"], "--repo requires one value"),
        (&["check", "--trust", "app", "--trust", "app"], "--trust is given twice"),
    ] {
        let answer = loomc(&folder, args);
        assert_ne!(answer.code, Some(0), "{args:?}");
        assert_eq!(answer.stderr, format!("{message}\n"), "{args:?}");
    }
}
