#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};
use loom_motion::{
    Rect,
    element_transition::{Context, Moving, Side},
};
use loom_runtime::access::Role;
use loom_tools::{
    Value,
    check::Environment,
    docs::quote,
    json,
    lsp::server::{Hints, Host, Server},
    protocol::Fields,
};

fn ask(server: &mut Server, method: &str, params: &str, request: bool) -> Option<Value> {
    let id = if request { r#""id":1,"# } else { "" };
    let message = format!(r#"{{{id}"method":{},"params":{params}}}"#, quote(method));
    server.handle(
        Ok(json::read(message.as_bytes(), 200_000, 48, false).unwrap()),
        false,
    )
}

fn complete(marked: &str, marker: char, hints: Hints) -> (String, Value) {
    let (before, after) = marked.split_once(marker).unwrap();
    let source = format!("{before}{after}");
    let mut server = Server::new(
        Environment::default(),
        Host {
            hints,
            ..Host::default()
        },
    );
    ask(&mut server, "initialize", "{}", true).unwrap();
    let text = quote(&source);
    let document = format!(r#"{{"textDocument":{{"uri":"untitled:a","text":{text}}}}}"#);
    ask(&mut server, "textDocument/didOpen", &document, false);
    let row = before.matches('\n').count();
    let column = before.rsplit('\n').next().unwrap().encode_utf16().count();
    let params = format!(
        r#"{{"textDocument":{{"uri":"untitled:a"}},"position":{{"line":{row},"character":{column}}}}}"#
    );
    let answer = ask(&mut server, "textDocument/completion", &params, true).unwrap();
    (source, answer.field("result").field("items").clone())
}

fn theme(fonts: bool) -> Hints {
    let mut hints = Hints::default();
    hints.colors = vec!["accent".into(), "text".into()];
    if fonts {
        hints.fonts = vec!["body".into(), "title".into()];
    }
    hints
}

fn labels(marked: &str, fonts: bool) -> Vec<String> {
    let (_, items) = complete(marked, '§', theme(fonts));
    items
        .as_list()
        .unwrap()
        .iter()
        .map(|i| i.string("label").unwrap().to_owned())
        .collect()
}

#[test]
fn enum_cases_are_offered_wherever_an_enum_is_expected() {
    let declarations = concat!(
        "enum Tab { all, unread, folder(string) }\n",
        "enum Size { small, large }\n",
        "type Chat { tab: Tab, title: string }\n",
        "state tab: Tab = .all\n",
        "state title: Size = .small\n",
        "state chat: Chat = [\"tab\": .all, \"title\": \"\"]\n",
        "component Row(tab: Tab, title = \"\") { Text(title) }\n",
        "func pick(tab: Tab, fallback: Tab?) -> Tab = tab\n",
    );
    for usage in [
        r#"Button("Unread") { tab = .§ }"#,
        r#"Button("Unread") { chat.tab = .§all }"#,
        r#"Button("Unread") { tab = tab == Tab.all ? .§ }"#,
        r#"Button("Unread") { tab = tab == Tab.all ? Tab.unread : .§ }"#,
        r#"Button("Unread") { tab = tab == Tab.all ? tab == Tab.unread ? .§ }"#,
        r#"Button("Unread") { chat = ["tab": .§, "title": ""] }"#,
        "Row(tab: .§)",
        r#"Row(title: "Unread", tab: .§all)"#,
        "Text(pick(.§, nil))",
        "Text(pick(tab, .§))",
        r#"VStack { if chat.tab == .§ { Text("") } }"#,
        r#"Text("").color(chat.tab != .§all ? .accent : .text)"#,
        "VStack {\n    let size: Size = chat.tab == .§all ? .small : .large\n}",
        r#"Button("Unread") { tab = .§"#,
    ] {
        assert_eq!(
            labels(&format!("{declarations}{usage}"), false),
            ["all", "unread"],
            "{usage}"
        );
    }
    assert_eq!(
        labels(&format!("{declarations}Row(tab: .un§)"), false),
        ["unread"]
    );
    assert_eq!(
        labels(&format!(r#"{declarations}Text("").color(.§)"#), false),
        ["accent", "text"]
    );
    let actual = labels(
        &format!("{declarations}Text(chat.title == .§ ? \"\" : \"\")"),
        false,
    );
    assert_eq!(&actual[..2], ["accent", "text"]);
}

#[test]
fn modifiers_offer_their_own_values_instead_of_colours() {
    let libraries = Libraries::standard();
    for (usage, value) in [
        (r#"Text("").weight(.§)"#, "semibold"),
        (r#"Text("").fontWeight(.§)"#, "bold"),
        (r#"Image("a").symbol(size: 18, weight: .§)"#, "semibold"),
        (r#"Text("").frame(width: 20, maxWidth: .§)"#, "infinity"),
        (r#"Text("").layoutDirection(.§)"#, "leftToRight"),
        (r#"ZStack(alignment: .§) { Text("") }"#, "topLeading"),
        (r#"ScrollView(anchor: .§) { Text("") }"#, "bottom"),
    ] {
        let source = usage.replace('§', value);
        let result = compile(
            &source,
            &Options {
                trust: Trust::App,
                prelude: None,
                libraries: &libraries,
                resolver: None,
                source_id: None,
                lints: false,
                pixels: false,
            },
        );
        assert!(result.is_ok(), "{usage}");
        let actual = labels(usage, false);
        assert!(
            actual.iter().any(|label| label == value),
            "{usage}: {actual:?}"
        );
        assert!(
            !actual.iter().any(|label| label == "accent"),
            "{usage}: {actual:?}"
        );
    }
}

fn warnings(source: &str) -> Vec<String> {
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let result = compile(source, &options);
    let document = result.unwrap_or_else(|e| panic!("{source}: {}", e.message));
    document
        .warnings
        .iter()
        .map(|w| w.message.clone())
        .collect()
}

#[test]
fn every_font_weight_is_offered_from_regular_on() {
    let weights = [
        "regular",
        "medium",
        "semibold",
        "bold",
        "heavy",
        "black",
        "ultraLight",
        "thin",
        "light",
    ];
    for usage in [
        r#"Text("a").weight(.§)"#,
        r#"Text("a").fontWeight(.§)"#,
        r#"Text("a").font(size: 14, weight: .§)"#,
        r#"Image("a").symbol(size: 18, weight: .§)"#,
    ] {
        assert_eq!(labels(usage, false), weights, "{usage}");
        for weight in weights {
            let found = warnings(&usage.replace('§', weight));
            assert!(!found.iter().any(|w| w.contains("weight")), "{found:?}");
        }
    }
    assert_eq!(labels(r#"Text("a").font(.§)"#, true), ["body", "title"]);
    assert_eq!(labels(r#"Text("a").font(size: .§)"#, true), [""; 0]);
}

const TRANSITION: Context = Context {
    frame: Rect::new(10., 10., 80., 30.),
    container_width: None,
    mirrored: false,
    own: None,
    animation: 0.,
    update_duration: 0.,
    blur_limit: 0.,
};

fn enters(name: &str) -> bool {
    let side = Side::read(name, |s| s.parse().ok());
    Moving::entering(side, TRANSITION, 0.).moves(0.)
}

fn leaves(name: &str) -> bool {
    let side = Side::read(name, |s| s.parse().ok());
    let mut moving = Moving::default();
    moving.leaving(side, TRANSITION, 0.);
    name == "fade" || moving.travels()
}

#[test]
fn a_transition_after_a_dot_offers_every_entrance_that_plays() {
    let usage = r#"Rect().transition(.§)"#;
    let names = labels(usage, false);
    for name in &names {
        assert_eq!(warnings(&usage.replace('§', name)), [""; 0], "{name}");
        assert!(enters(name), "{name}");
    }
    assert!(!enters("unknown"));
    assert_eq!(
        names,
        [
            "fade",
            "pop",
            "slide",
            "bounce",
            "slideLeading",
            "grow",
            "springGrow",
            "softGrow",
            "slideRight",
            "slideLeft",
            "slideBottom",
            "slideTop",
            "slideRightFade",
            "slideLeftFade",
            "slideBottomFade",
            "slideTopFade",
        ]
    );
}

#[test]
fn a_transition_in_quotes_offers_the_names_of_its_side() {
    let mut entrances = labels(r#"Rect().transition(.§)"#, false);
    let unfinished = r#"Rect().transition("§|shrink")"#;
    assert_eq!(labels(unfinished, false), entrances);
    entrances.extend(
        [
            "grow|shrink",
            "springGrow|springShrink",
            "softGrow|softShrink",
        ]
        .map(String::from),
    );
    let whole = labels(r#"Rect().transition("§")"#, false);
    assert_eq!(whole, entrances);
    for name in &whole {
        let (enter, exit) = name.split_once('|').unwrap_or((name, "fade"));
        assert!(enters(enter) && leaves(exit), "{name}");
    }
    let exits = labels(r#"Rect().transition("grow@0.9|§")"#, false);
    assert!(exits.iter().all(|name| leaves(name)), "{exits:?}");
    assert!(!leaves("unknown") && !leaves("pop"));
    assert_eq!(
        exits,
        [
            "fade",
            "shrink",
            "springShrink",
            "softShrink",
            "slideRight",
            "slideLeft",
            "slideBottom",
            "slideTop",
            "slideRightFade",
            "slideLeftFade",
            "slideBottomFade",
            "slideTopFade",
        ]
    );
    assert_eq!(
        labels(r#"Rect().transition(mode == "a" ? "softG§" : "")"#, false),
        ["softGrow", "softGrow|softShrink"]
    );
    for usage in [
        r#"Rect().transition(mode == "§" ? .fade : .pop)"#,
        r#"Rect().accessibilityRole(kind != "§" ? "link" : "none")"#,
    ] {
        assert_eq!(labels(usage, false), [""; 0], "{usage}");
    }
    for text in ["grow/0.2/§", "grow+§", "grow|fade+§"] {
        let usage = format!(r#"Rect().transition("{text}")"#);
        assert_eq!(labels(&usage, false), [""; 0], "{usage}");
    }
    assert_eq!(
        labels(r#"Rect().transition("softGrow|soft§")"#, false),
        ["softShrink"]
    );
}

#[test]
fn every_documented_accessibility_role_is_offered() {
    let roles = [
        "button",
        "checkBox",
        "radioButton",
        "staticText",
        "link",
        "image",
        "slider",
        "levelIndicator",
        "progressIndicator",
        "group",
        "groupWithChildren",
        "menu",
        "menuItem",
        "sensitive",
        "none",
    ];
    for usage in [
        r#"Rect().accessibilityRole("§")"#,
        r#"Rect().accessibility("a", role: "§")"#,
    ] {
        assert_eq!(labels(usage, false), roles, "{usage}");
    }
    for role in roles {
        assert!(role == "none" || Role::named(role).is_some(), "{role}");
    }
}

#[test]
fn enum_comparison_does_not_override_subsequent_modifier_values() {
    let declarations =
        "enum Tab { all, unread }\nenum Size { small, large }\nstate tab: Tab = .all\n";
    for (usage, expected) in [
        (
            r#"Text("").color(tab == .all ? .ac§cent : .text)"#,
            "accent",
        ),
        (r#"Text("").color(tab != .all ? .accent : .te§xt)"#, "text"),
        (
            r#"VStack { if tab == .all { Text("").font(.ti§) } }"#,
            "title",
        ),
        (r#"VStack { if tab == .un§ { Text("") } }"#, "unread"),
        (r#"Text(tab != .al§l ? "" : "")"#, "all"),
        (
            r#"Text("").color(tab == .un§read ? .accent : .text)"#,
            "unread",
        ),
        (
            "VStack {\n    let size: Size = tab == .un§read ? .small : .large\n}",
            "unread",
        ),
        (
            "VStack {\n    let size: Size = tab == .all ? .sm§all : .large\n}",
            "small",
        ),
    ] {
        assert_eq!(
            labels(&format!("{declarations}{usage}"), true),
            [expected],
            "{usage}"
        );
    }
}

fn utf16_offset(source: &str, location: &Value) -> usize {
    let row = usize::try_from(location.integer("line").unwrap()).unwrap();
    let column = usize::try_from(location.integer("character").unwrap()).unwrap();
    let mut lines = source.split('\n');
    let prior: usize = (&mut lines)
        .take(row)
        .map(|line| line.encode_utf16().count() + 1)
        .sum();
    let line = lines.next().unwrap();
    assert!(column <= line.encode_utf16().count());
    prior + column
}

fn accept(label: &str, marked: &str) -> String {
    let (source, items) = complete(marked, '|', Hints::default());
    let edit = items
        .as_list()
        .unwrap()
        .iter()
        .find(|item| item.string("label") == Some(label))
        .unwrap_or_else(|| panic!("missing {label} in {marked}"))
        .field("textEdit");
    let range = edit.field("range");
    let start = utf16_offset(&source, range.field("start"));
    let end = utf16_offset(&source, range.field("end"));
    assert!(start <= end);
    let mut text = source.encode_utf16().collect::<Vec<_>>();
    text.splice(start..end, edit.string("newText").unwrap().encode_utf16());
    String::from_utf16(&text).unwrap()
}

#[test]
fn accepting_a_handler_keeps_the_block_behind_it() {
    for marked in [
        r#"Text("a").on|Tap { emit("tap") }"#,
        r#"Text("a").onTap| { emit("tap") }"#,
        r#"Text("a").on|Tap(exclusive: true) { emit("tap") }"#,
    ] {
        let source = marked.replace('|', "");
        assert_eq!(accept("onTap", marked), source);
        assert_eq!(
            accept("onDoubleTap", &marked.replace("onTap|", "on|Tap")),
            source.replace("onTap", "onDoubleTap")
        );
    }
    assert_eq!(
        accept("onTap", r#"Text("a").on|Tap"#),
        r#"Text("a").onTap {  }"#
    );
    assert_eq!(
        accept("after", r#"Text("a").onTap { aft| { emit("late") } }"#),
        r#"Text("a").onTap { after(0.3) { emit("late") } }"#
    );
}

#[test]
fn accepting_a_word_already_there_changes_nothing() {
    for (label, marked) in [
        ("Text", r#"Text| { Span("a") }"#),
        ("Button", r#"Butto|n { Text("a") }"#),
        (
            "Card",
            "component Card(title = \"\") { VStack { content } }\nCar|d { Text(\"a\") }",
        ),
        (
            "withAnimation",
            r#"Text("a").onTap { withAnim|ation { emit("tap") } }"#,
        ),
        ("return", "func one(x) { retur|n x }\nText(str(one(1)))"),
        ("state", "state| count = 1\nText(str(count))"),
    ] {
        assert_eq!(accept(label, marked), marked.replace('|', ""), "{marked}");
    }
}

#[test]
fn accepting_a_function_before_an_if_block_adds_arguments() {
    assert_eq!(
        accept(
            "isEmpty",
            "state list = []\nVStack { if isEmp| { Text(\"none\") } }"
        ),
        "state list = []\nVStack { if isEmpty() { Text(\"none\") } }"
    );
}
