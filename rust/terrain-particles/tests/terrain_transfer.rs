#![forbid(unsafe_code)]

use loom_terrain_particles::{Mesh, Vertex};

#[test]
fn terrain_uploads_recompute_invalid_bounds_from_valid_geometry() {
    let points = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
    let mut mesh = Mesh {
        vertices: points
            .map(|position| Vertex::from_packed(position, 0, u32::MAX))
            .into(),
        indices: vec![0, 1, 2],
        lo: [0.; 3],
        hi: [1., 1., 0.],
    };
    assert!(mesh.is_valid_for_upload());
    for (index, value) in [
        (0, f32::NAN),
        (0, f32::NEG_INFINITY),
        (4, f32::INFINITY),
        (5, -1.),
    ] {
        if index < 3 {
            mesh.lo[index] = value;
        } else {
            mesh.hi[index - 3] = value;
        }
        mesh.compute_bounds();
        assert_eq!((mesh.lo, mesh.hi), ([0.; 3], [1., 1., 0.]));
        assert_eq!(mesh.indices, [0, 1, 2]);
        assert!(mesh.is_valid_for_upload());
    }
}

#[test]
fn release_build_times_for_every_terrain_size_and_style() {
    use loom_terrain_particles::{
        terrain::{ColorStop, Grid, GridParams, Noise},
        tiles::{BlockEntry, SMOOTH_WORD_COUNT, Tile, TileScratch},
    };
    use std::time::{Duration, Instant};
    if std::env::var_os("LOOM_TERRAIN_BENCH").is_none() {
        return;
    }
    let stops = [(0., 0xff447d3a), (4., 0xff8b8b8b), (5.5, 0xffffffff)]
        .map(|(height, color)| ColorStop { height, color });
    for (trust, n) in [("untrusted", 128), ("user", 256), ("app", 512)] {
        for blocks in [false, true] {
            let start = Instant::now();
            let noise = Noise {
                seed: 7,
                amplitude: 6.,
                scale: 24.,
                octaves: 4,
            };
            let mut heights = vec![0.; (n + 1) * (n + 1)];
            noise.heights(n, n, 0.5, &mut heights).unwrap();
            let grid = Grid::new(
                GridParams {
                    width: n,
                    depth: n,
                    cell: 0.5,
                    step: 0.5,
                    blocks,
                    stops: &stops,
                    steep: None,
                },
                &heights,
            )
            .unwrap();
            let preparation = start.elapsed();
            let mut durations = vec![];
            let mut triangles = 0;
            let mut scratch = TileScratch::default();
            for chunk in 0..grid.chunk_count() {
                let start = Instant::now();
                let tile = Tile::new(&grid, chunk).unwrap();
                let mut words = Vec::new();
                let entry = if tile.full_smooth() {
                    words.reserve(SMOOTH_WORD_COUNT);
                    tile.append_smooth(&mut scratch, &mut words).unwrap()
                } else {
                    match tile
                        .block_entry(&mut scratch, &mut words, &mut Mesh::default())
                        .unwrap()
                    {
                        BlockEntry::Mesh(entry) | BlockEntry::Packed(entry) => entry,
                    }
                };
                triangles += entry.triangles;
                std::hint::black_box(&words);
                durations.push(start.elapsed());
            }
            let ms = |d: Duration| d.as_secs_f64() * 1000.;
            let style = if blocks { "blocks" } else { "smooth" };
            println!(
                "terrain-mesh {trust} {style} heightsMs {} triangles {triangles} totalMs {} maxChunkMs {}",
                ms(preparation),
                ms(durations.iter().sum()),
                ms(*durations.iter().max().unwrap())
            );
        }
    }
}
