#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, Trust, compile};

fn refusal(source: &str) -> Option<String> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).err().map(|error| error.to_string())
}

fn expect(cases: &[(&str, &str)]) {
    for (source, message) in cases {
        assert_eq!(refusal(source).as_deref(), Some(*message), "{source}");
    }
}

fn accept(sources: &[&str]) {
    for source in sources {
        assert_eq!(refusal(source), None, "{source}");
    }
}

#[test]
fn an_unknown_type_names_the_type_to_write() {
    expect(&[
        ("state n: String = \"a\"\nText(n)", "1:7: unknown type String: write string"),
        ("state n: boolean = true\nText(\"a\")", "1:7: unknown type boolean: write bool"),
        ("state n: integer = 1\nText(\"a\")", "1:7: unknown type integer: write int"),
        ("state n: float = 1\nText(\"a\")", "1:7: unknown type float: write double"),
        (
            "state n: array = []\nText(\"a\")",
            "1:7: unknown type array: write the type of one item in brackets, as in [string]",
        ),
        (
            "type Row { id: string }\nstate rows: [Rwo] = []\nText(\"a\")",
            "2:7: unknown type Rwo (did you mean Row?)",
        ),
        ("state n: Ticket = nil\nText(\"a\")", "1:7: unknown type Ticket"),
    ]);
    accept(&["type float { a: int }\nstate n: float? = nil\nText(\"a\")"]);
}

#[test]
fn an_unknown_field_names_the_near_field() {
    let row = "type Row { id: string, title: string }\nstate rows: [Row] = []\n";
    for (page, message) in [
        ("List { for r in rows key r.id { Text(r.titel) } }", "3:40: unknown field titel on Row (did you mean title?)"),
        (
            "Button(\"b\") { rows[0].titel = \"b\" }",
            "3:15: unknown field titel on Row (did you mean title?)",
        ),
        (
            "state r: Row = [\"id\": \"a\", \"titel\": \"b\"]\nText(r.title)",
            "3:7: unknown field titel on Row (did you mean title?)",
        ),
        ("List { for r in rows key r.id { Text(r.price) } }", "3:40: unknown field price on Row"),
    ] {
        assert_eq!(refusal(&format!("{row}{page}")).as_deref(), Some(message), "{page}");
    }
}

#[test]
fn the_length_of_a_list_or_a_text_is_its_count() {
    expect(&[
        ("state xs: [int] = [1, 2]\nText(\"\\(xs.length)\")", "2:12: unknown field length on [int]: write count"),
        ("state xs: [int] = [1, 2]\nif xs.size > 0 { Text(\"a\") }", "2:7: unknown field size on [int]: write count"),
        ("state t: string = \"a\"\nText(\"\\(t.length)\")", "2:11: unknown field length on string: write count"),
        ("state t: string = \"a\"\nif t.empty { Text(\"a\") }", "2:6: unknown field empty on string (did you mean isEmpty?)"),
        ("state n: int = 1\nText(\"\\(n.length)\")", "2:11: unknown field length on int"),
    ]);
    accept(&["type Box { size: int }\nstate b: Box = [\"size\": 1]\nText(\"\\(b.size)\")"]);
}

#[test]
fn an_unknown_enum_case_names_the_near_case() {
    let mode = "enum Mode { compact, regular }\nstate m: Mode = .compact\n";
    for (page, message) in [
        ("if m == Mode.regluar { Text(\"a\") }", "3:14: unknown case regluar on Mode (did you mean regular?)"),
        ("if m == .regluar { Text(\"a\") }", "3:9: unknown case regluar on Mode (did you mean regular?)"),
        ("Button(\"b\") { m = .compat }", "3:15: unknown case compat on Mode (did you mean compact?)"),
        ("if m == .closed { Text(\"a\") }", "3:9: unknown case closed on Mode"),
    ] {
        assert_eq!(refusal(&format!("{mode}{page}")).as_deref(), Some(message), "{page}");
    }
}

#[test]
fn an_unknown_span_modifier_names_the_near_modifier() {
    expect(&[
        ("Text { Span(\"a\").bodl() }", "1:18: Span has no modifier .bodl (did you mean .bold?)"),
        ("Text { Span(\"a\").underlined() }", "1:18: Span has no modifier .underlined (did you mean .underline?)"),
        ("Text { Span(\"a\").foregroundColor(.red) }", "1:18: Span has no modifier .foregroundColor (did you mean .color?)"),
        ("Text { Span(\"a\").padding(2) }", "1:18: Span has no modifier .padding"),
    ]);
    accept(&["Text { Span(\"a\").bold().underline().color(.red) }"]);
}

#[test]
fn an_unknown_action_names_the_near_action_function() {
    let page = "state n = 0\nfunc increase(by) { n += by }\n";
    for (action, message) in [
        ("incraese(2)", "3:15: unknown function incraese (did you mean increase?)"),
        ("emmit(\"x\")", "3:15: unknown function emmit (did you mean emit?)"),
        ("refresh()", "3:15: unknown function refresh"),
    ] {
        let source = format!("{page}Button(\"b\") {{ {action} }}");
        assert_eq!(refusal(&source).as_deref(), Some(message), "{action}");
    }
    accept(&["state n = 0\nfunc increase(by) { n += by }\nButton(\"b\") { increase(2) }"]);
}

#[test]
fn an_assignment_sign_that_loom_has_not_names_the_assignment_to_write() {
    for (action, message) in [
        ("n /= 2", "2:17: there is no /=: write n = n / 2"),
        ("n %= 2", "2:17: there is no %=: write n = n % 2"),
        ("n ??= 2", "2:17: there is no ??=: write n = n ?? 2"),
        ("n =+ 1", "2:18: write += instead of =+"),
        ("n =* 2", "2:18: write *= instead of =*"),
        ("let x =+ 1", "2:22: expected an expression"),
    ] {
        let source = format!("state n = 1\nButton(\"b\") {{ {action} }}");
        assert_eq!(refusal(&source).as_deref(), Some(message), "{action}");
    }
    let row = "type Row { total: int }\nstate rows: [Row] = []\nstate sum = 1\n";
    for (action, message) in [
        ("sum /= rows.count", "there is no /=: write sum = sum / rows.count"),
        ("sum %= sum + 1", "there is no %=: write sum = sum % (...)"),
        ("rows[0].total /= 2", "there is no /=: write rows[0].total = rows[0].total / 2"),
        ("rows[0].total =+ 2", "write += instead of =+"),
        ("let x: int =+ 1", "expected an expression"),
    ] {
        let found = refusal(&format!("{row}Button(\"b\") {{ {action} }}")).unwrap();
        assert_eq!(found.split_once(": ").unwrap().1, message, "{action}");
    }
    accept(&["state n = 1\nButton(\"b\") { n =-1 }", "state n = 1\nButton(\"b\") { n = n / 2 }"]);
}

#[test]
fn an_unknown_list_change_names_the_change_to_write() {
    let takes = "xs takes = value, += value, -= value, *= value, .toggle(), .append(value) or .remove(at: index)";
    for (method, end) in [
        ("push", " (did you mean .append?)"),
        ("apend", " (did you mean .append?)"),
        ("removeAt", " (did you mean .remove?)"),
        ("toggel", " (did you mean .toggle?)"),
        ("removeAll", "; to empty a list write xs = []"),
        ("sort", ""),
    ] {
        let found = refusal(&format!("state xs = [1]\nButton(\"b\") {{ xs.{method}(0) }}")).unwrap();
        let (_, message) = found.split_once(" unknown ").unwrap();
        assert_eq!(message, format!("mutation .{method}(): {takes}{end}"));
    }
    let rows = "type Row { tags: [string] }\nstate rows: [Row] = []\n";
    let found = refusal(&format!("{rows}Button(\"b\") {{ rows[0].tags.clear() }}")).unwrap();
    assert!(found.ends_with("; to empty a list write rows[0].tags = []"), "{found}");
}

#[test]
fn a_comma_between_the_views_of_a_block_is_named() {
    let message = "a block takes no comma between its lines: remove this comma";
    for (source, place) in [
        ("VStack { Text(\"a\"), Text(\"b\") }", "1:19"),
        ("VStack {\n    Text(\"a\").bold(),\n    Text(\"b\")\n}", "2:21"),
        ("state n = 1\nButton(\"b\") { n = 2, n = 3 }", "2:20"),
    ] {
        assert_eq!(refusal(source), Some(format!("{place}: {message}")), "{source}");
    }
    expect(&[
        ("enum Mode { a,, b }\nText(\"a\")", "1:15: expected identifier"),
        ("VStack { Text(\"a\")., Text(\"b\") }", "1:19: expected identifier"),
    ]);
    accept(&["VStack { Text(\"a\") Text(\"b\") }", "enum Mode { a, b }\nText(\"a\")"]);
}

#[test]
fn a_list_type_of_another_language_names_the_loom_type() {
    expect(&[
        (
            "state n: string[] = []\nText(\"a\")",
            "1:16: a list type has its brackets outside: write [string] instead of string[]",
        ),
        ("state n: Array<string> = []\nText(\"a\")", "1:15: write [string] instead of Array<string>"),
        (
            "state n: Map<string, int> = [:]\nText(\"a\")",
            "1:13: write [string: int] instead of Map<string, int>",
        ),
        ("type Row { tag: Optional<string> }\nText(\"a\")", "1:25: write string? instead of Optional<string>"),
        (
            "component Card(tags: string[]) { Text(\"a\") }\nCard(tags: [])",
            "1:28: a list type has its brackets outside: write [string] instead of string[]",
        ),
    ]);
    for (written, message) in [
        ("int[]", "a list type has its brackets outside: write [int] instead of int[]"),
        ("Row[]?", "a list type has its brackets outside: write [Row]? instead of Row[]?"),
        ("String[][]", "a list type has its brackets outside: write [[string]] instead of String[][]"),
        ("[int][]", "a list type has its brackets outside: write [[int]] instead of [int][]"),
        ("Array<Row>", "write [Row] instead of Array<Row>"),
        ("Array<Array<Int>>", "write [[int]] instead of Array<Array<Int>>"),
        ("Map<string, Row[]>", "write [string: [Row]] instead of Map<string, Row[]>"),
        ("Optional<Row>", "write Row? instead of Optional<Row>"),
    ] {
        let source = format!("type Row {{ id: string }}\nstate n: {written} = nil\nText(\"a\")");
        let found = refusal(&source).unwrap();
        assert_eq!(found.split_once(": ").unwrap().1, message, "{written}");
    }
    accept(&["state n: [string] = []\nText(\"a\")", "state n: [string: int] = [:]\nText(\"a\")"]);
}
