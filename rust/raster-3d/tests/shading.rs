use loom_raster_3d::{
    Clouds, Contact, Coverage, Gloss, Glyph, GlyphMaterial, GrassBlade, GrassField, IDENTITY, Instance, Mesh, Panel,
    PointLight, Renderer, Scene, ShadowProjection, Surface, Texture, Vertex, metal,
};

const WIDTH: usize = 61;
const HEIGHT: usize = 37;

fn texture(seed: u32, opaque: bool) -> Texture {
    let mut state = seed;
    let mut rgba = Vec::new();
    for _ in 0..5 * 7 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, a] = state.to_be_bytes();
        let alpha = if opaque { 255 } else { a };
        rgba.extend([r.min(alpha), g.min(alpha), b.min(alpha), alpha]);
    }
    Texture::new(5, 7, rgba).unwrap()
}

fn card(corners: [[f32; 3]; 4], color: u32, surface: Surface) -> Instance {
    let mut vertices = Vec::new();
    for (i, position) in corners.into_iter().enumerate() {
        let normal = [0.4 - 0.3 * i as f32, 0.9, 0.2 * i as f32 - 0.7];
        let uv = [[-0.3, 0.1], [2.1, 0.2], [2.3, 1.9], [0., 1.7]][i];
        vertices.push(Vertex { position, normal, color: color ^ (i as u32 * 0x0013_2705), uv });
    }
    let mesh = Mesh::new(vertices, vec![0, 1, 2, 0, 2, 3]).unwrap();
    Instance { mesh, transform: IDENTITY, color: 0xffff_ffff, surface: Surface { culls: false, ..surface } }
}

fn overlapping(surface: &Surface) -> Scene {
    let mut scene = Scene::default();
    scene.view.eye = [0.2, 0.7, -3.];
    scene.view.view_proj[0][3] = 0.3;
    scene.view.background = 0xff20_4060;
    scene.view.light.towards_sun = [0.36, 0.8, -0.48];
    let stripes: Vec<u8> = (0..40 * 64).map(|i| if i % 40 < 24 { 255 } else { 0 }).collect();
    scene.detail.letters = vec![Glyph::card(&stripes, false); 256];
    scene.detail.glyphs = vec![GlyphMaterial::default(), GlyphMaterial { water: true, ..GlyphMaterial::default() }];
    for (i, z) in [0.3, 0.45, 0.6, 0.75].into_iter().enumerate() {
        let x = i as f32 * 0.31 - 0.8;
        let corners = [[x, -0.9, z], [x + 0.7, -0.6, z + 0.1], [x + 0.9, 0.8, z], [x - 0.2, 0.7, z - 0.1]];
        scene.instances.push(card(corners, 0xffcc_a080 - i as u32 * 0x0020_1808, surface.clone()));
    }
    scene
}

fn one_by_one(scene: &Scene) -> Vec<u8> {
    let mut renderer = Renderer::default();
    let frame = renderer.materials(scene.clone(), WIDTH, HEIGHT).unwrap();
    let mut pixels = vec![0; WIDTH * HEIGHT * 4];
    for (band, rows) in pixels.chunks_mut(WIDTH * 16 * 4).enumerate() {
        let mut owners = vec![0; rows.len()];
        frame.owners(0, band, &mut owners).unwrap();
        frame.resolve(0, band, &owners, rows).unwrap();
    }
    pixels
}

fn check(scene: &Scene, name: &str) {
    let expected = one_by_one(scene);
    let mut renderer = Renderer::default();
    for lanes in [1, 6] {
        renderer.set_lanes(lanes);
        assert_eq!(expected, renderer.draw(scene, WIDTH, HEIGHT).unwrap().pixels, "{name}, {lanes} lanes");
    }
}

#[test]
fn four_pixels_together_have_the_colors_of_single_pixels() {
    let full = Surface {
        texture: Some(texture(1, true)),
        normal_map: Some(texture(2, true)),
        normal_scale: 0.7,
        finish_map: Some(texture(3, true)),
        emission: [0.1, 0.2, 0.05],
        emission_texture: Some(texture(4, true)),
        flips_back: true,
        ..Surface::new(2, 90, 60)
    };
    let surfaces = [
        ("unlit texture", Surface { texture: full.texture.clone(), ..Surface::default() }),
        ("matte", Surface::new(1, 128, 0)),
        ("shiny", Surface::new(2, 220, 100)),
        ("normal map", Surface { finish_map: None, ..full.clone() }),
        ("finish map", Surface { normal_map: None, ..full.clone() }),
        ("cut-out", Surface { texture: Some(texture(5, false)), coverage: Coverage::Mask(0.4), ..full.clone() }),
        ("letters", Surface { glyph: Some(0), ..Surface::new(1, 128, 0) }),
        ("water", Surface { glyph: Some(1), ..Surface::new(1, 128, 0) }),
        ("all maps", full),
    ];
    for (name, surface) in surfaces {
        let mut scene = overlapping(&surface);
        check(&scene, name);
        scene.view.light.projection = Some(ShadowProjection { matrix: IDENTITY, texel: 0.002, bias: 0.001 });
        scene.view.light.shadow_ambient = 0.6;
        check(&scene, &format!("{name}, shadow"));
        for i in 0..6 {
            let place = i as f32 * 0.4 - 1.;
            let point = PointLight { position: [place, 0.5 - place, -0.4], range: 1.7, color: [0.9, 0.3, place.abs()] };
            scene.view.light.points.push(point);
            scene.view.light.contacts.push(Contact::new([place, -0.4, 0.2], [place, 0.3, 0.2], 0.15));
        }
        scene.view.light.clouds = Some(Clouds::new([0.5, 0.3, 0.4, 0.8], [0.2, 0.1]));
        scene.view.light.fog = Some([2.5, 4.5]);
        scene.view.light.fog_color = [0.7, 0.2, 0.4];
        scene.view.light.mist = 0.8;
        check(&scene, &format!("{name}, every light"));
    }
}

#[test]
fn a_flat_triangle_in_fog_is_shaded_once_and_fades_per_pixel() {
    let mut scene = overlapping(&Surface::new(1, 128, 0));
    for (i, instance) in scene.instances.iter_mut().enumerate() {
        let mut vertices = instance.mesh.vertices().to_vec();
        for v in &mut vertices {
            (v.normal, v.color) = ([0., 1., 0.], 0xff10_80c0 << i | 0xff00_0000);
        }
        instance.mesh = Mesh::new(vertices, instance.mesh.indices().to_vec()).unwrap();
    }
    scene.view.light.fog = Some([2.8, 4.]);
    scene.view.light.fog_color = [1., 0.4, 0.];
    check(&scene, "distance");
    scene.view.light.mist = 0.5;
    check(&scene, "distance and height");
    let mut dense = overlapping(&Surface::new(1, 128, 0));
    dense.view.light.fog = Some([0., 0.1]);
    dense.view.light.fog_color = [1., 0., 1.];
    let pixels = Renderer::default().draw(&dense, WIDTH, HEIGHT).unwrap().pixels.to_vec();
    let foggy = pixels.as_chunks::<4>().0.iter().filter(|p| **p == [255, 0, 255, 255]).count();
    assert!(foggy > WIDTH * HEIGHT / 3, "{foggy}");
    let mut light = scene.view.light;
    (light.fog, light.fog_color, light.mist) = (Some([1., 3.]), [1.; 3], 0.);
    assert_eq!(light.fogged([0.; 3], [0., 0.5, 1.], [0., 0., 2.]), [0.5, 0.75, 1.]);
    (light.fog, light.mist) = (None, 1.);
    let high = 0.4 * (-1.2_f32).exp();
    assert_eq!(light.fogged([0.; 3], [0.; 3], [5., 0., 5.]), [0.4; 3]);
    assert_eq!(light.fogged([0.; 3], [0.; 3], [5., 1., 5.]), [high; 3]);
}

#[test]
fn covering_the_left_columns_leaves_the_other_pixels_alone() {
    let gloss = Gloss { lit: true, texture: None, roughness: 0.4, metalness: 0.3, ..Gloss::default() };
    let textured = Surface { texture: Some(texture(6, false)), ..Surface::new(2, 60, 30) };
    let glass = Surface { coverage: Coverage::Blend, ..textured.clone() };
    let linear = Surface { linear: Some(gloss), ..textured.clone() };
    for (name, surface) in [("textured", textured), ("glass", glass), ("linear", linear)] {
        let mut scene = overlapping(&surface);
        scene.view.linear = name == "linear";
        let mut renderer = Renderer::default();
        let expected = renderer.draw(&scene, WIDTH, HEIGHT).unwrap().pixels.to_vec();
        for columns in (1..WIDTH).step_by(3) {
            let x = columns as f32 / WIDTH as f32 * 2. - 1.;
            let mut covered = scene.clone();
            let corners = [[-1., -1., 0.01], [x, -1., 0.01], [x, 1., 0.01], [-1., 1., 0.01]];
            covered.instances.insert(0, card(corners, 0xff00_0000, Surface::default()));
            let pixels = renderer.draw(&covered, WIDTH, HEIGHT).unwrap().pixels;
            for (y, (a, b)) in expected.chunks(WIDTH * 4).zip(pixels.chunks(WIDTH * 4)).enumerate() {
                assert_eq!(a[columns * 4 + 4..], b[columns * 4 + 4..], "{name}, row {y} after column {columns}");
            }
        }
    }
}

#[test]
fn leaves_look_the_same_whichever_is_drawn_first() {
    let leaf = Surface { texture: Some(texture(8, false)), coverage: Coverage::Mask(0.5), ..Surface::new(1, 128, 0) };
    let mut scene = overlapping(&leaf);
    for (i, instance) in scene.instances.iter_mut().enumerate() {
        let z = 0.2 + i as f32 * 0.1;
        let x = i as f32 * 0.17 - 0.9;
        let corners = [[x, -0.9, z], [x + 1.2, -0.8, z], [x + 1.1, 0.9, z], [x - 0.1, 0.7, z]];
        *instance = card(corners, 0xffff_a040 - i as u32 * 0x0030_2010, leaf.clone());
    }
    let mut renderer = Renderer::default();
    let near_first = renderer.draw(&scene, WIDTH, HEIGHT).unwrap().pixels.to_vec();
    scene.instances.reverse();
    assert_eq!(near_first, renderer.draw(&scene, WIDTH, HEIGHT).unwrap().pixels);
    let holes = near_first.as_chunks::<4>().0.iter().filter(|p| **p == [0x60, 0x40, 0x20, 0xff]).count();
    assert!(holes > 100 && holes < WIDTH * HEIGHT / 2, "{holes}");
    let whole = Surface { texture: Some(texture(9, true)), ..Surface::default() };
    let opaque = renderer.draw(&overlapping(&whole), WIDTH, HEIGHT).unwrap().pixels.to_vec();
    let mask = Surface { coverage: Coverage::Mask(0.5), ..whole };
    assert_eq!(opaque, renderer.draw(&overlapping(&mask), WIDTH, HEIGHT).unwrap().pixels);
}

#[test]
fn glass_mixes_every_sample_of_an_edge_pixel() {
    let rectangle = |left: f32, right: f32, z: f32, color: u32, surface: Surface| {
        let vertices = [[left, -1., z], [right, -1., z], [right, 1., z], [left, 1., z]].map(|position| Vertex {
            position,
            normal: [0., 0., 1.],
            color: u32::MAX,
            uv: [0.; 2],
        });
        let mesh = Mesh::new(vertices.into(), vec![0, 1, 2, 0, 2, 3]).unwrap();
        Instance { mesh, transform: IDENTITY, color, surface: Surface { culls: false, ..surface } }
    };
    let glass = Surface { coverage: Coverage::Blend, ..Surface::default() };
    let half = |a: [u8; 4], b: [u8; 4]| -> [u8; 4] {
        std::array::from_fn(|i| ((2 * u16::from(a[i]) + 2 * u16::from(b[i]) + 2) >> 2) as u8)
    };
    let (a, b) = ([20, 200, 60, 255], [240, 10, 130, 255]);
    let wall = |color: [u8; 4], left, right| rectangle(left, right, 0.5, u32::from_le_bytes(color), Surface::default());
    let mut scene = Scene::default();
    let mut renderer = Renderer::default();
    scene.instances = vec![wall(a, -1., 0.), wall(b, 0., 1.), rectangle(-1., 1., 0.4, 0x8010_c0f0, glass.clone())];
    let pixels = renderer.draw(&scene, 5, 1).unwrap().pixels.as_chunks::<4>().0.to_vec();
    assert!(pixels[0] != a && pixels[0] != pixels[4]);
    assert_eq!(pixels, [pixels[0], pixels[0], half(pixels[0], pixels[4]), pixels[4], pixels[4]]);
    scene.instances = vec![wall(a, -1., 1.), rectangle(-1., 0., 0.4, 0x8010_c0f0, glass)];
    let covered = renderer.draw(&scene, 5, 1).unwrap().pixels.as_chunks::<4>().0.to_vec();
    assert_eq!(covered, [pixels[0], pixels[0], half(pixels[0], a), a, a]);
}

#[test]
fn a_shadow_map_is_made_only_where_a_shadow_can_be_seen() {
    fn each(scene: &mut Scene, change: fn(&mut Surface)) {
        scene.instances.iter_mut().for_each(|i| change(&mut i.surface));
    }
    fn panel(scene: &mut Scene, z: f32, casts: bool, lit: bool) {
        let world = [[1. + z, 0., 0., 0.], [0., 1. + z, 0., 0.], [0., 0., -1., 0.], [0., 0., z, 1.]];
        scene.detail.panels.push(Panel { world, casts, lit, ..Panel::new(texture(6, true)) });
    }
    fn grass(scene: &mut Scene, receives: bool) {
        let blade = GrassBlade { root: [1., -0.5, 0.9], height: 1., color: 0xff20_c040, glyph: 65 };
        scene.detail.masks = vec![Glyph::card(&[255; 40 * 64], false); 66];
        scene.detail.grass.push(GrassField { blades: vec![blade], receives, ..GrassField::default() });
    }
    type Change = fn(&mut Scene);
    let cases: [(&str, bool, Change); 13] = [
        ("lit", true, |_| {}),
        ("without light", false, |s| each(s, |v| v.kind = 0)),
        ("nothing casts", false, |s| each(s, |v| v.casts = false)),
        ("nothing receives", false, |s| each(s, |v| v.receives = false)),
        ("one casts", true, |s| {
            each(s, |v| v.casts = false);
            s.instances[2].surface.casts = true;
        }),
        ("one receives", true, |s| {
            each(s, |v| v.receives = false);
            s.instances[2].surface.receives = true;
        }),
        ("less ambient light away from the sun", true, |s| {
            each(s, |v| v.casts = false);
            s.view.light.shadow_ambient = 0.5;
            s.view.light.towards_sun = [-0.36, -0.8, 0.48];
        }),
        ("a panel casts", true, |s| {
            each(s, |v| v.casts = false);
            panel(s, 0., true, false);
        }),
        ("a panel does not cast", false, |s| {
            each(s, |v| v.casts = false);
            panel(s, 0.9, false, true);
        }),
        ("a panel receives", true, |s| {
            each(s, |v| v.receives = false);
            panel(s, 0.9, false, true);
        }),
        ("a panel without light", false, |s| {
            each(s, |v| v.receives = false);
            panel(s, 0.9, false, false);
        }),
        ("grass receives", true, |s| {
            each(s, |v| v.receives = false);
            grass(s, true);
        }),
        ("grass does not receive", false, |s| {
            each(s, |v| v.receives = false);
            grass(s, false);
        }),
    ];
    for (name, is_needed, change) in cases {
        let mut scene = overlapping(&Surface::new(1, 128, 0));
        change(&mut scene);
        let draw = |renderer: &mut Renderer, scene: &Scene| {
            let pixels = renderer.draw(scene, WIDTH, HEIGHT).unwrap().pixels.to_vec();
            (pixels, renderer.bytes() > 4 << 20)
        };
        let (plain, _) = draw(&mut Renderer::default(), &scene);
        let mut matrix = IDENTITY;
        matrix[2][0] = -1.;
        scene.view.light.projection = Some(ShadowProjection { matrix, texel: 0.002, bias: 0.001 });
        let mut renderer = Renderer::default();
        let (shaded, has_map) = draw(&mut renderer, &scene);
        assert_eq!((has_map, shaded != plain), (is_needed, is_needed), "{name}");
        let mut frames = metal::Frames::default();
        let list = frames.draw(&scene, &metal::Shot { size: [WIDTH, HEIGHT], ..metal::Shot::default() }).unwrap();
        assert_eq!(list.bytes()[156..160], f32::from(is_needed).to_le_bytes(), "{name}, Metal");
        each(&mut scene, |v| v.kind = 0);
        scene.detail.panels.clear();
        scene.detail.grass.clear();
        assert!(!draw(&mut renderer, &scene).1, "{name}");
    }
}

#[test]
fn cutouts_keep_the_exact_alpha_threshold() {
    let corners = [[-1., -1., 0.5], [1., -1., 0.5], [1., 1., 0.5], [-1., 1., 0.5]];
    let draw = |alpha, cutoff| {
        let surface = Surface {
            coverage: Coverage::Mask(cutoff),
            texture: Some(Texture::new(1, 1, vec![alpha; 4]).unwrap()),
            ..Surface::default()
        };
        let scene = Scene { instances: vec![card(corners, u32::MAX, surface)], ..Scene::default() };
        Renderer::default().draw(&scene, 1, 1).unwrap().pixels[3]
    };
    assert_eq!(draw(0, 0.0005), 0);
    assert_eq!(draw(0, 0.), 255);
    assert_eq!(draw(128, 128. / 255.), 255);
    assert_eq!(draw(128, 128. / 255. + 0.0005), 0);
}

#[test]
fn a_constant_alpha_stays_on_the_same_side_of_the_cutoff_under_perspective() {
    let corners = [[-0.8, -0.9, 0.3], [0.7, -0.6, 0.4], [0.9, 0.8, 0.3], [-0.9, 0.7, 0.2]];
    let draw = |coverage, alpha: u32, texture| {
        let surface = Surface { coverage, texture, ..Surface::default() };
        let mut scene = Scene::default();
        scene.view.view_proj[0][3] = 0.3;
        scene.instances.push(card(corners, alpha << 24 | 0x00ff_ffff, surface));
        let mut renderer = Renderer::default();
        let frame = renderer.draw(&scene, WIDTH, HEIGHT).unwrap();
        frame.pixels.chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>()
    };
    let opaque = draw(Coverage::Opaque, 255, None);
    assert!(opaque.contains(&255));
    let cutoff = 128. / 255_f32;
    let texture = Texture::new(1, 1, vec![254; 4]).unwrap();
    assert!(draw(Coverage::Mask(1.), 255, None) == opaque);
    assert!(draw(Coverage::Mask(1.), 255, Some(texture)).iter().all(|&a| a == 0));
    assert!(draw(Coverage::Mask(cutoff), 128, None) == opaque);
    assert!(draw(Coverage::Mask(cutoff.next_up()), 128, None).iter().all(|&a| a == 0));
}
