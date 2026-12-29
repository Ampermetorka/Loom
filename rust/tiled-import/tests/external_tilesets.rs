#![forbid(unsafe_code)]

use loom_tiled_import::{Collision, MAX_BYTES, Tilemap, parse, parse_with_resources};
use std::collections::HashMap;

const MAP_PATH: &str = "maps/world/level.tmj";
const ATLAS: &str = r#"{"type":"tileset","tilewidth":8,"tileheight":16,"image":"../art/tiles.png","imagewidth":19,"imageheight":18,"spacing":1,"margin":1,"tiles":[{"id":0,"class":"solid"},{"id":1,"properties":{"trigger":"gate"},"objectgroup":{"objects":[{"y":8,"width":8,"height":8}]}}]}"#;

fn map(entries: &str) -> String {
    format!(
        r#"{{"width":3,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{entries}],"layers":[{{"type":"tilelayer","data":[1,12,2147483661]}}]}}"#
    )
}

fn parse_with_a(entry: &str, tileset: &str) -> Result<Tilemap, String> {
    let files = HashMap::from([("maps/world/a.tsj".to_owned(), tileset.as_bytes().to_vec())]);
    parse_with_resources(map(entry).as_bytes(), MAP_PATH, &files)
}

fn assert_rejects(message: &str, result: Result<Tilemap, String>) {
    let error = result.unwrap_err();
    assert!(error.contains(message), "{error} does not contain {message}");
}

#[test]
fn mixed_map_resolves_images_against_their_own_documents() {
    let text = map(
        r#"{"firstgid":1,"image":"./tiles.png","tilecount":1},{"firstgid":12,"source":"..\\..\\sets\\./a.tsj"}"#,
    );
    let files = HashMap::from([("sets/a.tsj".to_owned(), ATLAS.as_bytes().to_vec())]);
    let result = parse_with_resources(text.as_bytes(), MAP_PATH, &files).unwrap();
    let images: Vec<_> = result.tilesets.iter().map(|s| s.image.as_str()).collect();
    assert_eq!(images, ["maps/world/tiles.png", "art/tiles.png"]);
    let external = &result.tilesets[1];
    assert_eq!(external.first_gid, 12);
    assert_eq!(external.columns, 2);
    assert_eq!(external.tile_count, 2);
    assert_eq!(external.tiles[&0].collision, Collision::Solid);
    assert_eq!(external.tiles[&1].trigger.as_deref(), Some("gate"));
    assert_eq!(
        external.tiles[&1].shapes,
        vec![vec![[0.0, 0.5], [1.0, 0.5], [1.0, 1.0], [0.0, 1.0]]]
    );
    assert_eq!(result.layers[0].gids[2], 0x8000_0000 | 13);
}

#[test]
fn same_name_different_directories_and_repeated_source() {
    let text = map(
        r#"{"firstgid":1,"source":"a.json"},{"firstgid":6,"source":"../a.json"},{"firstgid":12,"source":"x/../a.json"}"#,
    );
    let files = HashMap::from([
        ("maps/world/a.json".to_owned(), ATLAS.as_bytes().to_vec()),
        ("maps/a.json".to_owned(), ATLAS.as_bytes().to_vec()),
    ]);
    let result = parse_with_resources(text.as_bytes(), MAP_PATH, &files).unwrap();
    let first_gids: Vec<_> = result.tilesets.iter().map(|s| s.first_gid).collect();
    let images: Vec<_> = result.tilesets.iter().map(|s| s.image.as_str()).collect();
    assert_eq!(first_gids, [1, 6, 12]);
    assert_eq!(images, ["maps/art/tiles.png", "art/tiles.png", "maps/art/tiles.png"]);
    assert_eq!(
        format!("{:?}", result.tilesets[0].tiles),
        format!("{:?}", result.tilesets[2].tiles)
    );
}

#[test]
fn legacy_import_still_requires_embedding_and_uses_basenames() {
    let text = map(r#"{"firstgid":1,"source":"sets/a.tsj"}"#);
    assert_rejects("external tileset a.tsj; embed it in the map", parse(text.as_bytes()));
    let embedded = map(r#"{"firstgid":1,"image":"../art/tiles.png"}"#);
    assert_eq!(parse(embedded.as_bytes()).unwrap().tilesets[0].image, "tiles.png");
}

#[test]
fn missing_and_unsupported_sources_never_fall_back_to_basename() {
    assert_rejects(
        "maps/world/sets/a.tsj: not supplied",
        parse_with_a(r#"{"firstgid":1,"source":"sets/a.tsj"}"#, ATLAS),
    );
    assert_rejects(".tsj or .json", parse_with_a(r#"{"firstgid":1,"source":"a.tsx"}"#, ATLAS));
    assert_rejects("source must be a string", parse_with_a(r#"{"firstgid":1,"source":false}"#, ATLAS));
    assert_rejects(
        "only firstgid and source",
        parse_with_a(r#"{"firstgid":1,"source":null}"#, ATLAS),
    );
    assert_rejects(
        "only firstgid and source",
        parse_with_a(r#"{"firstgid":1,"source":"a.tsj","tiles":[]}"#, ATLAS),
    );
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0' => out.push_str("\\u0000"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[test]
fn rejects_unrooted_paths_and_directory_references() {
    let empty_files: HashMap<String, Vec<u8>> = HashMap::new();
    for path in [
        "",
        "/a.tsj",
        "\\\\server\\a.tsj",
        "C:\\a.tsj",
        "https://example/a.tsj",
        "../../../a.tsj",
        "a//b.tsj",
        "a/",
        "a/..",
        ".",
        "a\0.tsj",
    ] {
        let entry = format!(r#"{{"firstgid":1,"source":{}}}"#, json_string(path));
        assert_rejects("path", parse_with_a(&entry, ATLAS));
        assert_rejects("path", parse_with_resources(map("").as_bytes(), path, &empty_files));
    }
    let reference = r#"{"firstgid":1,"source":"a.tsj"}"#;
    assert_rejects(
        "escapes",
        parse_with_a(reference, r#"{"tilewidth":8,"tileheight":8,"image":"../../../tile.png"}"#),
    );
    assert_rejects(
        "escapes",
        parse_with_a(r#"{"firstgid":1,"image":"../../../tile.png"}"#, ATLAS),
    );
    let long = "é".repeat(125);
    assert_rejects(
        "resolved asset path",
        parse_with_a(&format!(r#"{{"firstgid":1,"source":"{long}.tsj"}}"#), ATLAS),
    );
    assert_rejects(
        "longer than",
        parse_with_a(&format!(r#"{{"firstgid":1,"source":"{long}abc.tsj"}}"#), ATLAS),
    );
}

#[test]
fn rejects_malformed_or_indirect_tilesets_with_source_context() {
    let entry = r#"{"firstgid":1,"source":"a.tsj"}"#;
    for body in [
        "{",
        "[]",
        "{}",
        r#"{"type":"map","tilewidth":8,"tileheight":8}"#,
        r#"{"source":"a.tsj","tilewidth":8,"tileheight":8}"#,
        r#"{"firstgid":2,"tilewidth":8,"tileheight":8}"#,
        r#"{"tilewidth":null,"tileheight":8}"#,
        r#"{"tilewidth":1.5,"tileheight":8}"#,
        r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0.5}]}"#,
    ] {
        assert_rejects("external tileset maps/world/a.tsj:", parse_with_a(entry, body));
    }
    assert_rejects(
        "outside the tileset",
        parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tilecount":1,"tiles":[{"id":1}]}"#),
    );
    assert_rejects(
        "unknown collision",
        parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0,"properties":{"collision":"bad"}}]}"#),
    );
}

#[test]
fn first_gid_belongs_to_map_and_must_fit() {
    for gid in ["null", "0", "1.5", "true", "268435456"] {
        assert_rejects(
            "firstgid",
            parse_with_a(&format!(r#"{{"firstgid":{gid},"source":"a.tsj"}}"#), ATLAS),
        );
    }
    assert_rejects("firstgid is missing", parse_with_a(r#"{"source":"a.tsj"}"#, ATLAS));
    assert_rejects(
        "too many tiles",
        parse_with_a(r#"{"firstgid":268435455,"source":"a.tsj"}"#, ATLAS),
    );
    assert_rejects(
        "share firstgid",
        parse_with_a(r#"{"firstgid":1},{"firstgid":1,"source":"a.tsj"}"#, ATLAS),
    );
}

#[test]
fn sparse_tiles_must_be_distinct_and_addressable() {
    let entry = r#"{"firstgid":268435455,"source":"a.tsj"}"#;
    let result = parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0,"class":"solid"}]}"#).unwrap();
    assert_eq!(result.tilesets[0].first_gid, 0x0fff_ffff);
    assert_eq!(result.tilesets[0].tiles[&0].collision, Collision::Solid);
    assert_rejects(
        "exceeds the gid range",
        parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":1}]}"#),
    );
    assert_rejects(
        "duplicate tile id",
        parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0},{"id":0}]}"#),
    );
    assert_rejects(
        "per-tile images",
        parse_with_a(entry, r#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0,"image":"tile.png"}]}"#),
    );
}

#[test]
fn tileset_limit_includes_embedded_and_repeated_references() {
    let mut parts = vec![r#"{"firstgid":1,"tilecount":1}"#.to_owned()];
    for i in 1..32 {
        parts.push(format!(r#"{{"firstgid":{},"source":"a.tsj"}}"#, i * 2));
    }
    let entries = parts.join(",");
    assert_eq!(parse_with_a(&entries, ATLAS).unwrap().tilesets.len(), 32);
    assert_rejects(
        "tilesets, limit",
        parse_with_a(&format!(r#"{entries},{{"firstgid":100,"source":"missing.tsj"}}"#), ATLAS),
    );
}

#[test]
fn byte_limit_counts_map_and_every_reference_before_decoding() {
    let entry = r#"{"firstgid":1,"source":"a.tsj"},{"firstgid":12,"source":"./a.tsj"}"#;
    let mut text = map(entry);
    if text.len() % 2 == 1 {
        text.push(' ');
    }
    let size = (MAX_BYTES - text.len()) / 2;
    let mut body = ATLAS.as_bytes().to_vec();
    body.resize(size, b' ');
    let files = HashMap::from([
        ("maps/world/a.tsj".to_owned(), body),
        ("unused.tsj".to_owned(), vec![0u8; MAX_BYTES + 1]),
    ]);
    assert_eq!(
        parse_with_resources(text.as_bytes(), MAP_PATH, &files).unwrap().tilesets.len(),
        2
    );
    let mut over = text;
    over.push(' ');
    assert_rejects(
        "map and tilesets exceed",
        parse_with_resources(over.as_bytes(), MAP_PATH, &files),
    );
    assert_rejects(
        "map and tilesets exceed",
        parse_with_resources(
            map(r#"{"firstgid":1,"source":"unused.tsj"}"#).as_bytes(),
            "level.tmj",
            &files,
        ),
    );
}
