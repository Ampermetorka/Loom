mod random;
mod swift;

use loom_ascii_3d::{Config, Frame, Grid, MAX_FINE_RECTS};
use random::Random;
use swift::Swift;

#[test]
fn clamp_numeric_settings_and_keep_fog_ordered() {
    let c = Config {
        cell: [1., 100.],
        stars: 1.,
        exposure: f32::NAN,
        levels: 255,
        fog: Some([20., 10.]),
        palette: &[7; 20],
        outline: 1.5,
        ..Config::default()
    }
    .normalized();
    assert_eq!(c.cell, [4., 48.]);
    assert_eq!(c.stars, 0.25);
    assert_eq!(c.exposure, 1.);
    assert_eq!(c.levels, 64);
    assert!(c.animates_without_nodes());
    assert_eq!(c.fog, Some([20., 20.01]));
    assert_eq!(c.palette.len(), 16);
    assert_eq!(c.outline, 1.);
}

#[test]
fn desktop_limits_allow_tall_and_small_cells() {
    let mut config = Config::default();
    assert_eq!(Grid::desktop([16384; 2], 1., &config, 1 << 18), None);
    assert_eq!(Grid::desktop([usize::MAX; 2], 1., &config, usize::MAX), None);
    assert_eq!(Grid::desktop([128; 2], f32::NAN, &config, usize::MAX), None);
    assert!(Frame { cols: usize::MAX, rows: usize::MAX, ..Frame::default() }.validate().is_err());
    for (size, scale, cell, budget) in
        [([2048, 2048], 0.01, [6., 10.], 4 << 20), ([2000, 2048], 0.5, [4., 16.], (24 << 20) - 2000 * 2048 * 4)]
    {
        config.cell = cell;
        let grid = Grid::desktop(size, scale, &config, budget).expect("fits budget");
        assert!(grid.scene[0] * grid.scene[1] * 26 + grid.size[0] * grid.size[1] * 8 <= budget);
        for (i, dim) in size.into_iter().enumerate() {
            assert!(grid.scene[i] >= grid.size[i]);
            assert!(grid.cell[i] * grid.size[i] >= dim);
        }
    }
}

#[test]
fn fine_rects_obey_the_height_area_and_count_caps() {
    let grid = Grid { cell: [8, 8], size: [256, 64], scene: [512, 512] };
    let mut inputs = [[0., 0., 0.02, 0.1]; 36];
    inputs[0] = [0., 0., f32::INFINITY, 0.1];
    inputs[1] = [0., 0., 1., 0.5];
    inputs[2] = [0., 0., 1., 0.4];
    let mut rects = [[0.; 4]; MAX_FINE_RECTS];
    assert_eq!(grid.fine_rects([2048, 512], &inputs, &mut rects), 8);
    assert_eq!(rects, [[0., 0., 7., 8.]; 8]);
}

#[test]
fn overlapping_detail_rects_share_the_parent_cell_budget() {
    let grid = Grid { cell: [8, 8], size: [256, 64], scene: [512, 512] };
    let inputs = [
        [0., 0., 0.375, 0.375],
        [0.125, 0., 0.5, 0.375],
        [0.25, 0., 0.375, 0.375],
        [0.875, 0., 1., 0.375],
        [0., 0.5, 0.125, 0.875],
    ];
    let mut rects = [[0.; 4]; MAX_FINE_RECTS];
    let region = grid.fine_region([2048, 512], &inputs, 3, &mut rects);
    assert_eq!(region.count, 4);
    assert_eq!(region.cells, (129 + 33) * 25);
    assert_eq!(rects[1], [31., 0., 129., 25.]);
    assert_eq!(rects[3], [223., 0., 256., 25.]);
}

#[test]
fn lower_bounds_replace_negative_zero() {
    let c =
        Config { glow: -0., hue_shift: -0., fog: Some([-0., -0.]), aerial_range: Some([-0., 0.]), ..Config::default() }
            .normalized();
    assert_eq!(c.glow.to_bits(), 0);
    assert_eq!(c.hue_shift.to_bits(), 0);
    assert_eq!(c.fog.expect("fog")[0].to_bits(), 0);
    assert_eq!(c.aerial_range.expect("aerial")[0].to_bits(), 0);
}

fn words<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    rows.as_flattened().iter().flat_map(|value| value.to_bits().to_le_bytes()).collect()
}

#[test]
fn layouts_are_the_same_as_in_swift() {
    let mut swift =
        Swift::new(include_bytes!("swift/layouts.zlib"), "d39f8946b03dd0a544263b80e981093441acbe01 [6023]\n");
    let mut random = Random(6023);
    for i in 0..1025 {
        let mut cell = [random.unit() * 48., random.unit() * 56.];
        let mut view = [1 + random.below(4096), 1 + random.below(4096)];
        let mut scale = random.unit() * 4. - 0.1;
        let mut budget = 1 << (18 + random.below(10));
        match i {
            0 => (cell, view, scale, budget) = ([6., 10.], [16384, 16384], 1., 1 << 18),
            1 => (cell, view, scale, budget) = ([6., 10.], [2048, 2048], 0.01, 4 << 20),
            2 => (cell, view, scale, budget) = ([4., 16.], [2000, 2048], 0.5, (24 << 20) - 2000 * 2048 * 4),
            3 => scale = f32::NAN,
            4 => budget = 0,
            5 => view[0] = 0,
            _ => {}
        }
        let mut values: [f32; 12] = std::array::from_fn(|_| random.unit() * 3. - 0.75);
        values[11] = random.below(128) as f32;
        if i % 5 == 1 {
            values[i % 11] = f32::NAN;
        }
        if i > 3 && i % 7 == 2 {
            cell[0] = f32::INFINITY;
        }
        let mut near = random.unit() * 200000.;
        let mut far = random.unit() * 100000.;
        if i == 1024 {
            (near, far, values) = (-0., -0., [-0.; 12]);
        }
        let [
            stars,
            hue_shift,
            shade,
            exposure,
            edge_threshold,
            glow,
            vignette,
            quiet,
            focus,
            ground_dim,
            aerial,
            levels,
        ] = values;
        let config = Config {
            cell: if i < 3 || i % 3 != 1 { cell } else { Config::scalar_cell(cell[0]) },
            stars,
            hue_shift,
            shade,
            exposure,
            edge_threshold,
            glow,
            vignette,
            quiet,
            focus,
            ground_dim,
            aerial,
            levels: levels as u8,
            fog: Some([near, far]),
            aerial_range: Some([far, near]),
            ..Config::default()
        }
        .normalized();
        let numbers = [
            config.cell,
            [config.stars, config.hue_shift],
            [config.shade, config.exposure],
            [config.edge_threshold, config.glow],
            [config.vignette, config.quiet],
            [config.focus, config.ground_dim],
            [config.aerial, f32::from(config.levels)],
            config.fog.expect("fog"),
            config.aerial_range.expect("a range"),
        ];
        swift.check(format!("layout {i}, settings"), &words(&numbers));
        let Some(grid) = Grid::desktop(view, scale, &config, budget) else {
            swift.check(format!("layout {i}, no grid"), &[]);
            continue;
        };
        let sizes = [grid.cell, grid.size, grid.scene];
        let sizes: Vec<_> = sizes.as_flattened().iter().flat_map(|&n| (n as u32).to_le_bytes()).collect();
        swift.check(format!("layout {i}, grid"), &sizes);
        swift.check(format!("layout {i}, projection"), &words(&grid.projection(view)));
        let mut places = vec![[0., 0., f32::NAN, 1.]];
        places.extend((0..35).map(|_| {
            let (x, y) = (random.unit() - 0.1, random.unit() - 0.05);
            [x, y, x + random.unit() * 0.25, y + random.unit() * 0.18]
        }));
        let mut fine = [[0.; 4]; MAX_FINE_RECTS];
        let count = grid.fine_rects(view, &places, &mut fine);
        swift.check(format!("layout {i}, divided places"), &words(&fine[..count]));
    }
    swift.finish();
}
