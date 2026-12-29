#![forbid(unsafe_code)]

use loom_tiled_import::{Collision, MAX_BYTES, parse};
use loom_wire_bytes::decode_base64;

fn encode_base64(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |sum, (i, &b)| sum | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                alphabet[((bits >> (18 - 6 * i)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

fn layer_bytes(gids: &[u32]) -> Vec<u8> {
    gids.iter().flat_map(|gid| gid.to_le_bytes()).collect()
}

fn zlib(input: &[u8]) -> Vec<u8> {
    let mut output = vec![0x78u8, 0x9C];
    let mut pending = 0u32;
    let mut pending_count = 0u32;
    let mut put = |code: u32, count: u32| {
        for bit in (0..count).rev() {
            pending |= ((code >> bit) & 1) << pending_count;
            pending_count += 1;
            if pending_count == 8 {
                output.push(pending as u8);
                pending = 0;
                pending_count = 0;
            }
        }
    };
    put(0b110, 3);
    let mut index = 0;
    while index < input.len() {
        if index > 0
            && input.len() - index >= 258
            && input[index..index + 258].iter().all(|&b| b == input[index - 1])
        {
            put(0b1100_0101, 8);
            put(0, 5);
            index += 258;
        } else {
            let byte = u32::from(input[index]);
            if byte < 144 {
                put(0x30 + byte, 8);
            } else {
                put(0x190 + byte - 144, 9);
            }
            index += 1;
        }
    }
    put(0, 7);
    drop(put);
    if pending_count > 0 {
        output.push(pending as u8);
    }
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in input {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let adler = (b << 16) | a;
    output.extend_from_slice(&adler.to_be_bytes());
    output
}

fn single_cell_zlib_map(bytes: &[u8]) -> String {
    format!(
        r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{{"firstgid":1,"image":"tiles.png","imagewidth":16,"imageheight":16,"tilecount":1,"columns":1}}],"layers":[{{"type":"tilelayer","name":"ground","encoding":"base64","compression":"zlib","data":"{}"}}]}}"#,
        encode_base64(bytes)
    )
}

fn sample_with_ground(ground_fields: &str) -> String {
    format!(
        r#"{{
          "type": "map", "version": "1.10", "orientation": "orthogonal", "renderorder": "right-down", "infinite": false,
          "width": 6, "height": 4, "tilewidth": 16, "tileheight": 16,
          "tilesets": [{{
            "firstgid": 1, "name": "tiles", "image": "../art/tiles.png", "imagewidth": 70, "imageheight": 70,
            "tilewidth": 16, "tileheight": 16, "margin": 1, "spacing": 2, "columns": 4, "tilecount": 16
          }}],
          "layers": [
            {{"id": 1, "type": "tilelayer", "width": 6, "height": 4, "x": 0, "y": 0, "opacity": 1, "visible": true, {ground_fields}}}
          ]
        }}"#
    )
}

fn assert_rejects(json: &str, fragment: &str) {
    let error = parse(json.as_bytes()).unwrap_err();
    assert!(error.contains(fragment), "{error} does not contain {fragment}");
}

#[test]
fn class_fallback_for_empty_tile_and_object_types() {
    let source = br#"
        {"width":2,"height":1,"tilewidth":16,"tileheight":16,
         "tilesets":[{"firstgid":1,"image":"tiles.png","imagewidth":32,"imageheight":16,"tilecount":2,"columns":2,
           "tiles":[{"id":0,"type":"","class":"solid"},{"id":1,"type":"oneWay","class":"solid"}]}],
         "layers":[{"type":"tilelayer","data":[1,2]},
                   {"type":"objectgroup","objects":[{"id":1,"type":"","class":"spawn"},
                      {"id":2,"type":"exit","class":"spawn"},{"id":3,"class":"coin"},{"id":4}]}]}
    "#;
    let map = parse(source).unwrap();
    let tiles = &map.tilesets[0].tiles;
    assert_eq!(tiles[&0].collision, Collision::Solid);
    assert_eq!(tiles[&1].collision, Collision::OneWay);
    let types: Vec<_> = map.objects.iter().map(|o| o.kind.as_str()).collect();
    assert_eq!(types, ["spawn", "exit", "coin", ""]);
}

#[test]
fn numeric_layer_rejects_boolean_tile_ids() {
    let parse_cell = |cell: &str| {
        let json = format!(
            r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":16,"layers":[{{"type":"tilelayer","data":[{cell}]}}]}}"#
        );
        parse(json.as_bytes()).map(|m| m.layers[0].gids.clone())
    };
    assert!(parse_cell("true").is_err());
    assert!(parse_cell("false").is_err());
    assert_eq!(parse_cell("1").unwrap(), [1]);
    assert_eq!(parse_cell("0").unwrap(), [0]);
}

#[test]
fn numeric_layer_preserves_gid_bits_and_rejects_invalid_cells() {
    let parse_cells = |cells: &str| {
        let json = format!(
            r#"{{"width":4,"height":1,"tilewidth":16,"tileheight":16,"layers":[{{"type":"tilelayer","data":{cells}}}]}}"#
        );
        parse(json.as_bytes()).map(|m| m.layers[0].gids.clone())
    };
    assert_eq!(
        parse_cells("[0,1.0,2147483648,4294967295]").unwrap(),
        [0, 1, 0x8000_0000, u32::MAX]
    );
    for invalid in ["-1", "1.5", "4294967296", "null", "\"1\""] {
        assert!(parse_cells(&format!("[0,1,2,{invalid}]")).is_err(), "{invalid}");
    }
    assert!(parse_cells("[0,1,2]").is_err());
    assert!(parse_cells("\"0123\"").is_err());
}

#[test]
fn compressed_layer_requires_exact_stream_and_checksum() {
    let bytes = [120u8, 156, 99, 100, 96, 96, 0, 0, 0, 8, 0, 2];
    assert_eq!(parse(single_cell_zlib_map(&bytes).as_bytes()).unwrap().layers[0].gids, [1]);
    let mut extra = bytes.to_vec();
    extra.push(0);
    assert!(parse(single_cell_zlib_map(&extra).as_bytes()).is_err());
    for length in 0..bytes.len() {
        assert!(parse(single_cell_zlib_map(&bytes[..length]).as_bytes()).is_err());
    }
    let mut corrupt = bytes;
    corrupt[bytes.len() - 1] ^= 1;
    assert!(parse(single_cell_zlib_map(&corrupt).as_bytes()).is_err());
}

#[test]
fn tiled_collides_defaults_and_explicit_false() {
    let no_props = br#"{"width":2,"height":1,"tilewidth":16,"tileheight":16,"layers":[
        {"type":"tilelayer","name":"ground","data":[0,0]},
        {"type":"tilelayer","name":"decor","data":[0,0]},
        {"type":"group","name":"fg","layers":[{"type":"tilelayer","name":"walls","data":[0,0]}]}
    ]}"#;
    let map = parse(no_props).unwrap();
    let collides: Vec<_> = map.layers.iter().map(|l| l.collides).collect();
    assert_eq!(collides, [true, true, true]);

    let one_false = br#"{"width":2,"height":1,"tilewidth":16,"tileheight":16,"layers":[
        {"type":"tilelayer","name":"ground","data":[0,0]},
        {"type":"tilelayer","name":"decor","properties":[{"name":"collides","type":"bool","value":false}],"data":[0,0]},
        {"type":"group","name":"fg","layers":[{"type":"tilelayer","name":"walls","data":[0,0]}]}
    ]}"#;
    let map = parse(one_false).unwrap();
    let collides: Vec<_> = map.layers.iter().map(|l| l.collides).collect();
    assert_eq!(collides, [true, false, true]);
}

#[test]
fn tiled_base64_uncompressed() {
    let gids: Vec<u32> = (0..24u32)
        .map(|i| (i % 7) | if i == 5 { 0x4000_0000 } else { 0 })
        .collect();
    let encoded = encode_base64(&layer_bytes(&gids));
    let plain = sample_with_ground(&format!(r#""name":"ground","encoding":"base64","data":"{encoded}""#));
    assert_eq!(parse(plain.as_bytes()).unwrap().layers[0].gids, gids);
    let empty_compression = sample_with_ground(&format!(
        r#""name":"ground","encoding":"base64","compression":"","data":"{encoded}""#
    ));
    assert_eq!(parse(empty_compression.as_bytes()).unwrap().layers[0].gids, gids);
}

#[test]
fn tiled_zlib() {
    let gids: Vec<u32> = (0..24u32)
        .map(|i| ((i * 3) % 8) | if i == 2 { 0x8000_0000 } else { 0 })
        .collect();
    let good = zlib(&layer_bytes(&gids));
    let good_map = sample_with_ground(&format!(
        r#""name":"ground","encoding":"base64","compression":"zlib","data":"{}""#,
        encode_base64(&good)
    ));
    assert_eq!(parse(good_map.as_bytes()).unwrap().layers[0].gids, gids);

    let short = sample_with_ground(&format!(
        r#""name":"ground","encoding":"base64","compression":"zlib","data":"{}""#,
        encode_base64(&zlib(&layer_bytes(&gids[..20])))
    ));
    assert_rejects(&short, "inflate");

    let bomb = sample_with_ground(&format!(
        r#""name":"ground","encoding":"base64","compression":"zlib","data":"{}""#,
        encode_base64(&zlib(&vec![0u8; 1 << 22]))
    ));
    assert_rejects(&bomb, "inflate");

    let mut bad_header = good;
    bad_header[1] = 0x00;
    let bad_map = sample_with_ground(&format!(
        r#""name":"ground","encoding":"base64","compression":"zlib","data":"{}""#,
        encode_base64(&bad_header)
    ));
    assert_rejects(&bad_map, "zlib header");
}

#[test]
fn tiled_zstd() {
    let gids: Vec<u32> = (0..24u32)
        .map(|i| ((i * 3) % 8) | if i == 2 { 0x8000_0000 } else { 0 })
        .collect();
    let layer = "KLUv/QRYVQEA+AAAAAADAAAABgAAgAEAAAAEAAAABwAAAAIAAAAFAAADAAFHhnJADDgBJJt0tA==";
    let twenty_cells = "KLUv/QRYTQEA+AAAAAADAAAABgAAgAEAAAAEAAAABwAAAAIAAAAFAAADAAGRoRwQA07GH2J6";
    let with_data = |data: &str| {
        sample_with_ground(&format!(
            r#""name":"ground","encoding":"base64","compression":"zstd","data":"{data}""#
        ))
    };
    assert_eq!(parse(with_data(layer).as_bytes()).unwrap().layers[0].gids, gids);
    let mut damaged = decode_base64(layer.as_bytes()).unwrap();
    damaged[20] ^= 1;
    for bad in [
        twenty_cells.to_owned(),
        encode_base64(&damaged),
        encode_base64(&damaged[..30]),
        "AAAA".to_owned(),
        String::new(),
    ] {
        assert_rejects(
            &with_data(&bad),
            "invalid zstd tile layer or incorrect size, expected 96 bytes",
        );
    }
}

#[test]
fn tiled_rejections() {
    let base = |override_fields: &str| {
        format!(
            r#"{{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{{"firstgid":1,"image":"tiles.png","tilecount":16,"columns":4}}],"layers":[{{"type":"tilelayer","name":"ground","data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}}],{override_fields}}}"#
        )
    };
    assert_rejects(
        r#"{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"tilecount":16,"columns":4},{"firstgid":100,"source":"../sets/forest.tsx"}],"layers":[]}"#,
        "external tileset forest.tsx; embed it in the map",
    );
    assert_rejects(&base(r#""infinite":true"#), "infinite");
    assert_rejects(&base(r#""orientation":"isometric""#), "isometric");

    assert_rejects(
        &sample_with_ground(r#""name":"ground","encoding":"base64","compression":"gzip","data":"AAAA""#),
        "gzip",
    );
    assert_rejects(&sample_with_ground(r#""name":"ground","data":[1,2,3]"#), "expected 24");
    assert_rejects(
        &sample_with_ground(r#""name":"ground","encoding":"base64","data":"AAAA""#),
        "expected 96",
    );
    assert_rejects(
        &sample_with_ground(&format!(r#""name":"ground","data":[{}]"#, vec![r#""1""#; 24].join(","))),
        "invalid gid",
    );
    assert_rejects(
        &sample_with_ground(&format!(r#""name":"ground","data":[{}]"#, vec!["-1"; 24].join(","))),
        "invalid gid",
    );
    assert_rejects(
        &sample_with_ground(&format!(r#""name":"ground","data":[{}]"#, vec!["1.5"; 24].join(","))),
        "invalid gid",
    );
    assert_rejects(&sample_with_ground(r#""name":"ground","data":"nope""#), "must be an array");
    assert_rejects(
        &sample_with_ground(r#""name":7,"data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]"#),
        "name must be a string",
    );
    assert_rejects(
        &sample_with_ground(&format!(
            r#""name":"{}","data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]"#,
            "x".repeat(300)
        )),
        "longer than",
    );
    let many_props = (0..65)
        .map(|i| format!(r#"{{"name":"p{i}","type":"int","value":{i}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert_rejects(
        &sample_with_ground(&format!(
            r#""name":"ground","properties":[{many_props}],"data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]"#
        )),
        "properties",
    );

    assert_rejects(r#"{"width":-6,"height":4,"tilewidth":16,"tileheight":16,"layers":[]}"#, "width");
    assert_rejects(r#"{"width":"6","height":4,"tilewidth":16,"tileheight":16,"layers":[]}"#, "width");
    assert_rejects(r#"{"width":6,"height":4097,"tilewidth":16,"tileheight":16,"layers":[]}"#, "height");
    assert_rejects(r#"{"width":4096,"height":4096,"tilewidth":16,"tileheight":16,"layers":[]}"#, "cells");
    assert_rejects(r#"{"width":6,"height":4,"tilewidth":0,"tileheight":16,"layers":[]}"#, "tilewidth");
    assert_rejects(r#"{"width":6,"height":4,"tilewidth":16,"tileheight":16,"layers":["not a layer"]}"#, "layer must be an object");

    let seventeen = (0..17)
        .map(|i| format!(r#"{{"type":"tilelayer","name":"l{i}","data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert_rejects(
        &format!(r#"{{"width":6,"height":4,"tilewidth":16,"tileheight":16,"layers":[{seventeen}]}}"#),
        "tile layers",
    );

    let big_layer = encode_base64(&zlib(&vec![0u8; 4 << 20]));
    let two_big = format!(
        r#"{{"width":1024,"height":1024,"tilewidth":16,"tileheight":16,"layers":[{{"type":"tilelayer","name":"l0","encoding":"base64","compression":"zlib","data":"{big_layer}"}},{{"type":"tilelayer","name":"l1","encoding":"base64","compression":"zlib","data":"{big_layer}"}}]}}"#
    );
    assert_rejects(&two_big, "cells in total");

    let thirty_three = (0..33)
        .map(|i| format!(r#"{{"firstgid":{},"image":"a.png","tilecount":16,"columns":4}}"#, i * 16 + 1))
        .collect::<Vec<_>>()
        .join(",");
    assert_rejects(
        &format!(r#"{{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{thirty_three}],"layers":[]}}"#),
        "tilesets",
    );

    let too_many_objects = vec![r#"{"x":1,"y":1}"#; 4097].join(",");
    assert_rejects(
        &format!(r#"{{"width":6,"height":4,"tilewidth":16,"tileheight":16,"layers":[{{"type":"objectgroup","objects":[{too_many_objects}]}}]}}"#),
        "objects",
    );

    let mut nested = r#"{"type":"tilelayer","name":"deep","data":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}"#.to_owned();
    for _ in 0..9 {
        nested = format!(r#"{{"type":"group","name":"g","layers":[{nested}]}}"#);
    }
    assert_rejects(
        &format!(r#"{{"width":6,"height":4,"tilewidth":16,"tileheight":16,"layers":[{nested}]}}"#),
        "deeper",
    );

    assert_rejects(
        r#"{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"tilecount":16,"columns":4,"tiles":[{"id":99}]}],"layers":[]}"#,
        "outside the tileset",
    );
    assert_rejects(
        r#"{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"tilecount":16,"columns":4,"tiles":[{"id":1,"properties":[{"name":"collision","type":"string","value":"bouncy"}]}]}],"layers":[]}"#,
        "unknown collision bouncy",
    );
    assert_rejects(
        r#"{"width":6,"height":4,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"tilecount":16,"columns":4,"tiles":[{"id":1,"objectgroup":{"objects":[{"x":"a"}]}}]}],"layers":[]}"#,
        "x must be",
    );

    assert!(parse(b"[1, 2]").is_err());
    assert!(parse(b"{").is_err());
    assert!(parse(&vec![0u8; MAX_BYTES + 1]).is_err());
    assert!(parse("[".repeat(100_000).as_bytes()).is_err());
}
