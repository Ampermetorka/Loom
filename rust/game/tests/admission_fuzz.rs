#![forbid(unsafe_code)]

use loom_game::{
    Collision, FixedClock, GridPathfinder, NavMesh, SpriteAnimator, SpriteClip, SpriteEvent,
    SpriteSheet, TileInfo, TileLayer, TileRect, Tilemap, Tileset, decode_gids, encode_gids,
    line_is_clear,
};
use std::collections::BTreeMap;

struct GameFuzzRandom {
    state: u64,
}

impl GameFuzzRandom {
    const INTS: [i64; 17] = [
        0,
        -1,
        1,
        2,
        3,
        7,
        64,
        4095,
        4096,
        4097,
        1 << 20,
        (1 << 20) + 1,
        i32::MAX as i64,
        i32::MIN as i64,
        i64::MAX,
        i64::MIN,
        i64::MAX / 2,
    ];
    const DOUBLES: [f64; 13] = [
        0.0,
        -0.0,
        1e-300,
        1e9,
        1e18,
        9.3e18,
        -9.3e18,
        1e300,
        f64::MAX,
        -f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    const FLOATS: [f32; 10] = [
        0.0,
        1.0,
        -1.0,
        1e-30,
        1e7,
        1e30,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];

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

    fn int(&mut self, low: i64, high: i64) -> i64 {
        let span = (high.wrapping_sub(low) as u64).wrapping_add(1);
        if span == 0 {
            self.next() as i64
        } else {
            low.wrapping_add((self.next() % span) as i64)
        }
    }

    fn usize(&mut self, low: usize, high: usize) -> usize {
        self.int(low as i64, high as i64) as usize
    }

    fn chance(&mut self, percent: i64) -> bool {
        self.int(0, 99) < percent
    }

    fn size(&mut self) -> i64 {
        if self.chance(85) {
            self.int(0, 24)
        } else {
            Self::INTS[self.usize(0, Self::INTS.len() - 1)]
        }
    }

    fn extreme_int(&mut self) -> i64 {
        if self.chance(60) {
            self.int(-20, 200)
        } else {
            Self::INTS[self.usize(0, Self::INTS.len() - 1)]
        }
    }

    fn double(&mut self) -> f64 {
        if self.chance(60) {
            self.int(-1000, 1000) as f64 / 10.0
        } else {
            Self::DOUBLES[self.usize(0, Self::DOUBLES.len() - 1)]
        }
    }

    fn float(&mut self) -> f32 {
        if self.chance(70) {
            self.int(-300, 300) as f32 / 100.0
        } else {
            Self::FLOATS[self.usize(0, Self::FLOATS.len() - 1)]
        }
    }

    fn gid(&mut self) -> u32 {
        match self.int(0, 5) {
            0 => 0,
            1 => self.next() as u32,
            _ => {
                let base = self.int(1, 40) as u32;
                let flip = if self.chance(20) {
                    (self.int(0, 7) as u32) << 29
                } else {
                    0
                };
                base | flip
            }
        }
    }
}

fn clamp_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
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

fn random_map(r: &mut GameFuzzRandom) -> Tilemap {
    let width = r.size();
    let height = r.size();
    let collisions = [
        Collision::None,
        Collision::Solid,
        Collision::OneWay,
        Collision::SlopeLeft,
        Collision::SlopeRight,
        Collision::Custom,
    ];
    let mut tilesets = Vec::new();
    for _ in 0..r.usize(0, 3) {
        let mut tiles = BTreeMap::new();
        for _ in 0..r.usize(0, 10) {
            let mut shapes = Vec::new();
            for _ in 0..r.usize(0, 2) {
                let points = (0..r.usize(0, 10)).map(|_| [r.float(), r.float()]).collect();
                shapes.push(points);
            }
            let trigger = r.chance(30).then(|| format!("t{}", r.int(0, 3)));
            tiles.insert(
                r.int(0, 40) as u32,
                TileInfo {
                    collision: collisions[r.usize(0, 5)],
                    shapes,
                    trigger,
                },
            );
        }
        let first_gid = if r.chance(80) {
            r.int(1, 20) as u32
        } else {
            r.gid()
        };
        tilesets.push(Tileset {
            first_gid,
            image: "a".into(),
            image_width: r.extreme_int(),
            image_height: r.extreme_int(),
            tile_width: r.extreme_int(),
            tile_height: r.extreme_int(),
            columns: r.extreme_int(),
            tile_count: r.extreme_int(),
            margin: r.extreme_int(),
            spacing: r.extreme_int(),
            tiles,
        });
    }
    let mut layers = Vec::new();
    for i in 0..r.usize(0, 3) {
        let lw = if r.chance(70) { width } else { r.size() };
        let lh = if r.chance(70) { height } else { r.size() };
        let expected = if lw > 0 && lh > 0 && lw <= 64 && lh <= 64 {
            lw * lh
        } else {
            r.int(0, 16)
        };
        let count = if r.chance(80) {
            expected
        } else {
            (expected + r.int(-3, 3)).max(0)
        } as usize;
        let gids = (0..count).map(|_| r.gid()).collect();
        layers.push(TileLayer {
            name: format!("l{i}"),
            width: lw,
            height: lh,
            gids,
            collides: r.chance(80),
            ..TileLayer::default()
        });
    }
    Tilemap {
        width,
        height,
        tile_width: r.extreme_int(),
        tile_height: r.extreme_int(),
        tilesets,
        layers,
        objects: Vec::new(),
    }
}

#[test]
fn random_tilemaps_build_colliders_and_grids_in_bounds() {
    let mut cases = 0usize;
    for seed in 0..60_000u64 {
        let mut r = GameFuzzRandom::new(seed);
        let mut map = random_map(&mut r);
        let region = TileRect {
            x: r.extreme_int(),
            y: r.extreme_int(),
            width: r.extreme_int(),
            height: r.extreme_int(),
        };
        let colliders = if r.chance(50) {
            map.colliders()
        } else {
            map.colliders_in(region, None)
        };
        for rect in colliders.solids.iter().chain(&colliders.one_ways) {
            assert!(
                rect.x >= 0
                    && rect.y >= 0
                    && rect.width > 0
                    && rect.height > 0
                    && rect.x + rect.width <= map.width
                    && rect.y + rect.height <= map.height
            );
        }
        cases += 1;
        let grid = map.blocked_grid();
        assert!(grid.is_empty() || grid.len() as i64 == map.width * map.height);
        cases += 1;
        for _ in 0..4 {
            let _ = map.collision(r.extreme_int(), r.extreme_int());
            let layer_index = r.int(-1, 4);
            let x = r.extreme_int();
            let y = r.extreme_int();
            let gid = r.gid();
            if layer_index >= 0 {
                map.set_gid(layer_index as usize, x, y, gid);
            }
            if let Some(layer) = map.layers.first() {
                let _ = layer.gid(r.extreme_int(), r.extreme_int());
            }
            let _ = map.info(r.gid());
            if let Some(tileset) = map.tilesets.first() {
                let _ = tileset.source_rect(r.gid());
            }
            cases += 1;
        }
        if !map.layers.is_empty() {
            let layer = r.usize(0, map.layers.len() - 1);
            let encoded = encode_gids(&map.layers[layer].gids);
            if map.layers[layer].has_valid_extent() {
                assert_eq!(
                    decode_gids(&encoded, map.layers[layer].gids.len()),
                    Some(map.layers[layer].gids.clone())
                );
            }
            cases += 1;
        }
    }
    assert!(cases >= 300_000);
}

#[test]
fn random_gid_streams_are_rejected_cleanly() {
    let mut cases = 0usize;
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
    for seed in 0..100_000u64 {
        let mut r = GameFuzzRandom::new(seed.wrapping_add(99));
        let raw_count = if r.chance(80) {
            r.int(0, 64)
        } else {
            r.extreme_int()
        };
        let text = if r.chance(50) {
            let bytes: Vec<u8> = (0..r.usize(0, 40)).map(|_| r.next() as u8).collect();
            encode_base64(&bytes)
        } else {
            (0..r.usize(0, 60))
                .map(|_| alphabet[r.usize(0, alphabet.len() - 1)] as char)
                .collect()
        };
        let count = if raw_count < 0 {
            usize::MAX
        } else {
            raw_count as usize
        };
        if let Some(gids) = decode_gids(&text, count) {
            assert_eq!(gids.len(), count);
        }
        cases += 1;
    }
    assert!(cases >= 100_000);
}

#[test]
fn random_pathfinding_sprites_and_clocks() {
    let mut cases = 0usize;
    let mut finder = GridPathfinder::default();
    let mut path = Vec::new();
    for seed in 0..60_000u64 {
        let mut r = GameFuzzRandom::new(seed.wrapping_add(1234));
        let width = if r.chance(90) {
            r.int(0, 32)
        } else {
            r.extreme_int()
        };
        let height = if r.chance(90) {
            r.int(0, 32)
        } else {
            r.extreme_int()
        };
        let expected = if width > 0 && height > 0 && width <= 64 && height <= 64 {
            width * height
        } else {
            r.int(0, 8)
        };
        let count = if r.chance(85) {
            expected
        } else {
            (expected + r.int(-2, 2)).max(0)
        } as usize;
        let blocked: Vec<u8> = (0..count).map(|_| u8::from(r.chance(25))).collect();
        let point = |r: &mut GameFuzzRandom| -> [i32; 2] {
            let x = if r.chance(85) {
                r.int(-1, width.max(0))
            } else {
                r.extreme_int()
            };
            let y = if r.chance(85) {
                r.int(-1, height.max(0))
            } else {
                r.extreme_int()
            };
            [clamp_i32(x), clamp_i32(y)]
        };
        let from = point(&mut r);
        let to = point(&mut r);
        let diagonal = r.chance(50);
        let smooth = r.chance(50);
        let max_expanded = if r.chance(90) {
            1 << 12
        } else {
            r.extreme_int()
        };
        if finder.find_path(
            width,
            height,
            &blocked,
            from,
            to,
            diagonal,
            smooth,
            max_expanded,
            &mut path,
        ) {
            assert_eq!(path.first().copied(), Some(from));
            assert_eq!(path.last().copied(), Some(to));
            for &[x, y] in &path {
                assert!(x >= 0 && y >= 0 && i64::from(x) < width && i64::from(y) < height);
            }
        }
        let p1 = point(&mut r);
        let p2 = point(&mut r);
        let _ = line_is_clear(width, height, &blocked, p1, p2);
        cases += 2;

        let mut clips = Vec::new();
        for i in 0..r.usize(0, 3) {
            let frames: Vec<i32> = (0..r.usize(0, 5))
                .map(|_| clamp_i32(r.extreme_int()))
                .collect();
            let mut clip = SpriteClip::new(&format!("c{i}"), &frames, r.float());
            clip.repeats = r.chance(50);
            clip.next = r.chance(30).then(|| "c0".into());
            if r.chance(30) {
                clip.events.push(SpriteEvent {
                    frame: clamp_i32(r.extreme_int()),
                    name: "e".into(),
                });
            }
            clips.push(clip);
        }
        let sheet = SpriteSheet::new("s", [r.extreme_int(), r.extreme_int()], r.extreme_int(), clips)
            .with_gaps(r.extreme_int(), r.extreme_int());
        let rect = sheet.source_rect(clamp_i32(r.extreme_int()));
        assert!(rect.width >= 0 && rect.height >= 0);
        let mut animator = SpriteAnimator::new(r.int(-1, 3));
        animator.play(r.int(-2, 4), r.chance(50));
        animator.seek(r.double(), &sheet);
        for _ in 0..3 {
            let _ = animator.advance(r.double(), &sheet, |_, _| {}, |_| {});
        }
        let _ = animator.frame(&sheet);
        animator.start(&sheet, |_, _| {});
        cases += 2;

        let mut clock = FixedClock::new(r.extreme_int(), r.extreme_int());
        clock.set_hz(r.extreme_int());
        clock.set_time_scale(r.double());
        clock.set_max_steps(r.extreme_int());
        assert!(clock.max_steps() >= 1);
        for _ in 0..3 {
            assert!(clock.advance(r.double()) <= clock.max_steps().max(1));
        }
        let _ = FixedClock::ticks_every(r.extreme_int(), r.double());
        cases += 1;
    }
    assert!(cases >= 300_000);
}

#[test]
fn random_nav_meshes_answer_all_queries() {
    let mut cases = 0usize;
    let mut path = Vec::new();
    for seed in 0..8_000u64 {
        let mut r = GameFuzzRandom::new(seed.wrapping_add(555));
        let mut polygons = Vec::new();
        for _ in 0..r.usize(0, 12) {
            let mut polygon = Vec::new();
            for _ in 0..r.usize(0, 20) {
                let x = if r.chance(90) {
                    r.int(-20, 20) as f32
                } else {
                    r.float()
                };
                let y = if r.chance(90) { 0.0 } else { r.float() };
                let z = if r.chance(90) {
                    r.int(-20, 20) as f32
                } else {
                    r.float()
                };
                polygon.push([x, y, z]);
            }
            polygons.push(polygon);
        }
        let mut mesh = NavMesh::new(&polygons, r.float(), r.float());
        for _ in 0..6 {
            let p = [r.float() * 10.0, r.float(), r.float() * 10.0];
            let q = [r.float() * 10.0, r.float(), r.float() * 10.0];
            let raw_index = r.int(-2, mesh.polygon_count() as i64 + 2);
            let i = if raw_index < 0 {
                usize::MAX
            } else {
                raw_index as usize
            };
            let _ = mesh.centroid(i);
            let _ = mesh.neighbours(i);
            let _ = mesh.height(i, p[0], p[2]);
            let _ = mesh.polygon_at(p, r.float());
            let _ = mesh.nearest(q, r.float());
            let _ = mesh.find_path(p, q, &mut path);
            cases += 1;
        }
    }
    assert!(cases >= 40_000);
}
