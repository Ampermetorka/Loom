#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::{Adjustment, Blend, Color},
    model::{SlotId, Trust, Value},
    number::parse_double,
    session::{Event, Input, Session},
};

fn samples() -> Vec<u32> {
    let mut values = vec![
        0,
        u32::MAX,
        0x1234_5678,
        0x00ff_00ff,
        0x0000_00ff,
        0xabcd_ef01,
    ];
    for bit in 0..32u32 {
        values.push(1u32 << bit);
        values.push((1u32 << bit).wrapping_sub(1));
    }
    let mut state: u32 = 2_463_534_242;
    for step in 0..20_000u32 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        values.push(state >> (step % 32));
    }
    values
}

fn color_string(color: &Color<'_>) -> String {
    let mut out = String::new();
    color.write(&mut out);
    out
}

fn same_color(a: Option<Color<'_>>, b: Option<Color<'_>>) -> bool {
    a.map(|c| c.to_string()) == b.map(|c| c.to_string())
}

#[test]
fn fixed_alpha_color_text_reads_back() {
    let card = Color::Token("card");
    let rgba = Color::Rgba(0x11223344);
    let cases = [
        (card.clone(), "card@=0.5"),
        (card.clone().adjust(Adjustment::Opacity, 0.2).unwrap(), "card@=0.5"),
        (card.clone().adjust(Adjustment::Shade, 0.8).unwrap(), "card*0.8@=0.5"),
        (rgba.clone(), "#11223344@=0.5"),
        (
            Color::Pair(Box::new((card.clone(), Color::Rgba(0x000000ff)))),
            "card@=0.5|#000000ff@=0.5",
        ),
        (
            Color::Mix(Box::new((card, Color::Token("text"))), Blend::Rgb, 0.3),
            "mix(card,text,0.3)@=0.5",
        ),
    ];
    for (base, expected) in cases {
        let color = base.adjust(Adjustment::Fixed, 0.5).unwrap();
        assert_eq!(color_string(&color), expected);
        assert!(same_color(Color::parse(expected), Some(color)), "{expected}");
    }
    assert_eq!(
        color_string(&rgba.adjust(Adjustment::Fixed, 0.2).unwrap()),
        "#11223333"
    );
    assert!(Color::parse("card@=x").is_none());
}

#[test]
fn packed_colors_keep_eight_lowercase_digits() {
    for value in samples() {
        assert_eq!(color_string(&Color::Rgba(value)), format!("#{value:08x}"));
    }
}

#[test]
fn packed_colors_read_back_from_their_text() {
    for value in samples() {
        let text = color_string(&Color::Rgba(value));
        assert!(same_color(Color::parse(&text), Some(Color::Rgba(value))));
    }
}

#[test]
fn packed_colors_keep_compound_syntax_and_reject_non_hex_digits() {
    assert!(same_color(
        Color::parse("#0aBcDeF1"),
        Some(Color::Rgba(0x0abc_def1))
    ));
    assert!(same_color(
        Color::parse("#abc|#def"),
        Some(Color::Pair(Box::new((
            Color::Rgba(0xaabb_ccff),
            Color::Rgba(0xddee_ffff)
        ))))
    ));
    assert!(same_color(
        Color::parse("#abc@=0.5"),
        Some(Color::Adjust(
            Box::new(Color::Rgba(0xaabb_ccff)),
            Adjustment::Fixed,
            0.5
        ))
    ));
    assert!(Color::parse("#+1234567").is_none());
    assert!(Color::parse("#12345g78").is_none());
}

#[test]
fn short_hex_colors_fill_their_missing_digits() {
    for value in samples() {
        let six = format!("#{:06x}", value & 0xff_ffff);
        let three = format!("{:03X}", value & 0xfff);
        let mut doubled_hex = String::with_capacity(8);
        for c in three.chars() {
            doubled_hex.push(c);
            doubled_hex.push(c);
        }
        doubled_hex.push_str("ff");
        let doubled = u32::from_str_radix(&doubled_hex, 16).unwrap();
        assert!(same_color(
            Color::parse(&six),
            Some(Color::Rgba((value << 8) | 0xff))
        ));
        assert!(same_color(
            Color::parse(&format!("#{three}")),
            Some(Color::Rgba(doubled))
        ));
    }
    for text in [
        "#",
        "#1",
        "#12",
        "#1234",
        "#12345",
        "#1234567",
        "#12g",
        "#12345g",
    ] {
        assert!(Color::parse(text).is_none(), "{text}");
    }
}

#[test]
fn signs_without_their_partners_stay_in_the_name() {
    let max_name = "a".repeat(64);
    for name in [
        "a=b",
        "a#1",
        "card(1",
        "mix",
        "mixed)",
        "a~0.5",
        "a,b",
        "grün",
        "e\u{301}",
        "#\u{301}fff",
        max_name.as_str(),
    ] {
        assert!(same_color(Color::parse(name), Some(Color::Token(name))), "{name}");
    }
    let too_long = "a".repeat(65);
    for text in [
        "",
        "clear",
        "none",
        "|",
        "a|",
        "a|b|c",
        "a@",
        "a@=",
        "a*",
        "@1",
        "a+b",
        "a+b~",
        "mix(a,b)",
        "mix(a,b,1)c",
        too_long.as_str(),
    ] {
        assert!(Color::parse(text).is_none(), "{text}");
    }
    assert!(same_color(
        Color::parse("a=b@=0.5"),
        Some(Color::Adjust(
            Box::new(Color::Token("a=b")),
            Adjustment::Fixed,
            0.5
        ))
    ));
    assert!(same_color(
        Color::parse("a*0.5@0.25|#fff"),
        Some(Color::Pair(Box::new((
            Color::Adjust(
                Box::new(Color::Adjust(
                    Box::new(Color::Token("a")),
                    Adjustment::Shade,
                    0.5
                )),
                Adjustment::Opacity,
                0.25
            ),
            Color::Rgba(u32::MAX)
        ))))
    ));
    assert!(same_color(
        Color::parse("mixhsb(mix(a,#000,0.5),b*2,0.25)@0.5"),
        Some(Color::Adjust(
            Box::new(Color::Mix(
                Box::new((
                    Color::Mix(
                        Box::new((Color::Token("a"), Color::Rgba(0xff))),
                        Blend::Rgb,
                        0.5
                    ),
                    Color::Adjust(Box::new(Color::Token("b")), Adjustment::Shade, 2.0)
                )),
                Blend::Hsb,
                0.25
            )),
            Adjustment::Opacity,
            0.5
        ))
    ));
}

#[test]
fn fractions_are_the_same_numbers_as_double() {
    let mut texts: Vec<String> = [
        "0",
        "1",
        "1.0",
        "007",
        "0.1",
        ".5",
        "5.",
        "1e-1",
        "0x1p-2",
        "+0.5",
        "00000000000000000000.25",
        "0.123456789012345",
        "0.99999999999999999999",
        ".",
        "0.5.5",
        "0.5x",
        " 0.5",
        "nan",
        "",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for value in samples().into_iter().take(4000) {
        texts.push(format!("0.{value}"));
        texts.push(format!("0.{value}{value}"));
    }
    for text in &texts {
        let fraction = parse_double(text).filter(|n| n.is_finite()).map(|n| n.min(1.0));
        let expected = fraction.map(|f| {
            Color::Mix(
                Box::new((Color::Token("a"), Color::Token("b"))),
                Blend::Rgb,
                f,
            )
        });
        assert!(
            same_color(Color::parse(&format!("mix(a,b,{text})")), expected),
            "{text}"
        );
    }
    assert!(same_color(
        Color::parse("a@0.12"),
        Some(Color::Adjust(
            Box::new(Color::Token("a")),
            Adjustment::Opacity,
            0.12
        ))
    ));
}

#[test]
fn compound_colors_keep_their_text() {
    assert_eq!(
        color_string(&Color::Pair(Box::new((
            Color::Rgba(0xff),
            Color::Rgba(0x0a0b_0c0d)
        )))),
        "#000000ff|#0a0b0c0d"
    );
    assert_eq!(
        color_string(&Color::Adjust(
            Box::new(Color::Rgba(0x00ff_00ff)),
            Adjustment::Opacity,
            0.5
        )),
        "#00ff00ff@0.5"
    );
    assert_eq!(
        color_string(&Color::Mix(
            Box::new((Color::Rgba(0), Color::Rgba(u32::MAX))),
            Blend::Rgb,
            0.25
        )),
        "mix(#00000000,#ffffffff,0.25)"
    );
}

#[test]
fn clear_text_and_borders_are_transparent_instead_of_default() {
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
    let source = r#"
state shown = false
VStack {
    Text("Badge").color(shown ? .accent : .clear).border(shown ? .accent : .clear, 2)
    Text("Plain").color(shown ? .accent : nil)
}.color(.red)
"#;
    let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();

    let prop_text = |session: &Session<'_>, label: &str, key: PropKey| -> Option<String> {
        let instance = session.instances().iter().find(|inst| {
            inst.properties
                .slice(session.properties())
                .unwrap()
                .iter()
                .any(|p| {
                    p.key == PropKey::Text as u16
                        && matches!(p.value, Value::String(id) if session.values().string(id).unwrap() == label)
                })
        })?;
        let value = instance
            .properties
            .slice(session.properties())
            .unwrap()
            .iter()
            .find(|p| p.key == key as u16)
            .map(|p| p.value)?;
        match value {
            Value::Null => None,
            Value::String(id) => Some(session.values().string(id).unwrap().to_owned()),
            other => panic!("unexpected color value: {other:?}"),
        }
    };

    let root_fg = session.instances()[0]
        .properties
        .slice(session.properties())
        .unwrap()
        .iter()
        .find(|p| p.key == PropKey::Foreground as u16)
        .map(|p| match p.value {
            Value::String(id) => session.values().string(id).unwrap().to_owned(),
            other => panic!("unexpected root fg: {other:?}"),
        });
    assert_eq!(root_fg.as_deref(), Some("red"));
    assert_eq!(
        prop_text(&session, "Badge", PropKey::Foreground).as_deref(),
        Some("clear")
    );
    assert_eq!(
        prop_text(&session, "Badge", PropKey::BorderColor).as_deref(),
        Some("clear")
    );
    assert_eq!(prop_text(&session, "Plain", PropKey::Foreground), None);

    session
        .step(&[Event::Set(SlotId(0), Input::Bool(true))])
        .unwrap();
    assert_eq!(
        prop_text(&session, "Badge", PropKey::Foreground).as_deref(),
        Some("accent")
    );
    assert_eq!(
        prop_text(&session, "Badge", PropKey::BorderColor).as_deref(),
        Some("accent")
    );
}

#[test]
fn mixed_rejects_wrapped_mix_operands_that_cannot_round_trip() {
    let mixed = Color::Mix(
        Box::new((Color::Token("accent"), Color::Token("text"))),
        Blend::Rgb,
        0.5,
    );
    let alpha_wrapped = mixed.clone().adjust(Adjustment::Opacity, 0.5).unwrap();
    let fixed_wrapped = Color::Adjust(Box::new(mixed.clone()), Adjustment::Fixed, 0.5);
    let shade_wrapped = Color::Adjust(Box::new(mixed), Adjustment::Shade, 0.8);
    for wrapped in [alpha_wrapped, fixed_wrapped, shade_wrapped] {
        assert!(
            wrapped
                .clone()
                .blend(Color::Token("bg"), Blend::Premultiplied, 0.5)
                .is_none()
        );
        assert!(
            Color::Token("bg")
                .blend(wrapped, Blend::Premultiplied, 0.5)
                .is_none()
        );
    }
}
