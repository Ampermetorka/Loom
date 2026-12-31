use crate::page::*;
use loom_compiler::{
    CompileError, Options, PropKey, PropValue, Record, SyntaxScan, TokenKind, Trust, Value,
    fixture::{self, expression},
    libraries::Libraries,
    syntax::Expr,
};

#[test]
fn numbers_keep_their_values_and_places_behind_a_long_comment() {
    let input = "0, 007, 999999999999999, 1000000000000000, 9007199254740993, 1_024, 12.5, 05%, 7%3";
    let expected = list([
        Value::Int(0),
        Value::Int(7),
        Value::Int(999_999_999_999_999),
        Value::Int(1_000_000_000_000_000),
        Value::Int(9_007_199_254_740_993),
        Value::Int(1024),
        Value::Double(12.5),
        "05%".into(),
        Value::Int(1),
    ]);
    for prefix in ["".into(), format!("/*🦆*/{}", " ".repeat(600)), format!("/*{}*/", "🦆".repeat(130))] {
        let source = format!("{prefix}state numbers = [{input}]\nText(42)");
        assert_eq!(Page::new(&source).value("numbers"), expected);
        let units: Vec<u16> = source.encode_utf16().collect();
        let tokens = SyntaxScan::new(&source, false).tokens;
        let numbers: Vec<_> = tokens
            .iter()
            .filter(|token| matches!(token.kind, TokenKind::Number(..)))
            .map(|token| String::from_utf16(&units[token.loc.offset as usize..token.end as usize]).unwrap())
            .collect();
        assert_eq!(numbers, ["0", "007", "999999999999999", "1000000000000000", "9007199254740993", "1_024", "12.5", "7", "3", "42"]);
        let error = built(&format!("{prefix}Text(123٤)"), None, &[]).err().unwrap();
        assert_eq!((error.message.as_str(), error.column as usize), ("bad number 123٤", prefix.chars().count() + 6));
    }
}

fn expression(source: &str) -> Expr {
    let mut blocks = fixture::parse(&format!("test \"t\" {{ expect({source}) }}"), "test").unwrap();
    blocks.remove(0).steps.remove(0).arguments.remove(0).1
}

struct Slots(Vec<(&'static str, Value)>);

impl expression::Resolver for Slots {
    fn resolve(&self, name: &str, arguments: &[Value]) -> Result<Value, String> {
        assert_eq!((name, arguments.len()), ("state", 1));
        let found = self.0.iter().find(|(slot, _)| arguments[0] == Value::from(*slot));
        Ok(found.map(|(_, value)| value.clone()).unwrap_or_default())
    }
}

fn evaluated(source: &str, slots: Vec<(&'static str, Value)>) -> Result<Value, String> {
    expression::evaluate(&expression(source), &Slots(slots), expression::compute)
}

#[test]
fn a_failed_expectation_shows_both_sides() {
    assert_eq!(expression::source(&expression("[...meta]")), "mergeRecord(meta)");
    let failure = |source: &str, slot, value| expression::failure(&expression(source), &Slots(vec![(slot, value)]), expression::compute).unwrap();
    let meta = record([("b", 2.into()), ("a", 1.into())]);
    assert_eq!(failure("meta == [\"a\": 1]", "meta", meta), "meta == [\"a\": 1]: meta is [a: 1, b: 2] and [\"a\": 1] is [a: 1]");
    assert_eq!(failure("filters == [:]", "filters", Value::list(vec![])), "filters == [:]: filters is [] and [:] is [:]");
}

#[test]
fn logical_operators_of_a_test_return_their_operands_like_a_document() {
    for (source, expected) in [
        ("nick || name", Value::from("Ada")),
        ("name || nick", "Ada".into()),
        ("nick || retries", 0.into()),
        ("nick && name", "".into()),
        ("retries && name", 0.into()),
        ("name && nick", "".into()),
        ("name && retries || 3", 3.into()),
    ] {
        let slots = vec![("nick", "".into()), ("name", "Ada".into()), ("retries", 0.into())];
        assert_eq!(evaluated(source, slots).unwrap(), expected, "{source}");
        let mut page = Page::new(&format!(
            "state nick = \"\"\nstate name = \"Ada\"\nstate retries = 0\nstate result = nil\non evaluate() {{ result = {source} }}\nText(\"\")"
        ));
        page.handle("evaluate", &[]);
        assert_eq!(page.value("result"), expected, "{source}");
    }
}

#[test]
fn a_test_refuses_count_and_first_with_a_field_name() {
    let item = |id: i64, done| record([("id", Value::Int(id)), ("done", Value::Bool(done))]);
    let evaluate = |source| evaluated(source, vec![("items", list([item(1, false), item(2, true), item(3, true)]))]);
    for source in ["count(items, \"done\")", "first(items, \"done\").id", "count(items, \"done\") == 2"] {
        let error = evaluate(source).unwrap_err();
        assert!(error.contains("takes a lambda"), "{error}");
    }
    assert_eq!(evaluate("count(items)").unwrap(), 3.into());
    assert_eq!(evaluate("first(items).id").unwrap(), 1.into());
    assert_eq!(evaluate("count(where(items, \"done\", true))").unwrap(), 2.into());
}

fn shaded(source: &str, trust: Trust) -> Result<Record, CompileError> {
    let libraries = Libraries::standard();
    let compiled = loom_compiler::compile(source, &Options { trust, ..options(&libraries) })?;
    Ok(compiled.document.meta.get("shaders").and_then(Value::as_record).unwrap().clone())
}

#[test]
fn a_shader_call_is_checked_against_its_shader() {
    let page = |body: &str, call: &str| format!("shader tint \"\"\"\n{body}\n\"\"\"\nVStack {{\n    Text(\"hi\"){call}\n}}");
    let color = "LOOM_COLOR_EFFECT(tint) {\n    return half4(loom_color(u.args[0]));\n}";
    shaded(&page(color, ".colorEffect(\"tint\", \"#ff0000\")"), Trust::App).unwrap();
    let plain = "LOOM_COLOR_EFFECT(tint) {\n    return half4(1, 0, 0, 1);\n}";
    let error = shaded(&page(plain, ".colorEffect(\"tint\", bogus: 1)"), Trust::App).unwrap_err();
    assert!(error.message.contains("unknown shader argument bogus"), "{error}");
    let fill = "LOOM_FILL(tint) {\n    return half4(1, 0, 0, 1);\n}";
    let error = shaded(&page(fill, ".shader(\"tint\")"), Trust::App).unwrap_err();
    assert!(error.message.contains("is a LOOM_FILL shader"), "{error}");
}

#[test]
fn a_repeated_shader_call_keeps_its_own_diagnostic_and_trust_check() {
    let page = |second: &str| {
        format!(
            "shader wash \"\"\"\nLOOM_COLOR_EFFECT(wash) {{ return color * half(loom_arg(u, 0, 0.5)); }}\n\"\"\"\nVStack {{\n    Text(\"First\").colorEffect(\"wash\", 0.4)\n    Text(\"Second\"){second}\n}}"
        )
    };
    for (call, expected) in [
        (".colorEffect(\"wash\", \"blue\")", "got a colour"),
        (".colorEffect(\"wash\", 0.3, 0.1)", "reads 1 argument but gets 2"),
        (".layerEffect(\"wash\")", "needs a layer shader"),
    ] {
        let error = shaded(&page(call), Trust::App).unwrap_err();
        assert_eq!(error.line, 6);
        assert!(error.message.contains(expected), "{error}");
    }
    let source = page(".colorEffect(\"wash\", 0.6)");
    let shaders = shaded(&source, Trust::App).unwrap();
    assert_eq!(shaders.len(), 1);
    let wash = shaders.get("wash").and_then(Value::as_record).unwrap();
    assert_eq!((wash.get("line"), wash.get("args")), (Some(&2.into()), Some(&1.into())));
    let metal = source.replace("return color *", "thread half4 *p = &color; return *p *");
    for trust in [Trust::User, Trust::Untrusted] {
        let shaders = shaded(&source, trust).unwrap();
        assert!(shaders.get("wash").and_then(Value::as_record).unwrap().get("program").is_some());
        let error = shaded(&metal, trust).unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("custom Metal needs app trust"), "{error}");
    }
}

fn game(source: &str) -> Record {
    let document = compile(source);
    let found = document.nodes.iter().flat_map(|node| &node.props).find(|property| property.key == PropKey::Game).unwrap();
    let PropValue::Constant(Value::Record(game)) = &found.value else { panic!("{:?}", found.value) };
    game.clone()
}

fn field<'a>(record: &'a Record, name: &str) -> &'a Value {
    record.get(name).unwrap_or_else(|| panic!("no {name} in {record:?}"))
}

#[test]
fn sprite_holds_match_the_frames_and_stay_in_range() {
    let page = |holds: &str| {
        let rows = "xxxxxxxx xxxxxxxx\n".repeat(8);
        format!(
            "pixels heroArt(palette: [\"x\": \"#ff0000\"], size: [16, 8], data: \"\"\"\n{rows}\"\"\")\nspritesheet hero(image: \"heroArt\", frame: 8, clips: [\"run\": [\"frames\": [0, 1]{holds}]])\nVStack {{ Sprite(\"hero\", clip: \"run\") }}"
        )
    };
    let clip = |holds: &str| {
        let game = game(&page(holds));
        let clips = field(field(&game, "sheet").as_record().unwrap(), "clips").as_list().unwrap().to_vec();
        assert_eq!(clips.len(), 1);
        clips[0].as_list().unwrap().to_vec()
    };
    let held = clip(", \"holds\": [0.5, 0.125]");
    assert_eq!((held.len(), held[2].as_double()), (7, Some(10.)));
    assert_eq!(held[6].as_list().unwrap().iter().map(Value::as_double).collect::<Vec<_>>(), [Some(0.5), Some(0.125)]);
    assert_eq!(clip("").len(), 6);
    for (holds, expected) in [
        ("[0.5]", "is one duration in seconds for each of its 2 frames"),
        ("[0.5, 0.125, 0.1]", "is one duration in seconds for each of its 2 frames"),
        ("0.5", "is one duration in seconds for each of its 2 frames"),
        ("[0, 0.1]", "are durations above 0 and at most 3600 seconds"),
        ("[-1, 0.1]", "are durations above 0 and at most 3600 seconds"),
        ("[0.1, 3601]", "are durations above 0 and at most 3600 seconds"),
        ("[\"a\", 0.1]", "are durations above 0 and at most 3600 seconds"),
    ] {
        let message = refusal(&page(&format!(", \"holds\": {holds}")));
        assert!(message.contains(&format!("clip run holds: {expected}")), "{holds}: {message}");
    }
}

struct Tiles {
    grid: [i64; 2],
    image: &'static str,
    tile: [i64; 2],
    margin: i64,
    spacing: i64,
    columns: i64,
    kind: &'static str,
    shapes: usize,
}

const LARGEST: Tiles =
    Tiles { grid: [1024, 1024], image: "tiles.png", tile: [1024, 1024], margin: 1024, spacing: 1024, columns: 4096, kind: "", shapes: 8 };

impl Tiles {
    fn page(&self) -> String {
        let Self { grid, image, tile, margin, spacing, columns, kind, shapes } = self;
        let boxes = vec![r#"{"width":8,"height":8}"#; *shapes].join(",");
        format!(
            r#"tilemap m(tiled: """
{{"width":1,"height":1,"tilewidth":{},"tileheight":{},"layers":[{{"type":"tilelayer","data":[5]}}],
 "tilesets":[{{"firstgid":5,"image":"{image}","tilewidth":{},"tileheight":{},"margin":{margin},"spacing":{spacing},"columns":{columns},
   "tiles":[{{"id":0,"type":"{kind}","objectgroup":{{"objects":[{boxes}]}}}}]}}]}}
""")
Tilemap("m")"#,
            grid[0], grid[1], tile[0], tile[1]
        )
    }
}

#[test]
fn a_tiled_map_outside_the_limits_of_a_page_does_not_compile() {
    let game = game(&LARGEST.page());
    let map = field(&game, "map").as_record().unwrap();
    let first = |record: &Record, name: &str| field(record, name).as_list().unwrap()[0].clone();
    let (tileset, layer) = (first(map, "tilesets"), first(map, "layers"));
    let tileset = tileset.as_record().unwrap();
    let integers = |record: &Record, names: &[&str]| names.iter().map(|name| field(record, name).as_int().unwrap()).collect::<Vec<_>>();
    assert_eq!(integers(map, &["w", "h", "tw", "th"]), [1, 1, 1024, 1024]);
    assert_eq!(integers(tileset, &["tw", "th", "margin", "spacing", "cols"]), [1024, 1024, 1024, 1024, 4096]);
    assert_eq!(field(layer.as_record().unwrap(), "gids"), &"AQU=".into());
    assert_eq!(first(tileset, "tiles").as_list().unwrap()[3].as_list().unwrap().len(), 8);

    for (tiles, expected) in [
        (Tiles { grid: [1025, 16], ..LARGEST }, "tilewidth is 1025, limit 1024"),
        (Tiles { grid: [16, 1025], ..LARGEST }, "tileheight is 1025, limit 1024"),
        (Tiles { tile: [1025, 16], ..LARGEST }, "tileset at firstgid 5: tilewidth is 1025, limit 1024"),
        (Tiles { tile: [16, 1025], ..LARGEST }, "tileset at firstgid 5: tileheight is 1025, limit 1024"),
        (Tiles { image: "", tile: [1025, 16], ..LARGEST }, "tileset at firstgid 5: tilewidth is 1025, limit 1024"),
        (Tiles { image: "", tile: [16, 1025], kind: "slopeLeft", ..LARGEST }, "tileset at firstgid 5: tileheight is 1025, limit 1024"),
        (Tiles { margin: 1025, ..LARGEST }, "tileset at firstgid 5: margin is 1025, limit 1024"),
        (Tiles { spacing: 1025, ..LARGEST }, "tileset at firstgid 5: spacing is 1025, limit 1024"),
        (Tiles { columns: 4097, ..LARGEST }, "tileset at firstgid 5: columns is 4097, limit 4096"),
        (Tiles { shapes: 9, ..LARGEST }, "tileset at firstgid 5: tile 0 has 9 collision shapes, limit 8"),
    ] {
        let message = refusal(&tiles.page());
        assert!(message.contains(&format!("tilemap m: {expected}")), "{message}");
    }
    compile(&Tiles { image: "", tile: [4096, 4096], margin: 4096, spacing: 4096, columns: 65536, kind: "solid", ..LARGEST }.page());
    compile(&Tiles { kind: "solid", shapes: 9, ..LARGEST }.page());
}

#[test]
fn a_module_that_does_not_parse_is_named_with_its_own_place() {
    let source = "import \"./panel.loom\"; Heading()";
    let panel = "import \"./labels.loom\"; component Heading { Text(label()) }";
    let error = built(source, None, &[("./panel.loom", panel), ("./labels.loom", "\n\nfunc label() = )")]).err().unwrap();
    assert_eq!((error.file.as_deref(), error.line, error.column), (Some("./labels.loom"), 3, 16));
    assert_eq!(error.message, "expected an expression");
    let error = built(source, None, &[]).err().unwrap();
    assert_eq!((error.file.as_deref(), error.line, error.column), (None, 1, 8));
    assert!(error.message.starts_with("./panel.loom:"), "{}", error.message);
}

#[test]
fn a_document_requires_an_account_or_its_own_slots() {
    let document = compile("requires account, peerId\nstate peerId = nil\nText(\"Gift\")");
    assert_eq!(document.meta.get("requires"), Some(&list(["account", "peerId"])));
    for (source, expected) in [
        ("requires peerId\nText(\"Gift\")", "requires peerId needs `state peerId = …`"),
        ("requires account, account\nText(\"Gift\")", "account is required twice"),
        ("meta requires = [\"account\"]\nText(\"Gift\")", "meta requires is written by the compiler"),
    ] {
        let message = refusal(source);
        assert!(message.contains(expected), "{message}");
    }
}
