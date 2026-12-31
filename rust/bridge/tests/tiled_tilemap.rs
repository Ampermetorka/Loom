#![forbid(unsafe_code)]

use loom_game::{
    Collision, FLIP_HORIZONTAL, Frame, GID_MASK, MapObject, Point, TileInfo, TileLayer, TileRect, Tilemap, Tileset,
    decode_gids, encode_gids,
};
use loom_tiled_import::{parse, parse_with_resources};
use std::collections::{BTreeMap, HashMap};

const SAMPLE_JSON: &str = r#"{
  "type": "map", "version": "1.10", "orientation": "orthogonal", "renderorder": "right-down", "infinite": false,
  "width": 6, "height": 4, "tilewidth": 16, "tileheight": 16,
  "tilesets": [{
    "firstgid": 1, "name": "tiles", "image": "../art/tiles.png", "imagewidth": 70, "imageheight": 70,
    "tilewidth": 16, "tileheight": 16, "margin": 1, "spacing": 2, "columns": 4, "tilecount": 16,
    "tiles": [
      {"id": 0, "properties": [{"name": "collision", "type": "string", "value": "solid"}]},
      {"id": 1, "type": "oneWay"},
      {"id": 2, "properties": [{"name": "collision", "type": "string", "value": "slope-right"}]},
      {"id": 3, "objectgroup": {"type": "objectgroup", "name": "", "objects": [
        {"id": 1, "x": 0, "y": 8, "width": 0, "height": 0, "polygon": [{"x": 0, "y": 0}, {"x": 16, "y": 0}, {"x": 16, "y": 8}, {"x": 0, "y": 8}, {"x": 8, "y": 4}]}
      ]}},
      {"id": 4, "class": "decor", "properties": [{"name": "solid", "type": "bool", "value": true}]},
      {"id": 5, "properties": [{"name": "trigger", "type": "string", "value": "exit"}]},
      {"id": 6, "properties": [{"name": "oneWay", "type": "bool", "value": true}]}
    ]
  }],
  "layers": [
    {"id": 1, "type": "tilelayer", "name": "ground", "width": 6, "height": 4, "x": 0, "y": 0, "opacity": 1, "visible": true,
     "properties": [{"name": "collides", "type": "bool", "value": true}],
     "data": [0, 0, 0, 0, 0, 6,
              0, 0, 2, 2, 0, 6,
              0, 3, 0, 0, 4, 0,
              1, 1, 1, 1, 1, 1]},
    {"id": 2, "type": "tilelayer", "name": "decor", "width": 6, "height": 4, "opacity": 0.5, "visible": true, "parallaxx": 0.5,
     "data": [1, 1, 1, 0, 0, 0,
              0, 0, 0, 0, 0, 0,
              0, 0, 0, 0, 0, 0,
              0, 0, 0, 0, 0, 0]},
    {"id": 3, "type": "group", "name": "fg", "offsetx": 2, "offsety": 3, "visible": false, "layers": [
      {"id": 4, "type": "tilelayer", "name": "walls", "width": 6, "height": 4, "offsetx": 1, "offsety": 1, "visible": true,
       "properties": [{"name": "collides", "type": "bool", "value": true}],
       "data": [2147483651, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0]}
    ]},
    {"id": 5, "type": "imagelayer", "name": "sky", "image": "sky.png"},
    {"id": 6, "type": "objectgroup", "name": "objects", "offsetx": 0, "offsety": 0, "objects": [
      {"id": 1, "name": "spawn", "type": "player", "x": 24, "y": 40, "width": 0, "height": 0, "point": true,
       "properties": [{"name": "facing", "type": "string", "value": "left"}, {"name": "lives", "type": "int", "value": 3}, {"name": "boss", "type": "bool", "value": false}]},
      {"id": 2, "name": "coin", "class": "pickup", "gid": 6, "x": 32, "y": 48, "width": 16, "height": 16},
      {"id": 3, "name": "zone", "x": 10, "y": 12, "width": 20, "height": 10, "ellipse": true}
    ]}
  ]
}"#;

fn to_collision(collision: loom_tiled_import::Collision) -> Collision {
    match collision {
        loom_tiled_import::Collision::None => Collision::None,
        loom_tiled_import::Collision::Solid => Collision::Solid,
        loom_tiled_import::Collision::OneWay => Collision::OneWay,
        loom_tiled_import::Collision::SlopeRight => Collision::SlopeRight,
        loom_tiled_import::Collision::SlopeLeft => Collision::SlopeLeft,
        loom_tiled_import::Collision::Custom => Collision::Custom,
    }
}

fn to_game_map(map: loom_tiled_import::Tilemap) -> Tilemap {
    Tilemap {
        width: map.width as i64,
        height: map.height as i64,
        tile_width: map.tile_width as i64,
        tile_height: map.tile_height as i64,
        tilesets: map
            .tilesets
            .into_iter()
            .map(|set| Tileset {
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
                tiles: set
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
                    .collect(),
            })
            .collect(),
        layers: map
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
            .collect(),
        objects: map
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
            .collect(),
    }
}

#[test]
fn tiled_sample_parses_and_builds_expected_colliders() {
    let map = to_game_map(parse(SAMPLE_JSON.as_bytes()).unwrap());
    assert_eq!((map.width, map.height, map.tile_width), (6, 4, 16));
    let tileset = &map.tilesets[0];
    assert_eq!(tileset.image, "tiles.png");
    assert_eq!((tileset.columns, tileset.tile_count, tileset.margin, tileset.spacing), (4, 16, 1, 2));
    assert_eq!(tileset.tiles[&0].collision, Collision::Solid);
    assert_eq!(tileset.tiles[&1].collision, Collision::OneWay);
    assert_eq!(tileset.tiles[&2].collision, Collision::SlopeRight);
    assert_eq!(tileset.tiles[&4].collision, Collision::Solid);
    assert_eq!(tileset.tiles[&5], TileInfo { collision: Collision::None, shapes: Vec::new(), trigger: Some("exit".into()) });
    assert_eq!(tileset.tiles[&6].collision, Collision::OneWay);
    let custom = &tileset.tiles[&3];
    assert_eq!(custom.collision, Collision::Custom);
    assert_eq!(custom.shapes, vec![vec![[0.0, 0.5], [1.0, 0.5], [1.0, 1.0], [0.0, 1.0]]]);

    let names: Vec<_> = map.layers.iter().map(|l| l.name.as_str()).collect();
    let collides: Vec<_> = map.layers.iter().map(|l| l.collides).collect();
    assert_eq!(names, ["ground", "decor", "fg/walls"]);
    assert_eq!(collides, [true, false, true]);
    assert_eq!(map.layers[1].opacity, 0.5);
    assert_eq!(map.layers[1].parallax, [0.5, 1.0]);
    assert_eq!(map.layers[2].offset, [3.0, 4.0]);
    assert!(!map.layers[2].visible);
    assert_eq!(map.layers[2].gid(0, 0), 3 | FLIP_HORIZONTAL);

    assert_eq!(map.objects.len(), 3);
    assert_eq!(
        map.objects[0],
        MapObject {
            id: 1,
            name: "spawn".into(),
            kind: "player".into(),
            x: 24.0,
            y: 40.0,
            width: 0.0,
            height: 0.0,
            properties: BTreeMap::from([
                ("facing".into(), "left".into()),
                ("lives".into(), "3".into()),
                ("boss".into(), "false".into()),
            ]),
        }
    );
    assert_eq!(
        map.objects[1],
        MapObject {
            id: 2,
            name: "coin".into(),
            kind: "pickup".into(),
            x: 32.0,
            y: 32.0,
            width: 16.0,
            height: 16.0,
            properties: BTreeMap::from([("trigger".into(), "exit".into())]),
        }
    );
    assert_eq!(map.objects[2].width, 20.0);

    assert_eq!(map.collision(0, 0), Collision::SlopeLeft);
    assert_eq!(map.collision(1, 0), Collision::None);
    assert_eq!(map.collision(2, 1), Collision::OneWay);
    assert_eq!(map.collision(1, 2), Collision::SlopeRight);
    assert_eq!(map.collision(4, 2), Collision::Custom);
    assert_eq!(map.collision(0, 3), Collision::Solid);
    assert_eq!(
        map.blocked_grid(),
        [
            1, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0,
            0, 1, 0, 0, 1, 0,
            1, 1, 1, 1, 1, 1,
        ]
    );
    let colliders = map.colliders();
    assert_eq!(colliders.solids, [TileRect { x: 0, y: 3, width: 6, height: 1 }]);
    assert_eq!(colliders.one_ways, [TileRect { x: 2, y: 1, width: 2, height: 1 }]);
    assert_eq!(colliders.polygons.len(), 3);
    assert_eq!(colliders.triggers.len(), 1);
    assert_eq!(&*colliders.triggers[0].name, "exit");
    assert_eq!(colliders.triggers[0].rect, TileRect { x: 5, y: 0, width: 1, height: 2 });
    assert_eq!(colliders.tile_count, 11);
}

#[test]
fn concave_rotation_before_scaling_and_horizontal_flip() {
    let elbow = [(0, 0), (16, 0), (16, 4), (4, 4), (4, 16), (0, 16)];
    let points = elbow
        .iter()
        .map(|&(x, y)| format!(r#"{{"x":{x},"y":{y}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let gid = 1u32 | FLIP_HORIZONTAL;
    let json = format!(
        r#"{{"width":1,"height":1,"tilewidth":16,"tileheight":32,"tilesets":[{{"firstgid":1,"tilecount":1,"tiles":[{{"id":0,"properties":[{{"name":"preserveConcavity","type":"bool","value":true}}],"objectgroup":{{"objects":[{{"x":16,"rotation":90,"polygon":[{points}]}}]}}}}]}}],"layers":[{{"type":"tilelayer","data":[{gid}]}}]}}"#
    );
    let map = to_game_map(parse(json.as_bytes()).unwrap());
    let parts: Vec<Vec<Point>> = map.colliders().polygons.iter().map(|p| p.to_vec()).collect();
    let cross = |a: Point, b: Point| a[0] * b[1] - a[1] * b[0];
    let sub = |a: Point, b: Point| [a[0] - b[0], a[1] - b[1]];
    let mut total = 0.0f32;
    for p in &parts {
        assert!((3..=8).contains(&p.len()));
        for i in 0..p.len() {
            let (a, b, c) = (p[i], p[(i + 1) % p.len()], p[(i + 2) % p.len()]);
            assert!((0.0..=1.0).contains(&a[0]) && (0.0..=1.0).contains(&a[1]));
            assert!(cross(sub(b, a), sub(c, b)) > 0.0);
            total += cross(a, b) / 2.0;
        }
    }
    assert!((total - 7.0 / 32.0).abs() <= 0.00001);
    let contains = |point: Point| {
        parts.iter().any(|p| {
            (0..p.len()).all(|i| cross(sub(p[(i + 1) % p.len()], p[i]), sub(point, p[i])) >= 0.0)
        })
    };
    assert!(!contains([0.5, 0.25]));
    assert!(contains([0.9, 0.0625]));
    assert!(contains([0.1, 0.4]));
}

#[test]
fn external_tileset_mixed_map_colliders_and_sparse_gid_lookup() {
    let atlas = br#"{"type":"tileset","tilewidth":8,"tileheight":16,"image":"../art/tiles.png","imagewidth":19,"imageheight":18,"spacing":1,"margin":1,"tiles":[{"id":0,"class":"solid"},{"id":1,"properties":{"trigger":"gate"},"objectgroup":{"objects":[{"y":8,"width":8,"height":8}]}}]}"#;
    let text = br#"{"width":3,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"image":"./tiles.png","tilecount":1},{"firstgid":12,"source":"..\\..\\sets\\./a.tsj"}],"layers":[{"type":"tilelayer","data":[1,12,2147483661]}]}"#;
    let files = HashMap::from([("sets/a.tsj".to_owned(), atlas.to_vec())]);
    let map = to_game_map(parse_with_resources(text, "maps/world/level.tmj", &files).unwrap());
    assert_eq!(map.tilesets[1].source_rect(1), Frame { x: 10, y: 1, width: 8, height: 16 });
    let flipped = map.layers[0].gid(2, 0);
    assert_eq!(flipped, FLIP_HORIZONTAL | 13);
    assert_eq!(map.tileset(flipped), Some((1, 1)));
    assert_eq!(map.colliders().solids, [TileRect { x: 1, y: 0, width: 1, height: 1 }]);

    let sparse_text = br#"{"width":3,"height":1,"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":268435455,"source":"a.tsj"}],"layers":[{"type":"tilelayer","data":[0,0,0]}]}"#;
    let sparse_files = HashMap::from([(
        "maps/world/a.tsj".to_owned(),
        br#"{"tilewidth":8,"tileheight":8,"tiles":[{"id":0,"class":"solid"}]}"#.to_vec(),
    )]);
    let sparse = to_game_map(parse_with_resources(sparse_text, "maps/world/level.tmj", &sparse_files).unwrap());
    assert_eq!(sparse.info(GID_MASK).unwrap().collision, Collision::Solid);
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[derive(Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn parse(input: &str) -> Self {
        let bytes = input.as_bytes();
        let mut at = 0;
        Self::parse_value(bytes, &mut at)
    }

    fn skip_ws(b: &[u8], at: &mut usize) {
        while *at < b.len() && b[*at].is_ascii_whitespace() {
            *at += 1;
        }
    }

    fn parse_string(b: &[u8], at: &mut usize) -> String {
        *at += 1;
        let start = *at;
        while b[*at] != b'"' {
            if b[*at] == b'\\' {
                *at += 2;
            } else {
                *at += 1;
            }
        }
        let s = std::str::from_utf8(&b[start..*at]).unwrap().to_owned();
        *at += 1;
        s
    }

    fn parse_value(b: &[u8], at: &mut usize) -> Self {
        Self::skip_ws(b, at);
        match b[*at] {
            b'{' => {
                *at += 1;
                let mut entries = Vec::new();
                loop {
                    Self::skip_ws(b, at);
                    if b[*at] == b'}' {
                        *at += 1;
                        break;
                    }
                    let key = Self::parse_string(b, at);
                    Self::skip_ws(b, at);
                    *at += 1;
                    let value = Self::parse_value(b, at);
                    entries.push((key, value));
                    Self::skip_ws(b, at);
                    if b[*at] == b',' {
                        *at += 1;
                    }
                }
                Self::Obj(entries)
            }
            b'[' => {
                *at += 1;
                let mut items = Vec::new();
                loop {
                    Self::skip_ws(b, at);
                    if b[*at] == b']' {
                        *at += 1;
                        break;
                    }
                    items.push(Self::parse_value(b, at));
                    Self::skip_ws(b, at);
                    if b[*at] == b',' {
                        *at += 1;
                    }
                }
                Self::Arr(items)
            }
            b'"' => Self::Str(Self::parse_string(b, at)),
            b't' => {
                *at += 4;
                Self::Bool(true)
            }
            b'f' => {
                *at += 5;
                Self::Bool(false)
            }
            b'n' => {
                *at += 4;
                Self::Null
            }
            _ => {
                let start = *at;
                while *at < b.len() && !matches!(b[*at], b',' | b']' | b'}' | b' ' | b'\n' | b'\r' | b'\t') {
                    *at += 1;
                }
                Self::Num(std::str::from_utf8(&b[start..*at]).unwrap().to_owned())
            }
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
            Self::Num(n) => out.push_str(n),
            Self::Str(s) => {
                out.push('"');
                out.push_str(s);
                out.push('"');
            }
            Self::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Self::Obj(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push('"');
                    out.push_str(k);
                    out.push_str("\":");
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn mutate(value: Json, rng: &mut SplitMix64, replacements: &[Json], depth: usize) -> Json {
    let descend = depth < 6 && rng.next() % 5 != 0;
    match value {
        Json::Obj(mut entries) if descend && !entries.is_empty() => {
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let index = (rng.next() as usize) % entries.len();
            if rng.next() % 8 == 0 {
                entries.remove(index);
            } else {
                let current = std::mem::replace(&mut entries[index].1, Json::Null);
                entries[index].1 = mutate(current, rng, replacements, depth + 1);
            }
            Json::Obj(entries)
        }
        Json::Arr(mut items) if descend && !items.is_empty() => {
            let index = (rng.next() as usize) % items.len();
            let current = std::mem::replace(&mut items[index], Json::Null);
            items[index] = mutate(current, rng, replacements, depth + 1);
            Json::Arr(items)
        }
        _ => replacements[(rng.next() as usize) % replacements.len()].clone(),
    }
}

#[test]
fn tiled_byte_and_structural_fuzz_builds_valid_tilemaps() {
    let mut rng = SplitMix64(0x5EED);
    let base = SAMPLE_JSON.as_bytes();
    let alphabet = b"{}[]\",:0123456789-.eE truefalsn";
    let inserts: [&[u8]; 14] = [
        b"-1",
        b"1e309",
        b"99999999999",
        b"4096",
        b"null",
        b"true",
        b"\"\"",
        b"[]",
        b"{}",
        b"0.5",
        b"\"base64\"",
        b"\"zlib\"",
        b"4294967295",
        b"\"group\"",
    ];
    let mut parsed = 0usize;
    for _ in 0..2000 {
        let mut bytes = base.to_vec();
        let mutations = 1 + (rng.next() as usize % 4);
        for _ in 0..mutations {
            if bytes.is_empty() {
                break;
            }
            let position = rng.next() as usize % bytes.len();
            match rng.next() % 5 {
                0 => bytes[position] = alphabet[rng.next() as usize % alphabet.len()],
                1 => {
                    let length = (bytes.len() - position).min(1 + rng.next() as usize % 16);
                    bytes.drain(position..position + length);
                }
                2 => {
                    let length = (bytes.len() - position).min(1 + rng.next() as usize % 64);
                    let target = rng.next() as usize % bytes.len();
                    let slice = bytes[position..position + length].to_vec();
                    bytes.splice(target..target, slice);
                }
                3 => {
                    let mut end = position;
                    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'-') {
                        end += 1;
                    }
                    let insert = inserts[rng.next() as usize % inserts.len()];
                    bytes.splice(position..end, insert.iter().copied());
                }
                _ => {
                    let insert = inserts[rng.next() as usize % inserts.len()];
                    bytes.splice(position..position, insert.iter().copied());
                }
            }
        }
        if let Ok(raw) = parse(&bytes) {
            parsed += 1;
            let map = to_game_map(raw);
            let _ = map.colliders();
            let _ = map.blocked_grid();
            let _ = map.collision((rng.next() % 8) as i64, (rng.next() % 8) as i64);
            for layer in &map.layers {
                let encoded = encode_gids(&layer.gids);
                assert_eq!(decode_gids(&encoded, layer.gids.len()).as_ref(), Some(&layer.gids));
            }
        }
    }
    assert!(parsed > 0);

    let sample = Json::parse(SAMPLE_JSON);
    let replacements = [
        Json::Num("-1".into()),
        Json::Num("0".into()),
        Json::Num("1".into()),
        Json::Num("2.5".into()),
        Json::Num("4096".into()),
        Json::Num("1e12".into()),
        Json::Num("4294967295".into()),
        Json::Str("x".into()),
        Json::Str(String::new()),
        Json::Bool(true),
        Json::Bool(false),
        Json::Null,
        Json::Arr(Vec::new()),
        Json::Obj(Vec::new()),
        Json::Arr(vec![Json::Num("1".into()), Json::Num("2".into())]),
        Json::Obj(vec![("name".into(), Json::Str("collides".into())), ("value".into(), Json::Str("yes".into()))]),
    ];
    let mut structural_parsed = 0usize;
    let mut buffer = String::new();
    for _ in 0..2000 {
        let mut object = sample.clone();
        let count = 1 + (rng.next() as usize % 3);
        for _ in 0..count {
            object = mutate(object, &mut rng, &replacements, 0);
        }
        buffer.clear();
        object.write(&mut buffer);
        if let Ok(raw) = parse(buffer.as_bytes()) {
            structural_parsed += 1;
            let map = to_game_map(raw);
            let _ = map.colliders();
            let _ = map.colliders_in(TileRect { x: 1, y: 1, width: 3, height: 2 }, None);
            let _ = map.blocked_grid();
        }
    }
    assert!(structural_parsed > 0);
}
