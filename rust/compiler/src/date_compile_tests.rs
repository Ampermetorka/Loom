use crate::Value;

#[test]
fn constant_date_format_rounds_to_milliseconds() {
    let libraries = crate::libraries::Libraries::standard();
    let options = crate::Options {
        trust: crate::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    for (input, expected) in [
        (r#"dateParse("2024-03-15T10:20:30.001Z")"#, "2024-03-15T10:20:30.001Z"),
        (r#"["seconds": 1710547199.9999]"#, "2024-03-16T00:00:00.000Z"),
        (r#"["seconds": -0.0001]"#, "1970-01-01T00:00:00.000Z"),
        (r#"["seconds": 0.0005]"#, "1970-01-01T00:00:00.000Z"),
        (r#"["seconds": -0.001]"#, "1969-12-31T23:59:59.999Z"),
        (r#"dateParse("2024-03-15T10:20:30Z")"#, "2024-03-15T10:20:30Z"),
        (r#"["seconds": -62135596800.0]"#, "0001-01-03T00:00:00Z"),
        (r#"["seconds": 253402300799.999]"#, "9999-12-31T23:59:59.999Z"),
        (r#"["seconds": -12219292800.0001]"#, "1582-10-15T00:00:00.000Z"),
    ] {
        let source = format!("state stamp = dateFormat({input})\nText(stamp)");
        let result = crate::compile(&source, &options).unwrap();
        assert_eq!(result.document.state[0].initial, Value::string(expected), "{input}");
    }
}
