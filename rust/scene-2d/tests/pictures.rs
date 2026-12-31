#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use loom_scene_2d::{game::*, *};

fn layout(width: i64, height: i64, origin: [f64; 2], scale: f32) -> Layout {
    Layout::new(
        &Tilemap {
            width,
            height,
            tile_width: 8,
            tile_height: 16,
            ..Default::default()
        },
        origin,
        scale,
    )
    .unwrap()
}
fn rect(x: i64, y: i64, width: i64, height: i64) -> Frame {
    Frame {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn testVisibleChunksKeepHalfAChunkAroundTheView() {
    let l = layout(40, 33, [10., 0.], 2.);
    assert_eq!((l.columns(), l.rows()), (3, 3));
    assert_eq!(l.size(), [640., 1056.]);
    assert_eq!(l.chunk_size(), [256., 512.]);
    assert_eq!(l.chunk_frame(1, 2), [256., 1024., 256., 512.]);
    assert_eq!(l.chunks([10., 0., 100., 100.]), Some([0, 0, 0, 0]));
    assert_eq!(l.chunks([10., 0., 200., 300.]), Some([0, 0, 1, 1]));
    let away = l.chunks([5000., 0., 10., 10.]).unwrap();
    assert!(away[0] > away[2]);
    assert_eq!(l.chunks([f64::NAN, 0., 1., 1.]), None);
    assert_eq!(layout(4, 4, [0.; 2], 0.).chunks([0., 0., 10., 10.]), None);
}
#[test]
fn testTileLookupsStopAtTheMapAndCellsDoNot() {
    let l = layout(20, 20, [100., 0.], 1.);
    assert_eq!(l.tile([99., 5.]), None);
    assert_eq!(l.tile([260., 5.]), None);
    assert_eq!(l.tile([259., 319.]), Some([19, 19]));
    assert_eq!(l.chunk([19, 19]), Some(3));
    assert_eq!(l.cell([99., -1.]), Some([-1, -1]));
    assert_eq!(l.cell([1e12, 0.]), None);
    assert_eq!(l.center([1, 2]), [112., 40.]);
}
#[test]
fn testLayerLookupPrefersTheCollidingLayer() {
    let m = Tilemap {
        layers: vec![
            TileLayer {
                name: "back".into(),
                collides: false,
                ..Default::default()
            },
            TileLayer::default(),
        ],
        ..Default::default()
    };
    assert_eq!(layer_index(&m, None), Some(1));
    assert_eq!(layer_index(&m, Some("back")), Some(0));
    assert_eq!(layer_index(&m, Some("sky")), None);
}
#[test]
fn testAtlasRectMustLieInsideTheImage() {
    assert_eq!(unit_rect(rect(8, 0, 8, 8), 16, 8), Some([0.5, 0., 0.5, 1.]));
    for [x, y, w, h] in [
        [9, 0, 8, 8],
        [0, 1, 8, 8],
        [-1, 0, 8, 8],
        [0, 0, 0, 8],
        [0, 0, 17, 8],
        [i64::MAX, 0, 8, 8],
    ] {
        assert_eq!(unit_rect(rect(x, y, w, h), 16, 8), None);
    }
}
#[test]
fn testAPictureIsEnlargedByWholePixels() {
    let pixels = Pixels::new([3, 1], vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3]).unwrap();
    let columns = |part, w, flip| {
        pixels.scaled(part, [w, 2], flip).map(|p| {
            p.bytes()
                .chunks_exact(4)
                .take(w as usize)
                .map(|x| x[0])
                .collect::<Vec<_>>()
        })
    };
    let whole = rect(0, 0, 3, 1);
    assert_eq!(columns(whole, 6, false), Some(vec![1, 1, 2, 2, 3, 3]));
    assert_eq!(columns(whole, 6, true), Some(vec![3, 3, 2, 2, 1, 1]));
    assert_eq!(columns(whole, 4, false), Some(vec![1, 2, 2, 3]));
    assert_eq!(columns(rect(1, 0, 2, 1), 4, false), Some(vec![2, 2, 3, 3]));
    assert_eq!(columns(rect(2, 0, 2, 1), 4, false), None);
    assert_eq!(columns(whole, 0, false), None);
    assert_eq!(Pixels::new([2, 2], vec![0]), None);
    assert_eq!(columns(whole, i64::MAX, false), None);
}
#[test]
fn testTilesKeepTheirTurnsOrderAndOpacityAtEverySize() {
    let r = [255, 0, 0, 255];
    let g = [0, 255, 0, 255];
    let b = [0, 0, 255, 255];
    let w = [255; 4];
    let atlas = Pixels::new([4, 2], [r, g, w, [0; 4], b, w, [0; 4], [0; 4]].concat());
    let m = Tilemap {
        width: 8,
        height: 1,
        tile_width: 2,
        tile_height: 2,
        tilesets: vec![Tileset {
            tile_width: 2,
            tile_height: 2,
            columns: 2,
            tile_count: 2,
            ..Default::default()
        }],
        layers: vec![
            TileLayer {
                width: 8,
                height: 1,
                gids: (0..8)
                    .map(|t| 1 | (t & 1) << 31 | (t & 2) << 29 | (t & 4) << 27)
                    .collect(),
                ..Default::default()
            },
            TileLayer {
                width: 8,
                height: 1,
                gids: vec![2; 8],
                opacity: 0.5,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut pic = Picture {
        map: &m,
        draw: None,
        atlases: &[atlas],
    };
    assert_eq!(pic.chunk_size(), Some([32, 32]));
    let whole = rect(0, 0, 32, 32);
    let native = pic.pixels(0, whole, [32, 32]).unwrap();
    let texel =
        |x: usize, y: usize| native.bytes()[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4].to_vec();
    for (i, face) in [
        [r, g, b, w],
        [g, r, w, b],
        [b, w, r, g],
        [w, b, g, r],
        [r, b, g, w],
        [b, r, w, g],
        [g, w, r, b],
        [w, g, b, r],
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(texel(2 * i, 0), face[0].map(|c| c.max(128)));
        assert_eq!(
            [texel(2 * i + 1, 0), texel(2 * i, 1), texel(2 * i + 1, 1)],
            face[1..]
        );
    }
    assert_eq!(texel(16, 0), [0; 4]);
    assert_eq!(texel(0, 2), [0; 4]);
    for (part, size) in [
        (whole, [96, 64]),
        (whole, [47, 71]),
        (rect(0, 0, 16, 2), [9, 1]),
        (rect(3, 0, 10, 2), [33, 7]),
        (rect(5, 1, 1, 1), [4, 4]),
    ] {
        assert_eq!(pic.pixels(0, part, size), native.scaled(part, size, false));
    }
    assert_eq!(pic.pixels(0, rect(0, 8, 32, 8), [32, 8]), None);
    pic.atlases = &[None];
    assert_eq!(pic.pixels(0, whole, [32, 32]), None);
}
#[test]
fn testALargePictureIsDrawnInTexelsAndThenEnlarged() {
    let mut state = 11u64;
    let mut next = |n: i64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as i64 % n
    };
    for round in 0..18 {
        let (w, h) = [(2, 3), (3, 2), (4, 4)][round % 3];
        let sets: Vec<_> = [(1, w, h), (7, w + 2, h + 3)]
            .into_iter()
            .map(|(first_gid, tile_width, tile_height)| Tileset {
                first_gid,
                tile_width,
                tile_height,
                columns: 6,
                tile_count: 6,
                ..Default::default()
            })
            .collect();
        let atlases: Vec<_> = sets
            .iter()
            .map(|s| {
                Pixels::new(
                    [6 * s.tile_width, s.tile_height],
                    (0..6 * s.tile_width * s.tile_height)
                        .flat_map(|_| {
                            let a = [0, 255, 255, 128 + next(128)][next(4) as usize];
                            [
                                next(a + 1) as u8,
                                next(a + 1) as u8,
                                next(a + 1) as u8,
                                a as u8,
                            ]
                        })
                        .collect(),
                )
            })
            .collect();
        let layers = (0..3)
            .map(|_| TileLayer {
                width: 20,
                height: 18,
                gids: (0..360)
                    .map(|_| {
                        if next(3) == 0 {
                            0
                        } else {
                            (next(12) + 1) as u32 | (next(8) as u32) << 29
                        }
                    })
                    .collect(),
                opacity: [1., 0.5, 0.2, 0.][next(4) as usize],
                ..Default::default()
            })
            .collect();
        let m = Tilemap {
            width: 20,
            height: 18,
            tile_width: w,
            tile_height: h,
            tilesets: sets,
            layers,
            ..Default::default()
        };
        let pic = Picture {
            map: &m,
            draw: None,
            atlases: &atlases,
        };
        let k = next(4) as usize;
        let [w, h] = pic.chunk_size().unwrap();
        let whole = rect(0, 0, w, h);
        let (x, y) = (next(w), next(h));
        let native = pic.pixels(k, whole, [w, h]);
        for p in [whole, rect(x, y, next(w - x) + 1, next(h - y) + 1)] {
            for size in [
                [p.width, p.height],
                [2 * p.width, 3 * p.height],
                [next(90) + 1, next(90) + 1],
                [1, 2 * p.height + 1],
                [2 * p.width + 1, 1],
            ] {
                let nearest = native
                    .as_ref()
                    .and_then(|n| n.scaled(p, size, false))
                    .filter(|s| s.bytes().iter().any(|&x| x != 0));
                assert_eq!(pic.pixels(k, p, size), nearest);
                assert!(
                    pic.drawn(k, p, size).map_or(0, |s| s.bytes().len() / 4)
                        < (2 * p.width * p.height) as usize
                );
            }
        }
    }
}
#[test]
fn negativeViewportSizeUsesStandardizedEdges() {
    let map = Tilemap {
        width: 100,
        height: 100,
        tile_width: 1,
        tile_height: 1,
        ..Default::default()
    };
    let layout = Layout::new(&map, [0.; 2], 1.).unwrap();
    assert_eq!(layout.chunks([50., 50., -15., -1.]), Some([1, 2, 3, 3]));
    assert_eq!(layout.chunks([50., 50., -100., 20.]), Some([0, 2, 3, 4]));
}
#[test]
fn a_tile_larger_than_the_grid_is_drawn_whole_across_chunks() {
    let mut gids = vec![0; 32 * 32];
    gids[16 * 32 + 15] = 1;
    let map = Tilemap {
        width: 32,
        height: 32,
        tile_width: 2,
        tile_height: 2,
        tilesets: vec![Tileset { first_gid: 1, tile_width: 4, tile_height: 6, columns: 1, tile_count: 1, image_width: 4, image_height: 6, ..Default::default() }],
        layers: vec![TileLayer { width: 32, height: 32, gids, visible: true, opacity: 1., ..Default::default() }],
        ..Default::default()
    };
    let atlases = [Pixels::new([4, 6], vec![255; 4 * 6 * 4])];
    let picture = Picture { map: &map, draw: None, atlases: &atlases };
    let drawn: Vec<usize> = (0..4)
        .map(|chunk| {
            picture
                .pixels(chunk, rect(0, 0, 32, 32), [32, 32])
                .map_or(0, |image| image.bytes().chunks(4).filter(|texel| texel[3] == 255).count())
        })
        .collect();
    assert_eq!(drawn, [8, 8, 4, 4]);

    let mut tiles = Tiles::new(map, Options::default(), false).unwrap();
    let view = [0., 0., 64., 64.];
    tiles.cull(view, Trust::App);
    assert!(tiles.edit([31., 33.], None, 0));
    let redrawn: Vec<usize> = tiles
        .cull(view, Trust::App)
        .iter()
        .filter_map(|action| match action {
            Action::Draw(chunk) => Some(chunk.index),
            _ => None,
        })
        .collect();
    assert_eq!(redrawn, [0, 1, 2, 3]);
}
