#![forbid(unsafe_code)]

use std::fmt::Write;

use loom_compiler::{
    ModuleSource, Options, Prelude, Resolver, ThemeVocabulary, Trust, compile, compile_with_source_map, compile_with_theme,
    libraries::{Libraries, Library},
};

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.0 >> 33) as usize % limit
    }
}

fn build(libraries: &Libraries, prelude: &Prelude, source: &str, trust: Trust, pixels: bool) -> String {
    let options =
        Options { trust, prelude: Some(prelude), libraries, resolver: None, source_id: None, lints: true, pixels };
    match compile(source, &options) {
        Ok(built) => format!("{:?} {:?}", built.document.encoded(), built.warnings),
        Err(error) => format!("{error:?}"),
    }
}

fn family(random: &mut Random, name: &str) -> String {
    let mut text = if name.is_empty() { String::new() } else { format!("//@family {name}\n") };
    for _ in 0..1 + random.below(9) {
        let (n, m, value) = (random.below(8), random.below(8), random.below(100));
        _ = match random.below(12) {
            0 | 1 => writeln!(text, "let value{n} = {value}"),
            2 => writeln!(text, "let list{n} = [{value}, -{m}, \"v\"]"),
            3 => writeln!(text, "let record{n} = [a: {value}, b: [c: {m}], a: 1]"),
            4 => writeln!(text, "let sum{n} = value{m} + {value}"),
            5 | 6 => writeln!(text, "component Part{n}(text = \"{value}\") {{ Text(text + str(value{m})) }}"),
            7 => writeln!(text, "component Typed{n}(item: Kind{m}) {{ Text(str(item)) }}"),
            8 => writeln!(text, "type Kind{n} {{ name: string, size: int }}"),
            9 => writeln!(text, "enum Kind{n} {{ a, b }}"),
            10 => writeln!(text, "func pick{n}(x) = x * value{m} + {value}"),
            _ => writeln!(text, "component Row{n}() {{ VStack {{ Part{m}() Text(str(record{m}.a)) }} }}"),
        };
    }
    text
}

fn page(random: &mut Random) -> String {
    let mut text = String::new();
    if random.below(6) == 0 {
        _ = writeln!(text, "component Part{}(text) {{ Text(text) }}", random.below(8));
    }
    if random.below(6) == 0 {
        _ = writeln!(text, "let value{} = 5", random.below(8));
    }
    text += "VStack {\n";
    for _ in 0..random.below(5) {
        let n = random.below(9);
        _ = match random.below(8) {
            0 | 1 => writeln!(text, "Part{n}()"),
            2 => writeln!(text, "Row{n}()"),
            3 => writeln!(text, "Typed{n}(item: [name: \"a\", size: {n}])"),
            4 => writeln!(text, "Text(str(pick{n}({n})))"),
            5 => writeln!(text, "Text(str(@prelude.value{n}))"),
            6 => writeln!(text, "Text(str(@prelude.record{n}.a))"),
            _ => writeln!(text, "Text(str(value{n}))"),
        };
    }
    text += "}\n";
    if random.below(5) == 0 {
        text.truncate(random.below(text.len()));
    }
    text
}

#[test]
fn a_used_prelude_answers_like_a_fresh_one() {
    let libraries = Libraries::standard();
    let mut random = Random(9);
    let (mut good, mut bad) = (0, 0);
    for _ in 0..150 {
        let mut text = family(&mut random, "");
        for index in 0..random.below(7) {
            text += &family(&mut random, &format!("family{index}"));
        }
        let Ok(used) = Prelude::parse(&text) else { continue };
        for _ in 0..12 {
            let source = page(&mut random);
            let trust = [Trust::App, Trust::User, Trust::Untrusted][random.below(3)];
            let pixels = random.below(4) == 0;
            let answer = build(&libraries, &used, &source, trust, pixels);
            let fresh = build(&libraries, &Prelude::parse(&text).unwrap(), &source, trust, pixels);
            assert_eq!(answer, fresh, "{text}\n{source}");
            if answer.starts_with("Ok") { good += 1 } else { bad += 1 }
        }
    }
    assert!(good > 100 && bad > 100, "{good} {bad}");
}

#[test]
fn the_last_family_gives_its_names() {
    let prelude = Prelude::parse(
        "let size = 1\ncomponent Tag() { Text(\"core\") }\n\
         //@family first\nlet size = 2\ncomponent Tag() { Text(\"first\") }\ncomponent First() { Text(str(size)) }\n\
         //@family second\nlet size = 3\nlet half = size / 2\ncomponent Second() { VStack { Tag() Text(str(half)) } }\n",
    )
    .unwrap();
    let plain = Prelude::parse("").unwrap();
    let libraries = Libraries::standard();
    let pages = [
        ("First()", "Text(\"3\")"),
        ("Text(str(@prelude.size))", "Text(\"3\")"),
        ("Second()", "VStack { Text(\"first\") Text(\"1.5\") }"),
        ("let size = 7\nVStack { First() Text(str(size)) }", "let size = 7\nVStack { Text(\"3\") Text(str(size)) }"),
        ("Tag()", "Text(\"first\")"),
        ("component Tag() { Text(\"own\") }\nSecond()", "VStack { Text(\"own\") Text(\"1.5\") }"),
    ];
    for (source, expected) in pages.iter().chain(&pages) {
        let answer = build(&libraries, &prelude, source, Trust::App, false);
        assert!(answer.starts_with("Ok"), "{source}: {answer}");
        assert_eq!(answer, build(&libraries, &plain, expected, Trust::App, false), "{source}");
    }
}

const CORE: &str = r#"
let pageInset = 20
let doubleInset = pageInset * 2
let depth = -3
let palette = ["ink": "accent", "steps": [1, 2, -4], "nested": ["on": true]]
let tones = ["accent", "text", "secondary"]
let shout = upper("go")
let doubled = map([1, 2, 3], x => x * pageInset)
type Pill { title: string, tint: string? }
enum Side { leading, trailing }
func inset(n: int) -> int = n + pageInset
func ink() = palette.ink
component Inset() { VStack(spacing: 0) { content }.padding(h: pageInset) }
component PillView(pill: Pill, side: Side = .leading) { Text(pill.title).color(palette.ink).padding(inset(1)) }
//@family chat
let bubbleInset = 7
let bubbleStyle = ["radius": 12, "gap": pageInset]
component Bubble(text) { Text(text).padding(bubbleInset).cornerRadius(bubbleStyle.radius) }
//@family stars
let pageInset = 9
let shout = "calm"
component Stars(count: int) { Text("\(count) \(shout)").padding(pageInset) }
"#;

#[derive(Clone, Copy, Default)]
struct Work {
    source: &'static str,
    module: Option<&'static str>,
    colors: &'static [&'static str],
    probe: bool,
    untrusted: bool,
}

impl Work {
    fn built(self, prelude: &Prelude) -> Result<String, String> {
        let find: Resolver<'_> = &|path, _| {
            let text = self.module.ok_or("missing module")?;
            Ok(ModuleSource { id: path.into(), text: text.into() })
        };
        let mut libraries = Libraries::standard();
        if self.probe {
            let probe = br#"{"name":"probe","summary":"","functions":[{"name":"probe.level","parameters":[],"optional":0,"kind":"pure","access":"app","returnType":"int","summary":""}]}"#;
            libraries.declare(Library::from_manifest(probe).unwrap());
        }
        let trust = if self.untrusted { Trust::Untrusted } else { Trust::App };
        let resolver = self.module.map(|_| find);
        let options = Options { trust, prelude: Some(prelude), libraries: &libraries, resolver, source_id: None, lints: true, pixels: false };
        let shown = |error| format!("{error:?}");
        if self.colors.is_empty() {
            let (built, map) = compile_with_source_map(self.source, &options, None, false).map_err(shown)?;
            return Ok(format!("{:?} {:?} {:?} {map:?}", built.document.encoded(), built.symbols, built.warnings));
        }
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let theme = ThemeVocabulary { colors: names(self.colors), fonts: names(&["body"]) };
        let built = compile_with_theme(self.source, &options, &theme, false).map_err(shown)?;
        Ok(format!("{:?} {:?}", built.document.encoded(), built.warnings))
    }
}

#[test]
fn a_document_leaves_the_prelude_of_the_next_one_as_it_was() {
    let sources = [
        r#"Inset { Text("\(pageInset) \(doubleInset) \(depth) \(shout)") }"#,
        r#"VStack { for tone, i in tones { Text(tone).id("\(i)").padding(palette.steps[i]) } }"#,
        "let pageInset = 5\nInset { Text(\"\\(pageInset) \\(inset(2))\") }",
        "let palette = [\"ink\": \"text\"]\nPillView(pill: [\"title\": palette.ink])",
        "state tones = [\"a\"]\nVStack { for tone in tones { Text(tone) } }.onTap { tones.append(\"b\") }",
        "component Label(palette) { Text(palette) }\nLabel(palette: \"x\")",
        "type Pill { title: string, count: int }\nPillView(pill: [\"title\": \"a\", \"count\": 2])",
        "type Pill { title: Missing }\nText(\"a\")",
        "component Inset(pill: Pill) { Text(pill.title).padding(pageInset) }\nInset(pill: [\"title\": \"own\"])",
        "component Inset(pill: Missing) { Text(\"a\") }\nText(\"a\")",
        "enum Side { up, down }\nstate side: Side = .up\nText(side == .up ? \"u\" : \"d\")",
        r#"PillView(pill: ["title": 4])"#,
        "Text(pageInset",
        r#"Text("\(unknownName)")"#,
        "func inset(n) = n\nText(\"\\(inset(1))\")",
        "func twice(n) = inset(n) * 2 + palette.steps[1]\nText(\"\\(twice(4)) \\(ink())\")",
        r#"Bubble(text: "\(bubbleStyle.gap)")"#,
        r#"VStack { Bubble(text: "a"); Stars(count: 3); Text("\(pageInset) \(doubleInset) \(join(doubled, ","))") }"#,
        "Stars(count: 3)",
        "import probe\nText(\"\\(probe.level()) \\(pageInset)\")",
    ];
    let mut works: Vec<_> = sources.map(|source| Work { source, ..Work::default() }).into();
    let probe = works[sources.len() - 1];
    let summed = "import parts from \"./parts.loom\"\nText(\"\\(parts.sum()) \\(pageInset)\")";
    let own = "let pageInset = 2\nlet palette = [\"ink\": \"m\"]\nfunc sum() = \"\\(pageInset) \\(palette.ink)\"";
    let colored = r#"PillView(pill: ["title": "a"]).background("nope")"#;
    works.extend([
        Work { probe: true, ..probe },
        Work { source: summed, module: Some("func sum() = pageInset + doubleInset"), ..Work::default() },
        Work { source: summed, module: Some(own), ..Work::default() },
        Work {
            source: "import parts from \"./parts.loom\"\nparts.Row(side: .leading)",
            module: Some("component Row(side: Side) { Stars(count: 1).opacity(side == .leading ? 1 : 0) }"),
            ..Work::default()
        },
        Work { source: colored, colors: &["accent", "text"], ..Work::default() },
        Work { source: colored, colors: &["nope"], ..Work::default() },
        Work { source: r#"VStack { for i in doubled { Text("\(i)") } }"#, untrusted: true, ..Work::default() },
    ]);
    let expected: Vec<_> = works.iter().map(|work| work.built(&Prelude::parse(CORE).unwrap())).collect();
    assert_eq!(expected.iter().filter(|answer| answer.is_ok()).count(), 20);
    let shared = Prelude::parse(CORE).unwrap();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..600 {
        let index = random.below(works.len());
        assert_eq!(works[index].built(&shared), expected[index], "{}", works[index].source);
    }
}

#[test]
fn a_kept_module_is_still_asked_for_checked_and_linked_again() {
    let libraries = Libraries::standard();
    let shared = Prelude::parse("").unwrap();
    let built = |prelude: &Prelude, leaf: &str, caption: &str, refused: bool| {
        let asked = std::cell::RefCell::new(Vec::new());
        let find: Resolver<'_> = &|path, importer| {
            asked.borrow_mut().push(format!("{}:{path}", importer.unwrap_or("unknown")));
            if path == "./ui.loom" {
                let text = format!("import local from \"./{leaf}.loom\"\ncomponent Badge() {{ Text(local.caption()).id(\"output\") }}");
                return Ok(ModuleSource { id: "ui".into(), text });
            }
            if refused {
                return Err("module validation denied this request".into());
            }
            Ok(ModuleSource { id: leaf.into(), text: format!("func caption() = \"{caption}\"") })
        };
        let options = Options {
            trust: Trust::App,
            prelude: Some(prelude),
            libraries: &libraries,
            resolver: Some(find),
            source_id: Some("screen"),
            lints: false,
            pixels: false,
        };
        let answer = compile_with_source_map("import ui from \"./ui.loom\"\nui.Badge()", &options, None, false);
        assert_eq!(asked.into_inner(), ["screen:./ui.loom".to_owned(), format!("ui:./{leaf}.loom")]);
        match answer {
            Ok((built, map)) => {
                assert!(!map.is_empty());
                let bytes = built.document.encoded().unwrap();
                assert!(bytes.windows(caption.len()).any(|part| part == caption.as_bytes()), "{caption}");
                Ok((bytes, map))
            }
            Err(error) => Err(format!("{error:?}")),
        }
    };
    for (leaf, caption, refused) in [
        ("caption", "Opening", false),
        ("caption", "Opening", false),
        ("caption", "Changed", false),
        ("caption", "Café/Cafe\u{301}", false),
        ("caption", "Cafe\u{301}/Café", false),
        ("other", "Changed", false),
        ("other", "Changed", true),
        ("other", "Changed", false),
    ] {
        let answer = built(&shared, leaf, caption, refused);
        assert_eq!(answer, built(&Prelude::parse("").unwrap(), leaf, caption, refused));
        assert_eq!(answer.is_err_and(|error| error.contains("module validation denied this request")), refused);
    }
}
