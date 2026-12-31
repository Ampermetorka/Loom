#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::Trust,
    session::{Event, Session},
};

fn texts_after_load(source: &str) -> Vec<String> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("load", &[])]).unwrap();
    let texts = session
        .properties()
        .iter()
        .filter(|property| property.key == 0);
    texts
        .map(|property| session.values().text(property.value).unwrap())
        .collect()
}

#[test]
fn a_new_field_of_a_record_shows_after_a_shorter_record_was_read() {
    let page = r#"
state user = ["id": 1]
state other = ""
on load() {
    user.name = "Ann"
    let guest = ["id": 2]
    other = guest.name ?? "no name"
}
VStack {
    for t in ["a"] key t { Text(join(keys(["name": t]), ",")) }
    Text("user: \(user.name)")
    Text("other: \(other)")
}
"#;
    assert_eq!(
        texts_after_load(page),
        ["name", "user: Ann", "other: no name"]
    );
}

#[test]
fn a_missing_field_is_nil_after_a_longer_record_was_read() {
    let page = r#"
state user = ["id": 1]
state shown = ""
state guest = ""
on load() {
    user.name = "Ann"
    shown = user.name
    let visitor = ["id": 2]
    let secret = ["pin", "1234"]
    guest = visitor.name ?? "no name"
}
VStack {
    for t in ["a"] key t { Text(join(keys(["name": t]), ",")) }
    Text("user: \(user.name)")
    Text("guest: \(guest)")
}
"#;
    assert_eq!(
        texts_after_load(page),
        ["name", "user: Ann", "guest: no name"]
    );
}

#[test]
fn keys_written_one_at_a_time_make_the_record_that_a_literal_makes() {
    let words = [
        "b", "", "z", "ZZ", "e\u{301}", "я", "aa", "é", "10", "9", "日", "~", "👍", "Ann", "a",
        "é", "n", "u:2", "u:10", "u:1", "ß", "A", " ",
    ];
    for count in [1, 5, 15, 16, 17, 23, 90] {
        let names: Vec<String> = (0..count)
            .map(|at| {
                if at < words.len() {
                    words[at].into()
                } else {
                    format!("{}:{}", words[at % words.len()], at * 7919 % 101)
                }
            })
            .collect();
        let pairs: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(at, name)| format!("\"{name}\": {at}"))
            .collect();
        let list = names
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ");
        for start in ["[:]", r#"["m": -1, "f": -2]"#] {
            let page = format!(
                r#"
state written = {start}
state kept = [:]
state literal = [:]
on load() {{
    var at = 0
    for name in [{list}] {{
        written[name] = at
        if at == 3 {{ kept = written }}
        at += 1
    }}
    literal = [...{start}, ...[{}]]
}}
VStack {{
    Text(join(keys(written), "|"))
    Text(join(keys(literal), "|"))
    Text(join(map(keys(written), k => "\(written[k])"), "|"))
    Text(join(map(keys(literal), k => "\(literal[k])"), "|"))
    Text("\(all([{list}], n => written[n] == literal[n] && written[n] != nil))")
    Text("\(count(kept))")
}}
"#,
                pairs.join(", ")
            );
            let shown = texts_after_load(&page);
            assert_eq!(
                (&shown[0], &shown[2]),
                (&shown[1], &shown[3]),
                "{count} {start}"
            );
            assert_eq!(shown[4], "true", "{count} {start}");
            let first = if count > 3 {
                4 + start.matches('"').count() / 2
            } else {
                0
            };
            assert_eq!(shown[5], first.to_string(), "{count} {start}");
        }
    }
}
