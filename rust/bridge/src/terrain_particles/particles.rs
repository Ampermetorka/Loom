use loom_terrain_particles::particles::Grid;

const SYSTEM_VALUES: usize = 48;
const SYSTEM_CODES: usize = 12;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Input {
    values: [f32; SYSTEM_VALUES],
    codes: [u32; SYSTEM_CODES],
}

impl Input {
    pub(crate) fn prepare(
        p: super::cloud::Config,
        count: usize,
        centre: [f32; 3],
        wind: [f32; 3],
        grid: Grid,
        heights: bool,
    ) -> Self {
        fn vector([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
            [x, y, z, w]
        }
        let span = if p.follow_camera {
            p.area[0].max(p.area[2])
        } else {
            0.
        };
        let values = [
            vector(centre, u8::from(p.follow_camera) as f32),
            vector(p.area, span),
            vector(p.velocity_low, p.drag),
            vector(p.velocity_high, 0.),
            vector(p.gravity, p.wander),
            [p.life[0], p.life[1], p.cycle[0], p.cycle[1]],
            [p.size[0], p.size[1], p.stretch, p.far_fade],
            vector(p.color_start, u8::from(p.lit) as f32),
            vector(p.color_end, p.bounce),
            [p.spin[0], p.spin[1], p.splash_size, p.splash_life],
            [
                grid.origin[0],
                grid.origin[1],
                grid.cell,
                u8::from(p.collide && heights) as f32,
            ],
            vector(wind.map(|v| v * p.wind), 0.),
        ];
        let mut codes = [0; SYSTEM_CODES];
        codes[..4].copy_from_slice(&p.glyphs.packed.0);
        codes[4..8].copy_from_slice(&p.splashes.packed.0);
        let splashes = if p.collide { p.splash_count as u32 } else { 0 };
        codes[8..].copy_from_slice(&[
            p.glyphs.count.min(16) as u32,
            count as u32,
            splashes | ((p.splashes.count.min(16) as u32) << 8),
            p.seed,
        ]);
        Self {
            values: std::array::from_fn(|i| values[i / 4][i % 4]),
            codes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_terrain_particles::particles::{self, Bounds, HEIGHT_COUNT, Spec};

    fn gpu(spec: &Spec<'_>, grid: Option<Grid>) -> ([f32; SYSTEM_VALUES], [u32; SYSTEM_CODES]) {
        fn rgba([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
            [x, y, z, w]
        }
        fn color(color: u32) -> [f32; 3] {
            [0, 8, 16].map(|shift| ((color >> shift) & 255) as f32 / 255.0)
        }
        let span = if spec.follow_camera {
            spec.area[0].max(spec.area[2])
        } else {
            0.0
        };
        let height = grid.map_or([0.0, 0.0, 1.0, 0.0], |grid| {
            [grid.origin[0], grid.origin[1], grid.cell, 1.0]
        });
        let vectors = [
            [0.0, 7.0, 0.0, f32::from(spec.follow_camera)],
            rgba(spec.area, span),
            rgba(spec.velocity_low, spec.drag),
            rgba(spec.velocity_high, 0.0),
            rgba(spec.gravity, spec.wander),
            [spec.life[0], spec.life[1], spec.cycle[0], spec.cycle[1]],
            [spec.size[0], spec.size[1], spec.stretch, spec.far_fade],
            rgba(color(spec.color_start), f32::from(spec.lit)),
            rgba(color(spec.color_end), spec.bounce),
            [
                spec.spin[0],
                spec.spin[1],
                spec.splash_size,
                spec.splash_life,
            ],
            height,
            [0.0; 4],
        ];
        let mut values = [0.0; SYSTEM_VALUES];
        for (value, input) in values.iter_mut().zip(vectors.into_iter().flatten()) {
            *value = input;
        }
        let mut codes = [0; SYSTEM_CODES];
        codes[..4].copy_from_slice(&particles::pack_glyphs(spec.glyphs));
        codes[4..8].copy_from_slice(&particles::pack_glyphs(spec.splash_glyphs));
        codes[8..].copy_from_slice(&[
            spec.glyphs.len().min(16) as u32,
            spec.count as u32,
            (spec.splash_glyphs.len().min(16) as u32) << 8 | spec.splash_count as u32,
            spec.seed,
        ]);
        (values, codes)
    }

    #[test]
    fn metal_and_card_systems_agree_on_every_word() {
        for follow_camera in [false, true] {
            for collide in [false, true] {
                let spec = Spec {
                    count: 380,
                    velocity_low: [-2., -6., 0.5],
                    velocity_high: [0., -3., 0.25],
                    life: [1., 3.5],
                    glyphs: b"abcdefghijklmnopqr",
                    splash_glyphs: b"q!",
                    color_start: 0xff00_66ff,
                    color_end: 0xffff_7700,
                    follow_camera,
                    collide,
                    splash_count: if collide { 3 } else { 0 },
                    ..Default::default()
                };
                let grid = Grid {
                    origin: [-4., 1.],
                    cell: 0.5,
                };
                let (values, codes) = gpu(&spec, collide.then_some(grid));
                let config = crate::terrain_particles::cloud::Config::new([0.; 3], spec, 0.);
                let packet = Input::prepare(
                    config,
                    spec.count,
                    [0., 7., 0.],
                    [0.; 3],
                    if collide {
                        grid
                    } else {
                        Grid {
                            origin: [0.; 2],
                            cell: 1.,
                        }
                    },
                    collide,
                );
                assert_eq!(packet.values, values);
                assert_eq!(packet.codes, codes);
            }
        }
    }

    #[test]
    fn rebuilding_a_grid_accepts_float_obstacles_and_keeps_valid_heights() {
        let grid = Grid::centered([0.0; 2], 1.0).unwrap();
        let mut samples = [1.5; HEIGHT_COUNT];
        samples[0] = 1e16;
        let obstacle = Bounds { lo: [0.0; 3], hi: [0.5, 2.5, 0.5] };
        let mut heights = [0.0; HEIGHT_COUNT];
        grid.rebuild_samples_into(&samples, [obstacle], &mut heights).unwrap();
        assert_eq!(grid.height_at(&heights, -23.5, -23.5), Ok(0.0));
        assert_eq!(grid.height_at(&heights, 0.0, 0.0), Ok(2.5));
        assert_eq!(grid.height_at(&heights, 2.0, 2.0), Ok(1.5));
        assert!(grid.rebuild_samples_into(&samples[1..], [], &mut heights).is_err());
        assert_eq!(grid.height_at(&heights, 0.0, 0.0), Ok(2.5));
    }
}
