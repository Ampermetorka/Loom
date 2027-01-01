#![forbid(unsafe_code)]
use loom_compiler::formatter::format;

#[test]
fn a_card_indents_the_modifier_and_collapses_extra_blank_lines() {
    let source = "Screen {\nCard {\n  Text(\"a\")\n.padding(4)\n}\n\n\n}\n";
    let expected = "Screen {\n    Card {\n        Text(\"a\")\n            .padding(4)\n    }\n\n}\n";
    assert_eq!(format(source, "    ", 0).0, expected);
}

#[test]
fn a_quoted_brace_keeps_the_nested_stack_indented_on_both_passes() {
    let source = "Screen {\nCard {\n  Text(\"a\")\n.padding(4)\n      HStack(spacing: 2) {\nText(\"}\")\n}\n}\n\n\n}\n";
    let expected = "Screen {\n    Card {\n        Text(\"a\")\n            .padding(4)\n        HStack(spacing: 2) {\n            Text(\"}\")\n        }\n    }\n\n}\n";
    assert_eq!(format(source, "    ", 0).0, expected);
    assert_eq!(format(expected, "    ", 0).0, expected);
}

#[test]
fn a_tab_indents_the_stack_contents() {
    assert_eq!(format("VStack {\nText(1)\n}", "\t", 0).0, "VStack {\n\tText(1)\n}");
}

#[test]
fn spread_lines_keep_the_indent_of_their_brackets() {
    let source = r##"action add(item) {
items = [
...items,
item
]
}"##;
    let expected = r##"action add(item) {
    items = [
        ...items,
        item
    ]
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn brackets_opened_on_one_line_indent_once() {
    let source = r##"func rows() = groups([
[1, 2],
filter([
3
], item => item != nil)
], {
gap: 4
})"##;
    let expected = r##"func rows() = groups([
    [1, 2],
    filter([
        3
    ], item => item != nil)
], {
    gap: 4
})"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn blocks_are_indented_from_the_line_that_opens_them() {
    let source = r##"VStack {
Text("Save")
.color(isDone ?
.green :
.red)
.onTap {
count += 1
emit("save", count)
// the host answers later
}
// as wide as the title
.padding(4)
Physics(fields: [
.gravity(center: [200, 75]),
.wind(center: [65, 100])
])
Row(title: "One",
value: user
?.name) {
Text("Two")
}
join(["a", "b"], [
"c"
])
}"##;
    let expected = r##"VStack {
    Text("Save")
        .color(isDone ?
            .green :
            .red)
        .onTap {
            count += 1
            emit("save", count)
            // the host answers later
        }
        // as wide as the title
        .padding(4)
    Physics(fields: [
        .gravity(center: [200, 75]),
        .wind(center: [65, 100])
    ])
    Row(title: "One",
        value: user
            ?.name) {
        Text("Two")
    }
    join(["a", "b"], [
        "c"
    ])
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn wrapped_expressions_are_indented_once() {
    let source = r##"func width(kind) =
kind == "wide" ? 320
: kind == "narrow" ? 160
: 240
on add(item) {
if isReady &&
item.price > 0 {
items = items
+ [item]
}
total +=
price({
...item,
count: 1
})
}
VStack {
let isReady = count(items) > 1 &&
// set by the host
isLoaded &&
!isBusy
let names = map(items, item =>
item.name)
Text(isReady
? "ready"
: "loading")
}"##;
    let expected = r##"func width(kind) =
    kind == "wide" ? 320
    : kind == "narrow" ? 160
    : 240
on add(item) {
    if isReady &&
        item.price > 0 {
        items = items
            + [item]
    }
    total +=
        price({
            ...item,
            count: 1
        })
}
VStack {
    let isReady = count(items) > 1 &&
        // set by the host
        isLoaded &&
        !isBusy
    let names = map(items, item =>
        item.name)
    Text(isReady
        ? "ready"
        : "loading")
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn block_comments_move_as_a_whole() {
    let source = r##"VStack {
  /*
  HStack {
      Text("old")
          .bold()


      Text("older")
  }
  */
  Text("new") /* first
                 second */
  Text("newest") /*
Text("outdented")
      */
}"##;
    let expected = r##"VStack {
    /*
    HStack {
        Text("old")
            .bold()


        Text("older")
    }
    */
    Text("new") /* first
                   second */
    Text("newest") /*
Text("outdented")
      */
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn formatting_preserves_ordinary_multiline_string_values() {
    let source = r##"VStack {
 Text("Control"); Text("Plain
  Café 👩🏽‍💻


 same indent")
 Text("Count: \(1 + 2)
   same café")
}"##;
    let expected = r##"VStack {
    Text("Control"); Text("Plain
  Café 👩🏽‍💻


 same indent")
    Text("Count: \(1 + 2)
   same café")
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn indentation_preserves_repeated_multiline_strings_and_source_positions() {
    let source = r##"VStack {
 Text("""
  Café 👩🏽‍💻 (unchanged)
    café [indent]
  """)

 Text("""
 second verbatim
""")
  // bracket in a comment [
 Text("Value \(3 + 2)")
}"##;
    let expected = r##"VStack {
    Text("""
  Café 👩🏽‍💻 (unchanged)
    café [indent]
  """)

    Text("""
 second verbatim
""")
    // bracket in a comment [
    Text("Value \(3 + 2)")
}"##;
    for ending in ["\n", "\r\n"] {
        let source = source.replace('\n', ending);
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source, "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}

#[test]
fn recovery_preserves_multiline_strings_after_invalid_characters() {
    let lines = [
        r#"VStack {"#,
        r#"Text("Café") #"#,
        r#"Text(""""#,
        "      <svg>",
        "",
        "",
        "    {  ",
        r#"""")"#,
        r#"Text("first"#,
        r#"      second")"#,
        "Spacer()",
        "}",
    ];
    let expected = [
        "VStack {",
        r#"    Text("Café") #"#,
        r#"    Text(""""#,
        "      <svg>",
        "",
        "",
        "    {  ",
        r#"""")"#,
        r#"    Text("first"#,
        r#"      second")"#,
        "    Spacer()",
        "}",
    ];
    for ending in ["\n", "\r\n"] {
        let text = expected.join(ending);
        assert_eq!(format(&lines.join(ending), "    ", 1).0, text);
        assert_eq!(format(&text, "    ", 1).0, text);
    }
}

#[test]
fn truncated_last_raw_string_recovers_by_line() {
    let source =
        "VStack {\n Text(\"\"\"\n  Café 👩🏽‍💻 (unchanged)\n    café [indent]\n  \"\"\")\n\n Text(\"\"\"\n second verbatim";
    let expected = "VStack {\n    Text(\"\"\"\n  Café 👩🏽‍💻 (unchanged)\n    café [indent]\n  \"\"\")\n\n    Text(\"\"\"\n        second verbatim";
    for ending in ["\n", "\r\n"] {
        let expected = expected.replace('\n', ending);
        assert_eq!(format(&source.replace('\n', ending), "    ", 1).0, expected);
        assert_eq!(format(&expected, "    ", 1).0, expected);
    }
}
