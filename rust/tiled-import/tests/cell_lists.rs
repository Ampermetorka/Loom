#![forbid(unsafe_code)]

use loom_tiled_import::{Tilemap, parse};

fn cells() -> Vec<u32> {
    (0..100u32)
        .map(|index| if index % 7 == 0 { u32::MAX - index } else { index * 977 })
        .collect()
}

fn list(values: &[u32], separator: &str) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(separator)
    )
}

fn map(data: &str, key: &str, width: usize, height: usize, layer: &str, more: &str) -> String {
    format!(
        r#"{{"width":{width},"height":{height},"tilewidth":16,"tileheight":16,"layers":[{{"type":"tilelayer",{key}{data}{layer}}}]{more}}}"#
    )
}

fn escaped(text: &str) -> String {
    text.replace("\"data\"", "\"d\\u0061ta\"")
}

fn same_map(a: &Tilemap, b: &Tilemap) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

fn assert_same_bytes(first: &[u8], second: &[u8], message: &str) {
    match (parse(first), parse(second)) {
        (Ok(left), Ok(right)) => assert!(same_map(&left, &right), "{message}"),
        (Err(left), Err(right)) => assert_eq!(left, right, "{message}"),
        (left, right) => panic!("{message}: {left:?} and {right:?}"),
    }
}

fn assert_same(text: &str) {
    let other = escaped(text);
    assert_same_bytes(text.as_bytes(), other.as_bytes(), text);
}

#[test]
fn plain_lists_leave_the_text_and_keep_their_cells() {
    let expected = cells();
    for separator in [",", ", ", " ,\t", ",\n            ", ",\r\n"] {
        for key in ["\"data\":", "\"data\": ", "\"data\"\n:\t\r\n"] {
            let text = map(&list(&expected, separator), key, 10, 10, "", "");
            let parsed = parse(text.as_bytes()).unwrap();
            let gids: Vec<_> = parsed.layers.into_iter().map(|l| l.gids).collect();
            assert_eq!(gids, [expected.clone()]);
            assert_same(&text);
        }
    }
}

#[test]
fn list_of_sixty_four_bytes_is_found_at_every_position() {
    let mut short = vec![1u32; 31];
    short.push(12);
    for padding in 0..130 {
        let base = map(&list(&short, ","), "\"data\":", 8, 4, r#","name":"""#, "");
        let text = base.replacen(
            r#"{"width""#,
            &format!(r#"{{"note":"{}","width""#, "x".repeat(padding)),
            1,
        );
        let parsed = parse(text.as_bytes()).unwrap();
        let gids: Vec<_> = parsed.layers.into_iter().map(|l| l.gids).collect();
        assert_eq!(gids, [short.clone()], "padding {padding}");
    }
}

#[test]
fn unusual_cells_go_through_the_whole_text() {
    let all = cells();
    let front = list(&all[..50], ",");
    let front = &front[..front.len() - 1];
    let back = list(&all[51..], ",");
    let back = &back[1..];
    for cell in [
        "1.0",
        "1e3",
        "-0",
        "-1",
        "1.5",
        "01",
        "00",
        "4294967296",
        "10000000000",
        "18446744073709551617",
        "1e400",
        "null",
        "true",
        "\"7\"",
        "[7]",
        "{}",
        "",
        "1 2",
        "+1",
        "NaN",
    ] {
        let text = map(&format!("{front},{cell},{back}"), "\"data\":", 10, 10, "", "");
        assert_same(&text);
    }
    for data in [
        "[]".to_owned(),
        "[ ]".to_owned(),
        format!("[,{back}"),
        format!("{front},]"),
        back.to_owned(),
        front.to_owned(),
        format!("{front}}}"),
        format!("\"{}\"", &front[1..]),
    ] {
        let text = map(&data, "\"data\":", 10, 10, "", "");
        assert_same(&text);
    }
}

#[test]
fn wrong_count_keeps_its_message() {
    for count in [1usize, 40, 99, 101, 200] {
        let text = map(&list(&vec![7; count], ","), "\"data\":", 10, 10, "", "");
        assert_eq!(
            parse(text.as_bytes()).unwrap_err(),
            format!("tile layer data has {count} cells, expected 100")
        );
        assert_same(&text);
    }
}

#[test]
fn key_in_other_places() {
    let all = cells();
    let data = list(&all, ",");
    let reversed: Vec<_> = all.iter().rev().copied().collect();
    let key = format!("\"data\":{data}");
    let quoted = format!("\\\"data\\\":{data}");
    let cases = [
        map(
            &data,
            "\"data\":",
            10,
            10,
            "",
            &format!(
                r#",{key},"tilesets":[{{"firstgid":1,{key},"tiles":[{{"id":0,{key},"properties":{{{key}}}}}]}}]"#
            ),
        ),
        map(&data, "\"data\":", 10, 10, &format!(r#","name":"{quoted}""#), ""),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(r#","x\"data":{data},"data ":{data},"da ta":{data}"#),
            "",
        ),
        map(&data, "\"data\":", 10, 10, &format!(r#","properties":{{{key},"a":{data}}}"#), ""),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(r#","properties":[{{"name":"data",{key}}},{{"name":"collides","value":true}}]"#),
            "",
        ),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(r#","properties":[{{"name":"collides","value":{data}}}]"#),
            "",
        ),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(r#","chunks":[{{{key},"width":10,"height":10}}]"#),
            "",
        ),
        map(&data, "\"data\":", 10, 10, r#","encoding":"base64""#, ""),
        map(&data, "\"data\":", 10, 10, &format!(",{key}"), ""),
        map(&data, "\"data\":", 10, 10, &format!(r#","data":{}"#, list(&reversed, ",")), ""),
        map(&data, "\"data\":", 10, 10, r#","data":"text""#, ""),
        map(&data, "\"data\":", 10, 10, r#"},{"type":"tilelayer","data":[]"#, ""),
        map(&format!("[{data}]"), "\"data\":", 10, 10, "", ""),
        map(&format!("{{{key}}}"), "\"data\":", 10, 10, "", ""),
        map(&format!("[{{{key}}}]"), "\"data\":", 10, 10, "", ""),
        map(&data, "\"data\":", 10, 10, "", r#","infinite":true"#),
        map(&data, "\"da\\u0074a\":", 10, 10, "", ""),
        map(&data, "\"dat\\u0061\":[\"a\"],\"data\":", 10, 10, "", ""),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(
                r#"}},{{"type":"objectgroup",{key},"objects":[{{"id":1,"name":"{quoted}","properties":{{{key},"b":"c"}}}},{{{key}}}]"#
            ),
            "",
        ),
        map(
            &data,
            "\"data\":",
            10,
            10,
            &format!(
                r#"}},{{"type":"group",{key},"layers":[{{"type":"tilelayer",{key}}},{{"type":"imagelayer",{key}}}]"#
            ),
            "",
        ),
    ];
    for text in cases {
        assert_same(&text);
    }
}

#[test]
fn lists_of_other_keys_stay_in_the_text() {
    let data = list(&cells(), ",");
    for (key, message) in [
        ("layers", "layer must be an object"),
        ("tilesets", "map has 100 tilesets, limit 32"),
    ] {
        let text = format!(
            r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":16,"{key}":{data}}}"#
        );
        assert_eq!(parse(text.as_bytes()).unwrap_err(), message);
    }
}

#[test]
fn lists_may_be_null_but_nothing_else() {
    let data = list(&cells(), ",");
    let null_sets = map(&data, "\"data\":", 10, 10, "", r#","tilesets":null"#);
    assert!(parse(null_sets.as_bytes()).unwrap().tilesets.is_empty());
    for value in ["1", "true", "\"[]\"", "{}"] {
        let text = map(&data, "\"data\":", 10, 10, "", &format!(r#","tilesets":{value}"#));
        assert_eq!(parse(text.as_bytes()).unwrap_err(), "tilesets must be an array");
    }
}

fn encode_utf16(text: &str, big: bool) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| if big { unit.to_be_bytes() } else { unit.to_le_bytes() })
        .collect()
}

fn encode_utf32(text: &str, big: bool) -> Vec<u8> {
    text.chars()
        .map(u32::from)
        .flat_map(|unit| if big { unit.to_be_bytes() } else { unit.to_le_bytes() })
        .collect()
}

#[test]
fn other_encodings_read_the_whole_text() {
    let text = map(
        &list(&cells(), ","),
        "\"data\":",
        10,
        10,
        ",\"name\":\"\u{6422}\u{7461}\u{2261}\u{3a}\"",
        "",
    );
    let other = escaped(&text);
    let bom_utf8: &[u8] = &[0xEF, 0xBB, 0xBF];
    assert_same_bytes(
        &[bom_utf8, text.as_bytes()].concat(),
        &[bom_utf8, other.as_bytes()].concat(),
        "UTF-8",
    );
    let variants: [(&str, fn(&str, bool) -> Vec<u8>, bool); 4] = [
        ("UTF-16LE", encode_utf16, false),
        ("UTF-16BE", encode_utf16, true),
        ("UTF-32LE", encode_utf32, false),
        ("UTF-32BE", encode_utf32, true),
    ];
    for (label, encode, big) in variants {
        let a = encode(&text, big);
        let b = encode(&other, big);
        let mark = encode("\u{feff}", big);
        assert_same_bytes(&a, &b, label);
        assert_same_bytes(&[mark.as_slice(), &a].concat(), &[mark.as_slice(), &b].concat(), label);
    }
}

#[test]
fn utf16_text_with_the_bytes_of_a_list_is_not_changed() {
    let raw = format!("\"data\":[{}1]", "1,".repeat(63));
    let units: Vec<u16> = raw
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let name = String::from_utf16(&units).unwrap();
    let text = map(&list(&cells(), ","), "\"data\":", 10, 10, &format!(r#","name":"{name}""#), "");
    let mut data = vec![0xFF, 0xFE];
    data.extend(encode_utf16(&text, false));
    let parsed = parse(&data).unwrap();
    let names: Vec<_> = parsed.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, [name.as_str()]);
}

#[test]
fn cut_files() {
    let text = map(&list(&cells(), ","), "\"data\":", 10, 10, r#","name":"a""#, r#","infinite":false"#);
    for count in 0..text.len() {
        assert_same(&text[..count]);
    }
    assert!(parse(text.as_bytes()).is_ok());
}

#[test]
fn random_maps_match_the_whole_text() {
    let mut state: u64 = 5;
    let mut random = |limit: u64| -> usize {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((state >> 31) % limit) as usize
    };
    let odd = ["1.0", "-1", "1e2", "4294967296", "null", "01", "\"a\"", "[1]", "1,"];
    let separators = [",", ", ", ",\n  ", " , "];
    let limits = [2u64, 300, 1u64 << 32];
    for _ in 0..600 {
        let width = 1 + random(12);
        let height = 1 + random(12);
        let layer_count = 1 + random(3);
        let mut layers = Vec::with_capacity(layer_count);
        for index in 0..layer_count {
            let count = width * height + usize::from(random(20) == 0);
            let limit = limits[random(3)];
            let mut parts: Vec<String> = (0..count).map(|_| random(limit).to_string()).collect();
            if random(4) == 0 {
                let at = random(parts.len() as u64);
                parts[at] = odd[random(odd.len() as u64)].to_owned();
            }
            let sep = separators[random(4)];
            layers.push(format!(
                r#"{{"type":"tilelayer","name":"{index}","data":[{}]}}"#,
                parts.join(sep)
            ));
        }
        let text = format!(
            r#"{{"width":{width},"height":{height},"tilewidth":8,"tileheight":8,"layers":[{}]}}"#,
            layers.join(",")
        );
        assert_same(&text);
    }
}
