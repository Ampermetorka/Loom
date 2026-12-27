#![forbid(unsafe_code)]

use std::fmt::Write;

use loom_compiler::{Options, Prelude, Trust, compile, libraries::Libraries};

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
