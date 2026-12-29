use loom_svg::{Limits, compile};

#[test]
fn long_selectors_count_as_matching_steps() {
    let shapes = "<rect width='1' height='1'/>".repeat(1_000);
    let classes = (0..12_000).map(|index| format!("c{index}")).collect::<Vec<_>>().join(" ");
    for (name, repeat, count, attributes) in [
        ("class", ".a", 50_000, format!("class='{classes} a'")),
        ("id", "#a", 50_000, "id='a'".into()),
        ("attribute", "[id]", 30_000, "id='a'".into()),
    ] {
        let selector = repeat.repeat(count);
        let source = format!(
            "<svg viewBox='0 0 10 10'><style>{selector} rect {{ fill: red }}</style><g {attributes}>{shapes}</g></svg>"
        );
        let actual = compile(&source, &Limits::UNTRUSTED).err().map(|error| error.message);
        assert_eq!(actual.as_deref(), Some("style sheets need more than 128000 matching steps"), "{name}");
    }
}

#[test]
fn unsupported_selectors_give_few_warnings() {
    let selectors = (0..200).map(|index| format!("rect:x{index}")).collect::<Vec<_>>().join(",");
    let source =
        format!("<svg viewBox='0 0 9 9'><style>{selectors} {{ fill: red }}</style><rect width='1' height='1'/></svg>");
    let output = compile(&source, &Limits::UNTRUSTED).unwrap();
    let expected: Vec<_> = (0..32)
        .map(|index| format!("the style selector rect:x{index} is not supported and is ignored"))
        .collect();
    assert_eq!(output.warnings, expected);
}
