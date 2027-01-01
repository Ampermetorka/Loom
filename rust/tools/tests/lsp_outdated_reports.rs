#![forbid(unsafe_code)]

use loom_tools::{
    Value,
    docs::quote,
    lsp::{
        frames::{self, Frames},
        navigation,
        server::{self, Server},
    },
    protocol::Fields,
};
use std::{collections::BTreeMap, fs};

const PAGE: &str = "import b from \"./b.loom\"\nText(b.head())\n";
const HALF: &str = "import b from \"./b.loom\"\n{ Text(b.head())\n";
const HEAD: &str = "import c from \"./c.loom\"\nfunc head() = c.title()\n";
const TITLE: &str = "func title() = \"a\"\n";
const BROKEN: &str = "state n = 1\nfunc title() = \"a\"\n";

fn send(server: &mut Server, shown: &mut BTreeMap<String, usize>, message: &str) {
    let mut stream = Vec::new();
    frames::write(&mut stream, message.as_bytes()).unwrap();
    Frames::default().append(&stream, |item| {
        server.handle(Ok(server::parse(&item).unwrap()), false);
    });
    while let Some(report) = server.work() {
        let params = report.field("params");
        if let Some(uri) = params.string("uri") {
            let count = params.field("diagnostics").as_list().unwrap().len();
            shown.insert(uri.into(), count);
        }
    }
}

fn open(uri: &str, text: &str) -> String {
    format!(
        r#"{{"method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"text":{},"version":1}}}}}}"#,
        quote(uri),
        quote(text)
    )
}

fn change(uri: &str, text: &str) -> String {
    format!(
        r#"{{"method":"textDocument/didChange","params":{{"textDocument":{{"uri":{},"version":2}},"contentChanges":[{{"text":{}}}]}}}}"#,
        quote(uri),
        quote(text)
    )
}

fn close(uri: &str) -> String {
    format!(
        r#"{{"method":"textDocument/didClose","params":{{"textDocument":{{"uri":{}}}}}}}"#,
        quote(uri)
    )
}

fn module_error_under_a_half_typed_page(
    name: &str,
) -> (Server, BTreeMap<String, usize>, [String; 3]) {
    let dir = std::env::temp_dir().join(format!("loom-outdated-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let files = [("a.loom", PAGE), ("b.loom", HEAD), ("c.loom", TITLE)];
    let uris = files.map(|(file, text)| {
        fs::write(dir.join(file), text).unwrap();
        navigation::uri(&dir.join(file))
    });
    let [a, b, c] = &uris;
    let mut server = Server::default();
    let mut shown = BTreeMap::new();
    for message in [
        r#"{"id":1,"method":"initialize","params":{}}"#.into(),
        open(a, PAGE),
        open(b, HEAD),
        open(c, TITLE),
        change(c, BROKEN),
        change(a, HALF),
    ] {
        send(&mut server, &mut shown, &message);
    }
    assert!(shown[b] > 0);
    (server, shown, uris)
}

#[test]
fn a_half_typed_page_does_not_keep_the_error_of_a_fixed_module() {
    let (mut server, mut shown, [a, b, c]) = module_error_under_a_half_typed_page("fixed");
    send(&mut server, &mut shown, &change(&c, TITLE));
    assert!(shown[&a] > 0);
    assert_eq!(shown[&b], 0);
    assert_eq!(shown[&c], 0);
}

#[test]
fn a_half_typed_page_does_not_keep_the_error_of_a_discarded_buffer() {
    let (mut server, mut shown, [a, b, c]) = module_error_under_a_half_typed_page("discarded");
    send(&mut server, &mut shown, &close(&c));
    assert!(shown[&a] > 0);
    assert_eq!(shown[&b], 0);
}
