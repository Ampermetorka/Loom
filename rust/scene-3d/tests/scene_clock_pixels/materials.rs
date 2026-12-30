use super::{Stage, Trust, compile, luma};
use loom_model_payload::{Material, Mesh, Model, Words};
use loom_scene_3d::ModelAsset;

fn cards(first: f32) -> Vec<u8> {
    let empty = Words::from_little_endian_words(&[]);
    let words = Words::from_little_endian_words;
    let mut positions = Vec::new();
    for x in [0_f32, 1.2] {
        positions.extend([x, 1., 0.].map(f32::to_le_bytes).repeat(4));
    }
    let normals = [0., 1., 0.].map(f32::to_le_bytes).repeat(8);
    let mut offsets = [-0.4, -0.4, 0.4, -0.4, 0.4, 0.4, -0.4, 0.4]
        .map(f32::to_le_bytes)
        .repeat(2);
    offsets[0] = first.to_le_bytes();
    let indices = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7].map(u32::to_le_bytes);
    let mesh = Mesh {
        name: "crown.leaves",
        positions: words(&positions),
        normals: words(&normals),
        indices: words(&indices),
        cards: words(&offsets),
        material: 0,
        colors: &[],
        targets: vec![],
        morph_weights: empty,
        joint_indices: &[],
        joint_weights: empty,
        texcoords: empty,
    };
    let material = Material {
        name: "",
        color: [0.3, 0.9, 0.4, 1.],
        metalness: 0.,
        roughness: 1.,
        texture: -1,
        lighting: 4,
        double_sided: false,
        surface: Default::default(),
        normal: None,
        finish: None,
    };
    Model::rigged(vec![material], vec![], vec![mesh], vec![], vec![]).encoded()
}

#[test]
fn cards_face_the_camera_from_every_angle() {
    let payload = cards(-0.4);
    let limits = Trust::App.payload_limits();
    let model = loom_model_payload::decode(&payload, limits).unwrap();
    assert_eq!(model.meshes()[0].cards.len(), 16);
    assert!(loom_model_payload::decode(&cards(99.), limits).is_err());
    let area = |eye: &str| {
        let bytes = compile(&format!(
            r##"
Scene3D(camera: .perspective(fov: 40, position: [{eye}], target: [0.6, 1, 0]), background: "#000000", shadows: false) {{
    Model("cards.glb")
}}.frame(width: 240, height: 180)
"##
        ));
        let asset = ModelAsset::prepare(&model, Trust::App).unwrap();
        assert!(!asset.meshes[0].cards.is_empty());
        assert!(asset.meshes[0].bounds.lo[0] <= -0.4);
        let mut stage = Stage::open(&bytes);
        stage.scene.model_asset("cards.glb", Some(asset)).unwrap();
        stage
            .frame(0., 360)
            .chunks_exact(4)
            .filter(|p| luma(p) > 60)
            .count()
    };
    let front = area("0.6, 1, 6");
    let top = area("0.6, 7, 0.01");
    let side = area("6.6, 1, 0");
    assert!(front > 500, "{front}");
    assert!(top.abs_diff(front) * 4 <= front, "{front}, {top}");
    assert!(side > front / 3, "{front}, {side}");
}

impl Stage<'_> {
    fn project(&self, z: f32) -> (usize, usize) {
        let [x, y, _, w] = loom_raster_3d::math::transform(self.projection, [0., 0., z, 1.]);
        (
            ((x / w + 1.) * 240.) as usize,
            ((1. - y / w) * 180.) as usize,
        )
    }
}

#[test]
fn cutout_drops_the_fill_in_drawing_and_shadows() {
    let draw = |cutout: f32| {
        let source = format!(
            r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 5, 6], target: [0, 0, 0]), background: "#000000") {{
    Light(.ambient, intensity: 0.4)
    Light(.directional, intensity: 1, direction: [0, -1, 1])
    Mesh(.plane).size([20, 1, 20]).color("#c0c0c0")
    Mesh(.plane).size([3, 1, 3]).position([0, 1.5, 0]).castShadow(true).material(.glyphs("#ff4040", alphabet: "#", scale: 4, fill: 0.2, cutout: {cutout}))
}}.frame(width: 240, height: 180)
"##
        );
        let bytes = compile(&source);
        let mut stage = Stage::open(&bytes);
        (stage.frame(0., 360), stage.project(2.4))
    };
    let (solid, (cx, cy)) = draw(0.);
    let (cut, _) = draw(0.5);
    let (mut red, mut cut_red, mut through) = (0, 0, 0);
    for (a, b) in solid.chunks_exact(4).zip(cut.chunks_exact(4)) {
        let is_red = |p: &[u8]| i32::from(p[0]) > i32::from(p[1]) + 20;
        red += usize::from(is_red(a));
        cut_red += usize::from(is_red(b));
        through += usize::from(is_red(a) && b[0].abs_diff(b[1]) < 12 && b[1] > 40);
    }
    assert!(cut_red < red * 2 / 3, "{red}, {cut_red}");
    assert!(through > red / 5, "{through}, {red}");
    let ground = |pixels: &[u8]| {
        let mut lit = 0;
        for y in cy.saturating_sub(12)..360.min(cy + 12) {
            for x in cx.saturating_sub(20)..480.min(cx + 20) {
                lit += usize::from(luma(&pixels[(480 * y + x) * 4..]) > 500);
            }
        }
        lit
    };
    assert!(
        ground(&cut) > ground(&solid) + 60,
        "{} vs {}",
        ground(&cut),
        ground(&solid)
    );
}

#[test]
fn glyphs_have_dark_cells_and_bright_strokes_fixed_to_the_box() {
    let draw = |x: f64, material: &str| {
        let eye = x + 2.2;
        let source = format!(
            r##"
Scene3D(camera: .perspective(fov: 30, position: [{eye}, 2.4, 4.2], target: [{x}, 0.6, 0]), background: "#000000", shadows: false) {{
    Light(.ambient, intensity: 0.5)
    Light(.directional, intensity: 0.9, direction: [-0.4, -1, -0.6], shadow: false)
    Mesh(.box).size([1.6, 1.2, 1.6]).position([{x}, 0.6, 0]).material({material})
}}.frame(width: 240, height: 180)
"##
        );
        Stage::open(&compile(&source)).frame(0., 360)
    };
    let stone = r##".glyphs("#d0b080", alphabet: "stone", scale: 3)"##;
    let lambert = draw(0., r##".lambert("#d0b080")"##);
    let glyphs = draw(0., stone);
    let moved = draw(7.3, stone);
    let (mut covered, mut base_sum, mut glyph_sum, mut bright, mut dark, mut differing) =
        (0, 0, 0, 0, 0, 0);
    for ((a, b), c) in lambert
        .chunks_exact(4)
        .zip(glyphs.chunks_exact(4))
        .zip(moved.chunks_exact(4))
    {
        let (base, g) = (luma(a), luma(b));
        if base > 30 {
            covered += 1;
            base_sum += base;
            glyph_sum += g;
            bright += i32::from(g > base * 11 / 10);
            dark += i32::from(g * 4 < base);
            differing += i32::from((g - luma(c)).abs() > 24);
        }
    }
    assert!(covered > 480 * 360 / 6, "{covered}");
    assert!(glyph_sum < base_sum * 3 / 4, "{glyph_sum}, {base_sum}");
    assert!(bright > covered / 40, "{bright}, {covered}");
    assert!(dark > covered / 3, "{dark}, {covered}");
    assert!(differing < covered / 50, "{differing}, {covered}");
}

#[test]
fn grass_respects_its_hole_and_noisy_terrain_shows_glyph_strokes() {
    let grass = compile(
        r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 6, 9], target: [0, 0, 0]), background: "#000000", shadows: false) {
    Light(.ambient, intensity: 0.6)
    Light(.directional, intensity: 0.8, direction: [-0.3, -1, -0.4])
    GlyphGrass(area: [14, 14], density: 30, colors: ["#30ff60"], height: 0.5, patches: 0, sway: 0, holes: [[0, 0, 3.5]])
}.frame(width: 240, height: 180)
"##,
    );
    let mut stage = Stage::open(&grass);
    let image = stage.frame(0., 360);
    let green = |x: usize, y: usize, r: usize| {
        assert!(x >= r && y >= r && x + r <= 480 && y + r <= 360);
        let mut count = 0;
        for yy in y - r..y + r {
            for xx in x - r..x + r {
                let i = (yy * 480 + xx) * 4;
                count += usize::from(
                    i32::from(image[i + 1]) > i32::from(image[i]) + 40 && image[i + 1] > 60,
                );
            }
        }
        count
    };
    let (cx, cy) = stage.project(0.);
    let (nx, ny) = stage.project(-5.5);
    assert!(green(nx, ny, 20) > 120, "{}", green(nx, ny, 20));
    assert!(green(cx, cy + 10, 12) < 10, "{}", green(cx, cy + 10, 12));
    assert_eq!(stage.swaying, Some(false));
    let terrain = compile(
        r##"
Scene3D(camera: .perspective(fov: 40, position: [0, 9, 12], target: [0, 0, 0]), background: "#000000", shadows: false) {
    Light(.ambient, intensity: 0.5)
    Light(.directional, intensity: 0.9, direction: [-0.3, -1, -0.4])
    Terrain(size: [16, 16], cell: 1, height: .noise(seed: 3, amplitude: 1.5, scale: 6, octaves: 2)).material(.glyphs("#c0a070", alphabet: "soil", scale: 2))
}.frame(width: 240, height: 180)
"##,
    );
    let ground = Stage::open(&terrain).frame(0., 360);
    let lit = ground.chunks_exact(4).filter(|p| luma(p) > 12).count();
    let ink = ground.chunks_exact(4).filter(|p| luma(p) > 200).count();
    assert!(lit > 480 * 360 / 4, "{lit}");
    assert!(ink > lit / 60, "{ink}, {lit}");
    assert!(ink < lit / 2, "{ink}, {lit}");
}
