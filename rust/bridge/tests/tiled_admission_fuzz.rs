#![forbid(unsafe_code)]

use loom_game::{Collision, MapObject, TileInfo, TileLayer, Tilemap, Tileset};
use loom_tiled_import as tiled;
use loom_wire_bytes::{decode_base64, inflate_zlib};
use std::collections::BTreeMap;

struct GameFuzzRandom {
    state: u64,
}

impl GameFuzzRandom {
    fn new(seed: u64) -> Self {
        Self {
            state: seed
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(0x2545_F491_4F6C_DD1D),
        }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn usize(&mut self, low: usize, high: usize) -> usize {
        let span = (high - low) as u64 + 1;
        low + (self.next() % span) as usize
    }
}

fn to_collision(collision: tiled::Collision) -> Collision {
    match collision {
        tiled::Collision::None => Collision::None,
        tiled::Collision::Solid => Collision::Solid,
        tiled::Collision::OneWay => Collision::OneWay,
        tiled::Collision::SlopeRight => Collision::SlopeRight,
        tiled::Collision::SlopeLeft => Collision::SlopeLeft,
        tiled::Collision::Custom => Collision::Custom,
    }
}

fn to_game_map(map: tiled::Tilemap) -> Tilemap {
    let tilesets = map
        .tilesets
        .into_iter()
        .map(|set| {
            let tiles: BTreeMap<u32, TileInfo> = set
                .tiles
                .into_iter()
                .map(|(id, info)| {
                    (
                        id,
                        TileInfo {
                            collision: to_collision(info.collision),
                            shapes: info.shapes,
                            trigger: info.trigger,
                        },
                    )
                })
                .collect();
            Tileset {
                first_gid: set.first_gid,
                image: set.image,
                image_width: set.image_width as i64,
                image_height: set.image_height as i64,
                tile_width: set.tile_width as i64,
                tile_height: set.tile_height as i64,
                columns: set.columns as i64,
                tile_count: set.tile_count as i64,
                margin: set.margin as i64,
                spacing: set.spacing as i64,
                tiles,
            }
        })
        .collect();
    let layers = map
        .layers
        .into_iter()
        .map(|layer| TileLayer {
            name: layer.name,
            width: layer.width as i64,
            height: layer.height as i64,
            gids: layer.gids,
            visible: layer.visible,
            opacity: layer.opacity,
            collides: layer.collides,
            offset: layer.offset,
            parallax: layer.parallax,
        })
        .collect();
    let objects = map
        .objects
        .into_iter()
        .map(|object| MapObject {
            id: object.id as i64,
            name: object.name,
            kind: object.kind,
            x: object.x,
            y: object.y,
            width: object.width,
            height: object.height,
            properties: object.properties,
        })
        .collect();
    Tilemap {
        width: map.width as i64,
        height: map.height as i64,
        tile_width: map.tile_width as i64,
        tile_height: map.tile_height as i64,
        tilesets,
        layers,
        objects,
    }
}

fn number_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i] == b'-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            i += 1;
        }
        if bytes[i].is_ascii_digit() {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            spans.push((start, i));
        } else {
            i += 1;
        }
    }
    spans
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let a = u32::from(chunk[0]);
        let b = u32::from(*chunk.get(1).unwrap_or(&0));
        let c = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (a << 16) | (b << 8) | c;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[test]
fn random_tiled_documents_are_rejected_or_build_valid_tilemaps() {
    let base = concat!(
        r#"{"width":4,"height":3,"tilewidth":16,"tileheight":16,"orientation":"orthogonal","infinite":false,"#,
        r#""tilesets":[{"firstgid":1,"image":"t.png","imagewidth":64,"imageheight":64,"tilewidth":16,"tileheight":16,"columns":4,"tilecount":16,"#,
        r#""tiles":[{"id":1,"properties":[{"name":"collision","type":"string","value":"solid"}]}]}],"#,
        r#""layers":[{"type":"tilelayer","name":"g","width":4,"height":3,"data":[0,1,2,0,2,2,2,2,1,1,1,1],"visible":true,"opacity":1,"parallaxx":1,"parallaxy":1}]}"#
    );
    let tokens = [
        "4",
        "3",
        "16",
        "1",
        "0",
        "-1",
        "1e300",
        "4096",
        "99999999999",
        "-9223372036854775808",
        "\"x\"",
        "null",
        "true",
        "[]",
        "{}",
        "1.5e38",
        "NaN",
    ];
    let matches = number_spans(base);
    assert!(!matches.is_empty());
    let mut cases = 0usize;
    for seed in 0..20_000u64 {
        let mut r = GameFuzzRandom::new(seed.wrapping_add(7));
        let mut text = base.to_string();
        for _ in 0..r.usize(1, 4) {
            let (start, end) = matches[r.usize(0, matches.len() - 1)];
            if end <= text.len() && text.is_char_boundary(start) && text.is_char_boundary(end) {
                let replacement = tokens[r.usize(0, tokens.len() - 1)];
                text.replace_range(start..end, replacement);
            }
        }
        if let Ok(parsed) = tiled::parse(text.as_bytes()) {
            let map = to_game_map(parsed);
            let _ = map.colliders();
            let _ = map.blocked_grid();
        }
        cases += 1;
    }
    assert_eq!(cases, 20_000);
}

#[test]
fn damaged_zlib_streams_match_tiled_import_layer_gids() {
    let samples = [
        (
            96usize,
            "eAEBYACf/wAAAAABAAAABAAAAAkAAAAQAAAAGQAAACQAAAAxAAAAQAAAAFEAAABkAAAAeQAAAJAAAACpAAAAxAAAAOEAAAAAAAAAIQAAAEQAAABpAAAAkAAAALkAAADkAAAAEQAAABuvB+U=",
        ),
        (
            96,
            "eAFjYGBgYARiFiDmBGIBIJYEYhUgNgRiByAOBOIUIK4E4glAvBKIjwDxQwYIUARiFyDOhMrvBOInQCwIxAAbrwfl",
        ),
        (
            96,
            "eAEFwTERgCAAAMD3jsVNR0fuLEADBgvQgcUItqAGEdwp4p1B+IcFASs2HDiRkFFQ8aChY+ADRFy40fDix44JG68H5Q==",
        ),
        (1000, "eNpjYBgFo2AUDHcAAAPoAAE="),
    ];
    for (expected, text) in samples {
        let stream = decode_base64(text.as_bytes()).unwrap();
        let count = expected / 4;
        for index in 0..stream.len() {
            for bit in 0..8 {
                let mut damaged = stream.clone();
                damaged[index] ^= 1 << bit;
                let direct: Option<Vec<u32>> = inflate_zlib(&damaged, expected).map(|bytes| {
                    bytes
                        .chunks_exact(4)
                        .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                        .collect()
                });
                let encoded = encode_base64(&damaged);
                let map = format!(
                    r#"{{"width":{count},"height":1,"tilewidth":8,"tileheight":8,"layers":[{{"type":"tilelayer","encoding":"base64","compression":"zlib","data":"{encoded}"}}]}}"#
                );
                let via_tiled = tiled::parse(map.as_bytes()).ok().map(|parsed| parsed.layers[0].gids.clone());
                assert_eq!(direct, via_tiled, "byte {index} bit {bit}");
            }
        }
    }
}
