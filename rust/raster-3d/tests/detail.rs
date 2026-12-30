#![forbid(unsafe_code)]

use loom_raster_3d::{
    Emitter, Error, Glyph, GlyphMaterial, GrassBlade, GrassField, IDENTITY, Instance, LiveGlyphs, Mesh, Panel,
    ParticleCard, Renderer, Scene, Surface, Texture, Vertex, Water,
};

fn mask() -> Glyph {
    let alpha: Vec<u8> = (0..40 * 64).map(|i| if i % 40 < 20 { 255 } else { 0 }).collect();
    Glyph::card(&alpha, false).expect("half mask")
}

#[test]
fn glyph_levels_reject_nonfinite_samples_and_keep_small_strokes() {
    assert!(matches!(Glyph::new(&[255; 10]), Err(Error::InvalidTexture)));
    assert!(Glyph::card(&[0; 40 * 64], true).is_none());
    let mask = mask();
    assert_eq!(mask.ink([0.12, 0.75], [0.; 2], [0.; 2]), 1.);
    assert_eq!(mask.ink([0.75, 0.5], [0.; 2], [0.; 2]), 0.);
    let distant = mask.ink([0.75, 0.5], [10., 0.], [0., 10.]);
    assert!((0.5..1.).contains(&distant));
    for value in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 1e30] {
        assert_eq!(mask.ink([0.12, 0.4], [value, 0.], [0.; 2]), 0.);
    }
}

fn spark(z: f32) -> Emitter {
    Emitter {
        sprite: Texture::sprite(1, 1, vec![0, 128, 0, 128]).expect("sprite"),
        place: [0., 0., z, 0.45],
        motion: [0.; 4],
        color: [1.; 4],
        extra: [0., 1., 1., 0.],
        additive: false,
        facing: None,
    }
}

#[test]
fn panel_depth_only_covers_visible_texels() {
    let mut scene = Scene::default();
    scene.view.background = 0xffff_0000;
    let mut panel = Panel::new(Texture::new(2, 1, vec![0, 0, 0, 0, 128, 0, 0, 128]).expect("panel"));
    panel.world[3][2] = 0.4;
    panel.ascii_style = 5;
    scene.detail.panels.push(panel);
    scene.detail.emitters.push(spark(0.6));
    let mut renderer = Renderer::default();
    let left = 48 * 96 + 32;
    let right = 48 * 96 + 64;
    for lanes in [1, 6] {
        renderer.set_lanes(lanes);
        let image = renderer.draw(&scene, 96, 96).expect("panel and spark");
        let pixels = image.pixels.as_chunks::<4>().0;
        assert_eq!(pixels[left], [0, 128, 127, 255]);
        assert_eq!(pixels[right], [128, 0, 127, 255]);
    }
    scene.detail.emitters[0].place[2] = 0.2;
    let image = renderer.draw(&scene, 96, 96).expect("near spark");
    assert_eq!(image.pixels.as_chunks::<4>().0[right], [64, 128, 63, 255]);
    scene.view.ascii = true;
    let image = renderer.draw(&scene, 96, 96).expect("panel style");
    assert_eq!(image.depth[left], 1.);
    assert_eq!(image.depth[right], 0.4);
    assert_eq!(image.info[right][1], 5);
}

#[test]
fn particles_and_blades_share_the_depth_of_their_ink() {
    let mut scene = Scene::default();
    scene.view.eye = [0., 0., 5.];
    scene.detail.masks.resize(67, None);
    scene.detail.masks[65] = Some(mask());
    scene.detail.masks[66] = Glyph::card(&[255; 2560], false);
    scene.detail.particles.push(ParticleCard {
        centre: [0., 0., 0.75],
        across: [1.2, 0., 0.],
        along: [0., 1.3, 0.],
        color: [1., 0., 0.],
        code: 66,
        lit: false,
        narrow: false,
    });
    let blade = GrassBlade { root: [0., -0.6, 0.25], height: 1.2, color: 0xff00_ff00, glyph: 65 };
    scene.detail.grass.push(GrassField { blades: vec![blade], ascii_style: 2, ..GrassField::default() });
    let mut renderer = Renderer::default();
    let left = 56 * 96 + 40;
    let right = 56 * 96 + 56;
    for ascii in [false, true] {
        scene.view.ascii = ascii;
        renderer.set_lanes(1);
        let first = renderer.draw(&scene, 96, 112).expect("cards").pixels.to_vec();
        renderer.set_lanes(6);
        let image = renderer.draw(&scene, 96, 112).expect("parallel cards");
        assert_eq!(image.pixels, first);
        let pixels = image.pixels.as_chunks::<4>().0;
        assert!(pixels[left][1] > 0 && pixels[left][0] == 0);
        assert!(pixels[right][0] > 0 && pixels[right][1] == 0);
        if ascii {
            assert!(image.depth[left] < image.depth[right]);
            assert_eq!(image.info[left][1], 2);
            assert_eq!(image.info[right][1], 0);
        }
        assert!(renderer.animates_grass());
    }
    scene.detail.limits.grass = 0;
    let image = renderer.draw(&scene, 96, 112).expect("field over budget");
    assert_eq!(image.depth[left], 0.75);
    assert!(!renderer.animates_grass());
    renderer.release();
    assert_eq!(renderer.bytes(), 0);
}

#[test]
fn ripples_follow_the_source_and_rain_uses_the_wrapped_clock() {
    let mut water = Water { ripples: vec![[0.; 2]], rain: 0. };
    let p = [std::f32::consts::PI / 40., 0.];
    let crest = water.waves(p, 0., 0., 0.);
    assert!(crest > 0.8);
    water.ripples[0][0] = 1.;
    assert!(water.waves(p, 0., 0., 0.) < 0.1);
    let moved = [p[0] + 1., 0.];
    assert!((water.waves(moved, 0., 0., 0.) - crest).abs() < 0.001);
    water.ripples.clear();
    assert_eq!(water.waves(moved, 0., 0., 0.), 0.);
    let scan = |water: &Water, time| {
        (0..512)
            .map(|i| water.waves([(i % 32) as f32 * 0.07, (i / 32) as f32 * 0.07], time, 0., 0.))
            .collect::<Vec<_>>()
    };
    assert_eq!(scan(&water, 0.), [0.; 512]);
    water.rain = 1.;
    let wet = scan(&water, 0.);
    assert!(wet.iter().any(|&value| value > 0.1));
    assert_eq!(scan(&water, 0.), wet);
    assert_ne!(scan(&water, 0.25), wet);
    assert_eq!(scan(&water, 0.25), scan(&water, 4096.25));
}

#[test]
fn every_lane_reads_the_same_live_letters_and_weather() {
    let mut scene = Scene::default();
    scene.detail.letters = vec![None; 256];
    for code in b"ABCD" {
        let noise = |i: usize| ((i * i * usize::from(*code)) >> 5) as u8;
        scene.detail.letters[usize::from(*code)] = Glyph::card(&(0..40 * 64).map(noise).collect::<Vec<_>>(), false);
    }
    scene.detail.glyphs = vec![GlyphMaterial {
        codes: b"ABCD".to_vec(),
        cell: [0.1, 0.15],
        fill: 0.2,
        grain: 0.6,
        sparse: 0.3,
        ink: 1.,
        live: LiveGlyphs { rate: 3., wind: 2., ..LiveGlyphs::default() },
        ..GlyphMaterial::default()
    }];
    let vertex = |position| Vertex { position, normal: [0., 0.6, 0.8], color: u32::MAX, uv: [0.; 2] };
    let corners = [[-1., -1., 0.5], [1., -1., 0.4], [1., 1., 0.6], [-1., 1., 0.5]].map(vertex);
    scene.instances.push(Instance {
        mesh: Mesh::new(corners.to_vec(), vec![0, 1, 2, 0, 2, 3]).expect("square"),
        transform: IDENTITY,
        color: u32::MAX,
        surface: Surface { glyph: Some(0), ..Surface::new(1, 0, 0) },
    });
    scene.view.eye = [0., 0., 3.];
    let mut renderer = Renderer::default();
    let mut shot = |scene: &Scene, lanes| {
        renderer.set_lanes(lanes);
        renderer.draw(scene, 96, 112).expect("letters").pixels.to_vec()
    };
    (scene.detail.time, scene.detail.frost, scene.detail.wetness) = (1.7, 0.4, 0.7);
    let wet = shot(&scene, 1);
    let colors: std::collections::HashSet<_> = wet.as_chunks::<4>().0.iter().collect();
    assert!(colors.len() > 100, "{}", colors.len());
    for lanes in [2, 6] {
        assert!(shot(&scene, lanes) == wet, "{lanes} lanes");
    }
    (scene.detail.frost, scene.detail.wetness) = (0., 0.);
    let dry = shot(&scene, 6);
    assert!(shot(&scene, 1) == dry);
    for (frost, wetness) in [(0.4, 0.), (0., 0.7)] {
        (scene.detail.frost, scene.detail.wetness) = (frost, wetness);
        let part = shot(&scene, 6);
        assert!(part != dry && part != wet);
    }
    let sun = std::mem::take(&mut scene.view.light.sun);
    let damp = shot(&scene, 6);
    scene.detail.wetness = 0.;
    assert!(shot(&scene, 6) != damp);
    scene.view.light.sun = sun;
    let live = LiveGlyphs::default();
    for live in [LiveGlyphs { rate: 3., ..live }, LiveGlyphs { wind: 2., ..live }] {
        scene.detail.glyphs[0].live = live;
        let [before, after] = [1.7, 2.1].map(|time| {
            scene.detail.time = time;
            shot(&scene, 6)
        });
        assert!(before != after);
    }
}

#[test]
fn malformed_details_cannot_occlude_or_poison_the_next_frame() {
    let mut scene = Scene::default();
    scene.view.background = 0xff12_3456;
    scene.detail.masks.resize(66, None);
    scene.detail.masks[65] = Glyph::card(&[255; 2560], false);
    scene.detail.particles.push(ParticleCard {
        centre: [0., 0., 0.1],
        across: [1., 0., 0.],
        along: [0., 1., 0.],
        color: [1., f32::NAN, 0.],
        code: 65,
        lit: false,
        narrow: false,
    });
    let mut panel = Panel::new(Texture::new(1, 1, vec![255; 4]).expect("picture"));
    panel.world[3][2] = 0.2;
    panel.shade = f32::NAN;
    scene.detail.panels.push(panel);
    let mut invalid = spark(0.3);
    invalid.extra[1] = 0.;
    scene.detail.emitters.push(invalid);
    scene.detail.emitters.push(Emitter { facing: Some([f32::INFINITY; 3]), ..spark(0.3) });
    let mut renderer = Renderer::default();
    let expected = scene.view.background.to_le_bytes();
    for ascii in [false, true] {
        scene.view.ascii = ascii;
        let image = renderer.draw(&scene, 64, 48).expect("invalid inputs");
        assert!(image.pixels.as_chunks::<4>().0.iter().all(|p| p == &expected));
        assert!(image.depth.iter().all(|&z| z == 1.));
    }
    scene.detail.masks.resize(769, None);
    assert!(matches!(renderer.draw(&scene, 64, 48), Err(Error::Limit)));
    scene.detail.masks.truncate(66);
    scene.detail.panels[0].shade = 0.;
    let image = renderer.draw(&scene, 64, 48).expect("recovered");
    assert_eq!(image.depth[24 * 64 + 32], 0.2);
}

#[test]
fn water_rejects_nonfinite_parameters() {
    let water = Water { rain: 1., ripples: vec![[1., 2.]] };
    for value in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        assert_eq!(water.waves([value, 0.], 1., 1., 1.), 0.);
        assert_eq!(water.waves([0.; 2], f64::from(value), 1., 1.), 0.);
        assert_eq!(water.waves([0.; 2], 1., value, 1.), 0.);
        assert_eq!(water.waves([0.; 2], 1., 1., value), 0.);
    }
}

#[test]
fn placed_layers_composite_behind_and_in_front_before_vignette() {
    use loom_raster_3d::SpriteLayer;
    let mut scene = Scene::default();
    scene.view.background = 0x8000_00ff;
    scene.detail.sprites_behind = Some(SpriteLayer::Pixels(vec![[0., 0., 1., 1.]; 2].into()));
    scene.detail.sprites_in_front = Some(SpriteLayer::Sparse(vec![(1, [0., 1., 0., 1.])].into()));
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, 2, 1).expect("layers");
    assert_eq!(image.pixels, [128, 0, 127, 255, 0, 255, 0, 255]);
    scene.detail.sprites_in_front = Some(SpriteLayer::Sparse(vec![(2, [1.; 4])].into()));
    assert!(renderer.draw(&scene, 2, 1).is_err());
    scene.view.ascii = true;
    assert_eq!(renderer.draw(&scene, 2, 1).expect("ASCII").pixels, [128, 0, 0, 255, 128, 0, 0, 255]);
}

#[test]
fn panel_shade_and_bevel_follow_the_swift_limits() {
    let mut scene = Scene::default();
    let mut panel = Panel::new(Texture::new(1, 1, vec![220, 100, 50, 255]).expect("panel"));
    panel.world[3][2] = 0.4;
    panel.lit = true;
    let mut renderer = Renderer::default();
    for (value, shade) in [(f32::NAN, 0.), (f32::INFINITY, 1.), (f32::NEG_INFINITY, 0.)] {
        let normalized = panel.clone().with_shade(value);
        assert_eq!(normalized.shade, shade);
        scene.detail.panels = vec![normalized];
        let expected = renderer.draw(&scene, 16, 16).expect("normalized").pixels.to_vec();
        assert!(expected.iter().any(|&v| v != 0));
        if !value.is_nan() {
            scene.detail.panels[0].shade = value;
            assert_eq!(renderer.draw(&scene, 16, 16).expect("infinity").pixels, expected);
        }
        scene.detail.panels[0].bevel = value;
        let image = renderer.draw(&scene, 16, 16).expect("bevel");
        assert!(image.pixels.iter().any(|&v| v != 0));
        if value != f32::INFINITY {
            assert_eq!(image.pixels, expected);
        }
    }
}

fn quad_box(size: [f32; 3], pos: [f32; 3], color: u32, ascii_style: u8, ascii_set: u8) -> Instance {
    let [hx, hy, hz] = [size[0] * 0.5, size[1] * 0.5, size[2] * 0.5];
    let z = pos[2] + hz;
    let corners = [
        [pos[0] - hx, pos[1] - hy, z],
        [pos[0] + hx, pos[1] - hy, z],
        [pos[0] + hx, pos[1] + hy, z],
        [pos[0] - hx, pos[1] + hy, z],
    ];
    let verts: Vec<Vertex> = corners
        .into_iter()
        .map(|position| Vertex {
            position,
            normal: [0., 0., 1.],
            color: u32::MAX,
            uv: [0.; 2],
        })
        .collect();
    Instance {
        mesh: Mesh::new(verts, vec![0, 1, 2, 0, 2, 3]).expect("quad"),
        transform: IDENTITY,
        color,
        surface: Surface {
            ascii_style,
            ascii_set,
            ..Surface::new(0, 0, 0)
        },
    }
}

#[test]
fn ascii_grass_only_replaces_depth_and_style_of_visible_ink() {
    let mut scene = Scene::default();
    scene.view.eye = [0., 0., 8.];
    scene.view.view_proj = [
        [0.5, 0., 0., 0.],
        [0., 0.5, 0., 0.],
        [0., 0., -1. / 16., 0.],
        [0., 0., 7. / 16., 1.],
    ];
    scene.view.ascii = true;
    scene.view.background = 0xff00_0000;
    scene.view.light.ambient = [1.; 3];
    scene.view.light.sun = [0.; 3];
    scene.instances.push(quad_box([3., 3., 0.2], [0., 0., -1.], 0xff00_00ff, 1, 1));
    scene.instances.push(quad_box([1., 0.3, 0.2], [0., 0.45, 2.], 0xffff_0000, 4, 0));
    scene.detail.masks.resize(66, None);
    scene.detail.masks[65] = Some(mask());
    scene.detail.grass.push(GrassField {
        blades: vec![GrassBlade {
            root: [0., -0.5, 0.],
            height: 1.,
            color: 0xff00_ff00,
            glyph: 65,
        }],
        sway: 0.,
        ascii_style: 2,
        ascii_set: 2,
        ..GrassField::default()
    });
    let water_set = scene.ascii_sets.index_node([1., 0.5, 0., 1.], [0.; 4]);
    let grass_set = scene
        .ascii_sets
        .index_node([0.75, 0.25, 1., 1.], [0.866_439_64, -0.233_887_57, 0.179_498_48, 0.5]);
    assert_eq!((water_set, grass_set), (1, 2));
    let mut renderer = Renderer::default();
    let image = renderer.draw(&scene, 96, 96).expect("ascii grass");
    let front = 37 * 96 + 43;
    let ink = 48 * 96 + 43;
    let gap = 48 * 96 + 53;
    assert_eq!(image.pixels[front * 4 + 2], 255);
    assert!(image.pixels[ink * 4 + 1] > 120);
    assert_eq!(image.pixels[gap * 4], 255);
    assert!(image.depth[front] < image.depth[ink]);
    let height_above_root = 0.5_f32 - 0.5 * 4. / 96.;
    let z = -height_above_root * 0.5 / 8.0_f32.hypot(0.5);
    assert!((image.depth[ink] - (8. - z - 1.) / 16.).abs() < 1e-4);
    assert!(image.depth[gap] > image.depth[ink]);
    assert_eq!(image.info[front][1], 4);
    assert_eq!(image.info[ink], [128, 2, 2, 230]);
    assert_eq!(image.info[gap][1], 1);
    assert_eq!(image.info[gap][2], 1);
    assert_eq!(image.sets[2], [0.75, 0.25, 1., 1.]);
    assert_eq!(image.tints[2][3], 0.5);
}

#[test]
fn grass_blade_tip_bends_away_from_pusher() {
    let mut scene = Scene::default();
    scene.view.eye = [0., 0., 10.];
    scene.view.view_proj = [
        [0.5, 0., 0., 0.],
        [0., 0.5, 0., 0.],
        [0., 0., -1. / 100., 0.],
        [0., 0., 0.1, 1.],
    ];
    scene.view.background = 0xff00_0000;
    scene.view.light.ambient = [1.; 3];
    scene.view.light.sun = [0.; 3];
    scene.detail.masks.resize(66, None);
    scene.detail.masks[65] = Glyph::card(&[255; 40 * 64], false);
    scene.detail.grass.push(GrassField {
        blades: vec![GrassBlade {
            root: [0., -0.5, 0.],
            height: 1.,
            color: 0xff00_ff00,
            glyph: 65,
        }],
        sway: 0.,
        ..GrassField::default()
    });
    let mut renderer = Renderer::default();
    let pixel = |pixels: &[u8], x: usize, y: usize| -> [u8; 3] {
        let i = (y * 96 + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };

    scene.detail.pushers = vec![[-0.1, 0., 1.]];
    let right = renderer.draw(&scene, 96, 96).expect("push right").pixels.to_vec();
    assert!(pixel(&right, 48, 58)[1] > 0);
    assert!(pixel(&right, 66, 45)[1] > 0);
    assert_eq!(pixel(&right, 29, 45), [0, 0, 0]);

    scene.detail.pushers = vec![[0.1, 0., 1.]];
    let left = renderer.draw(&scene, 96, 96).expect("push left").pixels.to_vec();
    assert!(pixel(&left, 48, 58)[1] > 0);
    assert!(pixel(&left, 29, 45)[1] > 0);
    assert_eq!(pixel(&left, 66, 45), [0, 0, 0]);
    assert!(!renderer.animates_grass());
}

#[test]
fn grass_budget_is_shared_across_visible_fields() {
    use loom_raster_3d::DetailLimits;

    let mut scene = Scene::default();
    scene.view.eye = [0., 0., 10.];
    scene.view.view_proj = [
        [0.5, 0., 0., 0.],
        [0., 0.5, 0., 0.],
        [0., 0., -1. / 100., 0.],
        [0., 0., 0.1, 1.],
    ];
    scene.view.background = 0xff00_0000;
    scene.view.light.ambient = [1.; 3];
    scene.view.light.sun = [0.; 3];
    scene.detail.limits = DetailLimits::USER;
    scene.detail.masks.resize(99, None);
    scene.detail.masks[b'b' as usize] = Glyph::card(&[255; 40 * 64], false);
    let huge = GrassField {
        blades: vec![
            GrassBlade {
                root: [0., 0., 0.],
                height: 0.35,
                color: 0xff00_ff00,
                glyph: u32::from(b'a'),
            };
            80_000
        ],
        sway: 1.,
        ..GrassField::default()
    };
    let small = GrassField {
        blades: vec![GrassBlade {
            root: [0., -0.5, 0.],
            height: 1.,
            color: 0xff00_ff00,
            glyph: u32::from(b'b'),
        }],
        sway: 1.,
        ..GrassField::default()
    };
    scene.detail.grass = vec![huge, small.clone()];
    let mut renderer = Renderer::default();
    let hidden = renderer.draw(&scene, 96, 96).expect("budget full");
    let center = (48 * 96 + 48) * 4;
    assert_eq!(&hidden.pixels[center..center + 3], &[0, 0, 0]);
    assert!(!renderer.animates_grass());

    scene.detail.grass = vec![small];
    let shown = renderer.draw(&scene, 96, 96).expect("budget freed");
    assert!(shown.pixels[center + 1] > 0);
    assert!(renderer.animates_grass());

    let blade = |x, z, color| GrassBlade { root: [x, -1., z], height: 2., color, glyph: u32::from(b'b') };
    let field = |blades| GrassField { blades, ..GrassField::default() };
    let spot = |i: u32| blade((i % 30) as f32 * 0.13 - 1.9, i as f32 * 0.01, 0xff00_0000 | i << 8 | (255 - i));
    let meadow = field((0..200).map(spot).collect());
    scene.detail.grass = vec![meadow.clone()];
    let alone = renderer.draw(&scene, 96, 96).expect("a full meadow").pixels.to_vec();
    for is_dust in [false, true] {
        let small = GrassField { is_dust, ..field(vec![blade(50., 0., 0)]) };
        scene.detail.grass = vec![meadow.clone(), small];
        let beside = renderer.draw(&scene, 96, 96).expect("a blade beside it");
        assert_eq!(beside.pixels == alone, is_dust, "only dust leaves a meadow what it does not draw");
    }
}

