#![forbid(unsafe_code)]

use loom_compiler::{Compiled, CompileError, Instr, ModuleSource, Options, Trust, compile, libraries::Libraries};

struct Generator { state: u64, uses_match: bool }
impl Generator {
    fn next(&mut self, bound: u64) -> usize {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.state >> 33) % bound) as usize
    }
    fn expression(&mut self, depth: usize) -> String {
        if depth == 0 { return ["count", "2", "name", "flag", "\"text\"", "item.width", "item", "7.5"][self.next(8)].into(); }
        let a = self.expression(depth - 1);
        let b = self.expression(depth - 1);
        let c = self.expression(depth - 1);
        match self.next(if self.uses_match {13} else {12}) {
            0 => format!("({a} ? {b} : {c})"),
            1 => format!("({a} && {b})"),
            2 => format!("({a} ?? {b})"),
            3 => format!("({a} + {b})"),
            4 => format!("[{a}, {b}][1]"),
            5 => format!(r#"["left": {a}, "right": {b}].right"#),
            6 => format!("twice({a})"),
            7 => format!("pick({a}, {b})"),
            8 => format!("count(filter([{a}, {b}], x => x == {c} || flag))"),
            9 => format!(r#""\({a}) and \({b})""#),
            10 => format!("wrap({a})"),
            11 => format!("[{a}, {b}].count"),
            _ => format!("match(step, Step.busy, x => [x, {a}], {b})"),
        }
    }
}
const HEADER: &str = r#"state count = 3
state name = "Ada"
state flag = false
state item = ["width": 12, "title": "One"]
func twice(x) = x == nil ? 0 : [x, x]
func pick(a, b) = flag ? a : (b ?? count)
func wrap(x) = [x]

"#;
const STEP: &str = r#"enum Step { idle, busy(string) }
state step: Step = Step.busy("now")

"#;
const BODY: &str = r#"VStack(spacing: #a) {
    Text(str(#a)).opacity(flag ? #b : #a).padding(#a)
    Text("\(#b), \(#a)").width((#a ?? 1) + (#b ?? 2))
    for row in [1, 2] { Text(str([row, #a, #b])).height(row == 1 && #a) }
    inline for part in [1, 2] { Text(str([part, #a])).hidden(#b == nil) }
    Text(str(wrap(#a)))
    if #a { Text(str(twice(#a))) } else { Text(str(#b)) }
    Button("Add") { count = #a; name = str(#b) }
}"#;

fn document(a: &str, b: &str, distinct: bool) -> String {
    let (mut params, mut args, mut body) = (Vec::new(), Vec::new(), String::new());
    for (index, piece) in BODY.split('#').enumerate() {
        if index == 0 { body.push_str(piece); continue; }
        let use_param = &piece[..1];
        let name = if distinct { format!("{use_param}{index}") } else { use_param.into() };
        if !params.contains(&name) {
            params.push(name.clone());
            args.push(format!("{name}: {}", if use_param == "a" { a } else { b }));
        }
        body.push_str(&name); body.push_str(&piece[1..]);
    }
    format!("{HEADER}component Card({}) {{\n{body}\n}}\nCard({})", params.join(", "), args.join(", "))
}

fn coded(source: &str) -> Result<Compiled, CompileError> {
    compile(source, &Options { trust: Trust::App, prelude: None, libraries: &Libraries::standard(), resolver: None, source_id: None, lints: false, pixels: false })
}

#[test]
fn shared_parameters_match_distinct_parameters() {
    let mut generator = Generator { state: 41, uses_match: false };
    let mut compared = 0;
    for round in 0..300 {
        generator.uses_match = round % 2 == 1;
        let types = if generator.uses_match { STEP } else { "" };
        let depth = 1 + generator.next(3);
        let a = generator.expression(depth);
        let depth = 1 + generator.next(2);
        let b = generator.expression(depth);
        let expected = coded(&format!("{types}{}", document(&a, &b, true))).ok().map(|d| d.document.encoded().unwrap());
        let shared = coded(&format!("{types}{}", document(&a, &b, false))).ok().map(|d| d.document.encoded().unwrap());
        assert_eq!(shared, expected, "{a}, {b}");
        if expected.is_some() { compared += 1; }
    }
    assert!(compared > 250, "{compared}");
    println!("{compared} successful paired compiles, {} paired refusals", 300 - compared);
}

#[test]
fn fields_read_nearest_declaration() {
    let screen = |parameter: &str, row: &str, local: &str, inner: &str| format!(r#"{HEADER}component Label({inner}) {{ Text({inner}.title).opacity({inner}.width ?? item.width) }}
component Card({parameter}, other) {{
    Text({parameter}.title).width({parameter}.width).height(other.width)
    for {row} in [["title": name, "width": count]] {{ Text({row}.title).width({row}.width + other.width) }}
    VStack {{
        let {local} = ["title": name, "width": count * 2]
        Text({local}.title).width({local}.width)
        Label({inner}: {local})
        Label({inner}: other)
    }}
    Label({inner}: {parameter})
}}
Card({parameter}: ["title": "Two", "width": count], other: item)
Card({parameter}: item, other: ["width": 4])"#);
    let shared = coded(&screen("entry", "entry", "entry", "entry")).unwrap().document;
    let apart = coded(&screen("first", "second", "third", "fourth")).unwrap().document;
    assert_eq!(shared.encoded().unwrap(), apart.encoded().unwrap());
    assert!(shared.exprs.iter().any(|e| e.code == [Instr::Slot(3), Instr::Field("title".into())]));
}

#[test]
fn libraries_checked_in_every_module() {
    let libraries = Libraries::standard();
    let resolve = |name: &str, _: Option<&str>| Ok(ModuleSource { id: name.into(), text: if name == "./shapes.loom" { "import format\nfunc side(x) = format.bytes(x)".into() } else { String::new() } });
    let options = Options { trust: Trust::App, prelude: None, libraries: &libraries, resolver: Some(&resolve), source_id: None, lints: false, pixels: false };
    assert!(compile("import format\nimport shapes from \"./shapes.loom\"\nstate size = 4\nText(format.bytes(size) + format.bytes(size * 2) + shapes.side(size))", &options).is_ok());
    let bad = compile("import shapes from \"./shapes.loom\"\nstate size = 4\nText(shapes.side(size) + format.bytes(size))", &options).err().unwrap();
    assert!(bad.to_string().contains("import format"), "{bad}");
}
