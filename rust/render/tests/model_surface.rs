#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_raster_3d::Renderer;
use loom_render::scene_pictures::{ModelLibrary, Trust as SceneTrust};
use loom_runtime::{binary::DecodeProfile, document::decode, session::Session};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

#[derive(Clone, Copy)]
enum Coverage {
    Opaque,
    Mask(f32),
    Blend,
}

#[derive(Clone, Copy)]
enum WrapMode {
    Repeat = 0,
    Clamp = 1,
    Mirror = 2,
}

#[derive(Clone, Copy)]
enum Lighting {
    PhysicallyBased = 1,
    Lambert = 2,
    Constant = 4,
}

#[derive(Clone)]
struct MeshSpec {
    positions: Vec<f32>,
    normals: Vec<f32>,
    texcoords: Vec<f32>,
    colors: Vec<u8>,
    joint_indices: Vec<u16>,
    joint_weights: Vec<f32>,
    indices: Vec<u32>,
    material: i32,
}

#[derive(Clone, Copy)]
struct MaterialSpec {
    color: [f32; 4],
    texture: i32,
    double_sided: bool,
    coverage: Coverage,
    wrap_u: WrapMode,
    emission_color: [f32; 3],
    emission_texture: i32,
    lighting: Lighting,
}

struct JointSpec<'a> {
    name: &'a str,
    parent: i32,
}

struct TrackSpec {
    joint: u32,
    times: Vec<f32>,
    translations: Vec<f32>,
}

struct ClipSpec<'a> {
    name: &'a str,
    duration: f32,
    tracks: Vec<TrackSpec>,
}

fn paint(color: [f32; 4]) -> MaterialSpec {
    MaterialSpec {
        color,
        texture: -1,
        double_sided: false,
        coverage: Coverage::Opaque,
        wrap_u: WrapMode::Repeat,
        emission_color: [0.; 3],
        emission_texture: -1,
        lighting: Lighting::Constant,
    }
}

fn quad(z: f32, side: f32, material: i32, flipped: bool, reach: f32) -> MeshSpec {
    MeshSpec {
        positions: vec![
            -side, -side, z, side, -side, z, side, side, z, -side, side, z,
        ],
        normals: vec![0., 0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 1.],
        texcoords: vec![0., 0., reach, 0., reach, 1., 0., 1.],
        colors: Vec::new(),
        joint_indices: Vec::new(),
        joint_weights: Vec::new(),
        indices: if flipped {
            vec![2, 1, 0, 3, 2, 0]
        } else {
            vec![0, 1, 2, 0, 2, 3]
        },
        material,
    }
}

fn joined(first: &MeshSpec, second: &MeshSpec) -> MeshSpec {
    let offset = (first.positions.len() / 3) as u32;
    let mut both = first.clone();
    both.positions.extend_from_slice(&second.positions);
    both.normals.extend_from_slice(&second.normals);
    both.texcoords.extend_from_slice(&second.texcoords);
    both.indices.extend(second.indices.iter().map(|&i| i + offset));
    both
}

fn encode_payload(
    meshes: &[MeshSpec],
    materials: &[MaterialSpec],
    pixels: &[u8],
    joints: &[JointSpec<'_>],
    clips: &[ClipSpec<'_>],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    let push_u32 = |buf: &mut Vec<u8>, v: u32| buf.extend_from_slice(&v.to_le_bytes());
    let push_f32 = |buf: &mut Vec<u8>, v: f32| buf.extend_from_slice(&v.to_le_bytes());
    let push_name = |buf: &mut Vec<u8>, name: &str| {
        push_u32(buf, name.len() as u32);
        buf.extend_from_slice(name.as_bytes());
    };
    let texture_count = if pixels.is_empty() { 0u32 } else { 1 };
    for w in [
        0x334d_4754u32,
        3,
        materials.len() as u32,
        texture_count,
        meshes.len() as u32,
        joints.len() as u32,
        clips.len() as u32,
        0,
    ] {
        push_u32(&mut bytes, w);
    }
    for m in materials {
        for v in [m.color[0], m.color[1], m.color[2], m.color[3], 0., 1.] {
            push_f32(&mut bytes, v);
        }
        push_u32(&mut bytes, m.texture as u32);
        push_u32(&mut bytes, m.lighting as u32);
        let (coverage_code, cutoff) = match m.coverage {
            Coverage::Opaque => (0u32, 0.0f32),
            Coverage::Mask(c) => (1, c),
            Coverage::Blend => (2, 0.0),
        };
        let extended = coverage_code != 0
            || m.wrap_u as u32 != 0
            || m.emission_color != [0.; 3]
            || m.emission_texture != -1;
        let flags = u32::from(m.double_sided) | (u32::from(extended) << 2);
        push_u32(&mut bytes, flags);
        if extended {
            push_u32(&mut bytes, coverage_code);
            push_f32(&mut bytes, cutoff);
            push_u32(&mut bytes, m.wrap_u as u32);
            for c in m.emission_color {
                push_f32(&mut bytes, c);
            }
            push_u32(&mut bytes, m.emission_texture as u32);
            push_u32(&mut bytes, 0);
        }
    }
    if !pixels.is_empty() {
        push_u32(&mut bytes, (pixels.len() / 4) as u32);
        push_u32(&mut bytes, 1);
        bytes.extend_from_slice(pixels);
    }
    for mesh in meshes {
        let vertices = mesh.positions.len() / 3;
        let triangles = mesh.indices.len() / 3;
        let has_normals = !mesh.normals.is_empty();
        let has_uv = !mesh.texcoords.is_empty();
        let has_skin = !mesh.joint_indices.is_empty();
        let has_colors = !mesh.colors.is_empty();
        let flags = u32::from(has_normals)
            | (u32::from(has_uv) << 1)
            | (u32::from(has_skin) << 2)
            | (u32::from(has_colors) << 5);
        push_u32(&mut bytes, vertices as u32);
        push_u32(&mut bytes, triangles as u32);
        push_u32(&mut bytes, flags);
        push_u32(&mut bytes, mesh.material as u32);
        for &v in &mesh.positions {
            push_f32(&mut bytes, v);
        }
        for &v in &mesh.normals {
            push_f32(&mut bytes, v);
        }
        for &v in &mesh.texcoords {
            push_f32(&mut bytes, v);
        }
        if has_skin {
            for &j in &mesh.joint_indices {
                bytes.extend_from_slice(&j.to_le_bytes());
            }
            for &w in &mesh.joint_weights {
                push_f32(&mut bytes, w);
            }
        }
        if has_colors {
            bytes.extend_from_slice(&mesh.colors);
        }
        for &idx in &mesh.indices {
            push_u32(&mut bytes, idx);
        }
    }
    let identity: [f32; 26] = [
        0., 0., 0., 0., 0., 0., 1., 1., 1., 1., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.,
        0., 0., 0., 1.,
    ];
    for joint in joints {
        push_name(&mut bytes, joint.name);
        push_u32(&mut bytes, joint.parent as u32);
        for v in identity {
            push_f32(&mut bytes, v);
        }
    }
    for clip in clips {
        push_name(&mut bytes, clip.name);
        push_f32(&mut bytes, clip.duration);
        push_u32(&mut bytes, clip.tracks.len() as u32);
        push_u32(&mut bytes, 0);
        for track in &clip.tracks {
            push_u32(&mut bytes, track.joint);
            push_u32(&mut bytes, track.times.len() as u32);
            push_u32(&mut bytes, 1);
            for &t in &track.times {
                push_f32(&mut bytes, t);
            }
            for &tr in &track.translations {
                push_f32(&mut bytes, tr);
            }
        }
    }
    bytes
}

struct DrawOpts<'a> {
    pixels: &'a [u8],
    joints: &'a [JointSpec<'a>],
    clips: &'a [ClipSpec<'a>],
    modifiers: &'a str,
    fog: &'a str,
    lights: &'a str,
    camera: &'a str,
    shadows: bool,
    glyph_mask: Option<fn(char, [usize; 2], bool) -> Option<Vec<u8>>>,
}

impl Default for DrawOpts<'_> {
    fn default() -> Self {
        Self {
            pixels: &[],
            joints: &[],
            clips: &[],
            modifiers: "",
            fog: "",
            lights: "Light(.ambient, intensity: 0)\nLight(.directional, intensity: 0, direction: [0, 0, -1])",
            camera: ".ortho(size: 4, position: [0, 0, 5], target: [0, 0, 0])",
            shadows: false,
            glyph_mask: None,
        }
    }
}

fn draw(meshes: &[MeshSpec], materials: &[MaterialSpec], opts: DrawOpts<'_>) -> Vec<u8> {
    let payload = encode_payload(meshes, materials, opts.pixels, opts.joints, opts.clips);
    let mut library = ModelLibrary::default();
    let resource = library
        .asset("model", Some("test"), Some(&payload), SceneTrust::App)
        .unwrap();
    let source = format!(
        "Scene3D(camera: {}, background: \"#0000ff\", shadows: {}{}) {{\n    {}\n    Model(\"model\"){}\n}}.frame(width: 100, height: 100)",
        opts.camera, opts.shadows, opts.fog, opts.lights, opts.modifiers
    );
    let libraries = Libraries::standard();
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = loom_compiler::compile(&source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap();
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    scene.driver.glyph_mask = opts.glyph_mask;
    scene.model_resource("model", Some(resource)).unwrap();
    let frame = if opts.clips.is_empty() {
        scene
            .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
    } else {
        let _ = scene
            .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        scene
            .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
    };
    Renderer::default()
        .draw(frame.picture, 100, 100)
        .unwrap()
        .pixels
        .to_vec()
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * 100 + x) * 4;
    pixels[at..at + 4].try_into().unwrap()
}

fn assert_pixel(pixels: &[u8], x: usize, color: [i32; 4], accuracy: i32) {
    let actual = pixel(pixels, x, 50);
    for (part, wanted) in actual.into_iter().zip(color) {
        assert!(
            (i32::from(part) - wanted).abs() <= accuracy,
            "x={x}: {actual:?} vs {color:?} +- {accuracy}"
        );
    }
}

#[test]
fn a_cutout_leaves_holes_where_its_texture_is_clear() {
    let tex = [255, 0, 0, 255, 0, 0, 0, 0];
    let mut mat = paint([1., 1., 1., 1.]);
    mat.texture = 0;
    mat.coverage = Coverage::Mask(0.5);
    let masked = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&masked, 38, [255, 0, 0, 255], 2);
    assert_pixel(&masked, 62, [0, 0, 255, 255], 2);
    mat.coverage = Coverage::Opaque;
    let solid = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&solid, 62, [0, 0, 0, 255], 2);
}

#[test]
fn an_edge_of_a_cutout_keeps_the_color_of_its_texture() {
    let tex = [255, 0, 0, 255, 0, 0, 0, 0];
    let mut mat = paint([1., 1., 1., 1.]);
    mat.texture = 0;
    mat.coverage = Coverage::Mask(0.1);
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&out, 52, [255, 0, 0, 255], 2);
}

#[test]
fn blended_surfaces_mix_with_what_is_behind_them_in_any_order() {
    let mut red = paint([1., 0., 0., 0.5]);
    red.coverage = Coverage::Blend;
    let mut green = paint([0., 1., 0., 0.5]);
    green.coverage = Coverage::Blend;
    let white = paint([1., 1., 1., 1.]);
    for meshes in [
        vec![quad(1., 1., 0, false, 1.), quad(0., 1., 1, false, 1.)],
        vec![quad(0., 1., 1, false, 1.), quad(1., 1., 0, false, 1.)],
    ] {
        let out = draw(&meshes, &[red, green, white], DrawOpts::default());
        assert_pixel(&out, 50, [128, 64, 64, 255], 2);
        let mut with_white = meshes;
        with_white.push(quad(0.5, 1., 2, false, 1.));
        let out = draw(&with_white, &[red, green, white], DrawOpts::default());
        assert_pixel(&out, 50, [255, 128, 128, 255], 2);
    }
}

#[test]
fn the_back_of_a_blended_surface_is_drawn_only_when_it_has_two_sides() {
    let mut mat = paint([1., 0., 0., 0.5]);
    mat.coverage = Coverage::Blend;
    let out = draw(&[quad(0., 1., 0, true, 1.)], &[mat], DrawOpts::default());
    assert_pixel(&out, 50, [0, 0, 255, 255], 2);
    mat.double_sided = true;
    let out = draw(&[quad(0., 1., 0, true, 1.)], &[mat], DrawOpts::default());
    assert_pixel(&out, 50, [128, 0, 128, 255], 2);
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts::default());
    assert_pixel(&out, 50, [128, 0, 128, 255], 2);
}

#[test]
fn emission_shines_without_light() {
    let tex = [255, 255, 255, 255, 0, 0, 0, 255];
    let mut mat = paint([1., 1., 1., 1.]);
    mat.lighting = Lighting::PhysicallyBased;
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts::default());
    assert_pixel(&out, 50, [0, 0, 0, 255], 2);
    mat.emission_color = [1., 0.5, 0.];
    mat.emission_texture = 0;
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&out, 37, [255, 128, 0, 255], 4);
    assert_pixel(&out, 62, [0, 0, 0, 255], 4);
    let mut lambert = paint([1., 1., 1., 1.]);
    lambert.lighting = Lighting::Lambert;
    lambert.emission_color = [0., 0.5, 0.];
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[lambert], DrawOpts::default());
    assert_pixel(&out, 50, [0, 128, 0, 255], 2);
}

#[test]
fn vertex_colors_tint_the_material() {
    let mut mesh = quad(0., 1., 0, false, 1.);
    mesh.colors = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 255, 0, 0, 255];
    let out = draw(&[mesh.clone()], &[paint([1., 0.5, 1., 1.])], DrawOpts::default());
    assert_pixel(&out, 27, [245, 5, 0, 255], 8);
    assert_pixel(&out, 50, [128, 64, 0, 255], 4);
    mesh.colors = vec![128; 16];
    let mut blend = paint([1., 0., 0., 1.]);
    blend.coverage = Coverage::Blend;
    let out = draw(&[mesh.clone()], &[blend], DrawOpts::default());
    assert_pixel(&out, 50, [64, 0, 127, 255], 2);
    let mut mask = paint([1., 0., 0., 1.]);
    mask.coverage = Coverage::Mask(0.6);
    let out = draw(&[mesh], &[mask], DrawOpts::default());
    assert_pixel(&out, 50, [0, 0, 255, 255], 2);
}

#[test]
fn textures_clamp_and_mirror() {
    let tex = [255, 0, 0, 255, 0, 255, 0, 255];
    for (wrap_u, color) in [
        (WrapMode::Repeat, [255, 0, 0, 255]),
        (WrapMode::Clamp, [0, 255, 0, 255]),
        (WrapMode::Mirror, [0, 255, 0, 255]),
    ] {
        let mut mat = paint([1., 1., 1., 1.]);
        mat.texture = 0;
        mat.wrap_u = wrap_u;
        let out = draw(&[quad(0., 1., 0, false, 2.)], &[mat], DrawOpts { pixels: &tex, ..Default::default() });
        assert_pixel(&out, 56, color, 6);
    }
    let mut mirror = paint([1., 1., 1., 1.]);
    mirror.texture = 0;
    mirror.wrap_u = WrapMode::Mirror;
    let out = draw(&[quad(0., 1., 0, false, 2.)], &[mirror], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&out, 70, [255, 0, 0, 255], 6);
}

#[test]
fn only_the_nearest_sixteen_layers_are_blended_and_the_rest_is_solid() {
    let layers: Vec<MeshSpec> = (0..3000)
        .map(|i| quad(i as f32 / 1500., 1.99, if i < 2000 { 1 } else { 0 }, false, 1.))
        .collect();
    let mut red = paint([1., 0., 0., 0.05]);
    red.coverage = Coverage::Blend;
    let mut green = paint([0., 1., 0., 0.05]);
    green.coverage = Coverage::Blend;
    let out = draw(&layers, &[red, green], DrawOpts::default());
    assert_pixel(&out, 50, [255, 0, 0, 255], 2);
    let out = draw(&layers[1990..2010], &[red, green], DrawOpts::default());
    assert_pixel(&out, 50, [105, 150, 0, 255], 14);
}

#[test]
fn a_blended_model_that_is_opaque_hides_its_own_back() {
    let near = quad(1., 0.5, 0, false, 1.);
    let far = quad(-1., 1., 0, false, 1.);
    let mut both = joined(&near, &far);
    both.colors = vec![255; 16];
    for _ in 0..4 {
        both.colors.extend_from_slice(&[0, 255, 0, 255]);
    }
    let mut red = paint([1., 0., 0., 1.]);
    red.coverage = Coverage::Blend;
    let out = draw(&[both.clone()], &[red], DrawOpts::default());
    assert_pixel(&out, 50, [255, 0, 0, 255], 2);
    both.colors[19] = 0;
    let out = draw(&[both.clone()], &[red], DrawOpts::default());
    assert_pixel(&out, 50, [255, 0, 0, 255], 2);
    let mut tex_mat = paint([1., 1., 1., 1.]);
    tex_mat.texture = 0;
    tex_mat.coverage = Coverage::Blend;
    let tex = [255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 128, 255, 0, 0, 128];
    let out = draw(&[both], &[tex_mat], DrawOpts { pixels: &tex, ..Default::default() });
    assert_pixel(&out, 44, [255, 0, 0, 255], 2);
}

#[test]
fn the_triangles_of_a_blended_mesh_are_sorted() {
    let near = quad(1., 1., 0, false, 1.);
    let far = quad(-1., 1., 0, false, 1.);
    let red: Vec<u8> = [255, 0, 0, 255].repeat(4);
    let green: Vec<u8> = [0, 255, 0, 255].repeat(4);
    let mut near_first = joined(&near, &far);
    near_first.colors = [red.as_slice(), green.as_slice()].concat();
    let mut far_first = joined(&far, &near);
    far_first.colors = [green.as_slice(), red.as_slice()].concat();
    let mut mat = paint([1., 1., 1., 0.9]);
    mat.coverage = Coverage::Blend;
    for mesh in [near_first, far_first] {
        for camera in [
            ".ortho(size: 4, position: [0, 0, 5], target: [0, 0, 0])",
            ".perspective(fov: 40, position: [0, 0, 5], target: [0, 0, 0])",
        ] {
            let out = draw(&[mesh.clone()], &[mat], DrawOpts { camera, ..Default::default() });
            assert_pixel(&out, 50, [230, 23, 2, 255], 2);
        }
    }
}

#[test]
fn a_turned_pane_mixes_its_back_before_its_front() {
    let mut mat = paint([1., 1., 1., 0.5]);
    mat.double_sided = true;
    mat.coverage = Coverage::Blend;
    for angle in [5.0f32, 15., 25., 35., 45.] {
        let mut pane = MeshSpec {
            positions: Vec::new(),
            normals: Vec::new(),
            texcoords: Vec::new(),
            colors: Vec::new(),
            joint_indices: Vec::new(),
            joint_weights: Vec::new(),
            indices: Vec::new(),
            material: 0,
        };
        let (s, c) = (angle * std::f32::consts::PI / 180.).sin_cos();
        for (axis, sign) in [(0usize, 1.0f32), (0, -1.), (1, 1.), (1, -1.), (2, 1.), (2, -1.)] {
            let first = (pane.positions.len() / 3) as u32;
            for (u, v) in [(-1.0f32, -1.0f32), (1., -1.), (1., 1.), (-1., 1.)] {
                let mut point = [sign; 3];
                let mut normal = [0.0f32; 3];
                point[(axis + 1) % 3] = u * sign;
                point[(axis + 2) % 3] = v;
                normal[axis] = sign;
                point[2] *= 0.025;
                pane.positions.extend_from_slice(&[point[0] * c + point[2] * s, point[1], point[2] * c - point[0] * s]);
                pane.normals.extend_from_slice(&[normal[0] * c + normal[2] * s, normal[1], normal[2] * c - normal[0] * s]);
                pane.colors.extend_from_slice(if normal[2] > 0.5 { &[255, 0, 0, 255] } else { &[0, 255, 0, 255] });
            }
            pane.indices.extend([0u32, 1, 2, 0, 2, 3].map(|i| first + i));
        }
        let out = draw(&[pane], &[mat], DrawOpts::default());
        let mut wrong = 0;
        for x in 35..65 {
            for y in 30..70 {
                if (i32::from(pixel(&out, x, y)[0]) - 128).abs() > 3 {
                    wrong += 1;
                }
            }
        }
        assert_eq!(wrong, 0, "{angle}");
    }
}

#[test]
fn animated_meshes_are_sorted_where_they_are() {
    let bound = |mut mesh: MeshSpec, joint: u16| {
        mesh.joint_indices = vec![joint, 0, 0, 0, joint, 0, 0, 0, joint, 0, 0, 0, joint, 0, 0, 0];
        mesh.joint_weights = vec![1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.];
        mesh
    };
    let meshes = [bound(quad(1., 1., 0, false, 1.), 0), bound(quad(-1., 1., 1, false, 1.), 1)];
    let mut red = paint([1., 0., 0., 0.5]);
    red.coverage = Coverage::Blend;
    let mut green = paint([0., 1., 0., 0.5]);
    green.coverage = Coverage::Blend;
    let joints = [JointSpec { name: "a", parent: -1 }, JointSpec { name: "b", parent: -1 }];
    let clips = [ClipSpec {
        name: "swap",
        duration: 1.,
        tracks: vec![
            TrackSpec { joint: 0, times: vec![0., 1.], translations: vec![0., 0., -2., 0., 0., -2.] },
            TrackSpec { joint: 1, times: vec![0., 1.], translations: vec![0., 0., 2., 0., 0., 2.] },
        ],
    }];
    let still = draw(
        &meshes,
        &[red, green],
        DrawOpts { joints: &joints, clips: &clips, ..Default::default() },
    );
    assert_pixel(&still, 50, [128, 64, 64, 255], 2);
    let swapped = draw(
        &meshes,
        &[red, green],
        DrawOpts { joints: &joints, clips: &clips, modifiers: r#".play("swap")"#, ..Default::default() },
    );
    assert_pixel(&swapped, 50, [64, 128, 64, 255], 2);
}

#[test]
fn fog_covers_what_is_blended() {
    let mut mat = paint([1., 0., 0., 0.5]);
    mat.coverage = Coverage::Blend;
    let out = draw(
        &[quad(0., 1., 0, false, 1.)],
        &[mat],
        DrawOpts { fog: r##", fog: [0, 1], fogColor: "#00ff00""##, ..Default::default() },
    );
    assert_pixel(&out, 50, [0, 128, 128, 255], 2);
}

#[test]
fn a_cutoff_of_one_keeps_what_is_solid() {
    let mut mat = paint([1., 0., 0., 1.]);
    mat.coverage = Coverage::Mask(1.);
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts::default());
    for y in 27..73 {
        for x in 27..73 {
            assert_eq!(pixel(&out, x, y), [255, 0, 0, 255], "{x}, {y}");
        }
    }
    mat.color[3] = 0.99;
    let out = draw(&[quad(0., 1., 0, false, 1.)], &[mat], DrawOpts::default());
    assert_pixel(&out, 50, [0, 0, 255, 255], 2);
}

#[test]
fn a_blended_floor_that_reaches_behind_the_camera_is_drawn() {
    let floor = MeshSpec {
        positions: vec![-50., -1., 50., 50., -1., 50., 50., -1., -50., -50., -1., -50.],
        normals: vec![0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 1., 0.],
        texcoords: Vec::new(),
        colors: Vec::new(),
        joint_indices: Vec::new(),
        joint_weights: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
        material: 0,
    };
    let mut glass = paint([1., 0., 0., 0.3]);
    glass.double_sided = true;
    glass.coverage = Coverage::Blend;
    let out = draw(
        &vec![floor; 9],
        &[glass],
        DrawOpts {
            camera: ".perspective(fov: 60, position: [0, 0, 5], target: [0, 0, 0])",
            ..Default::default()
        },
    );
    assert!(pixel(&out, 50, 90)[0] > 230);
    assert!(pixel(&out, 50, 90)[2] > 3);
    assert_eq!(pixel(&out, 50, 20), [0, 0, 255, 255]);
}

#[test]
fn holes_of_a_cutout_let_the_sun_through() {
    let flat = |y: f32, side: f32, material: i32| {
        let mut mesh = quad(0., side, material, false, 1.);
        mesh.positions = vec![-side, y, side, side, y, side, side, y, -side, -side, y, -side];
        mesh.normals = vec![0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 1., 0.];
        mesh
    };
    let tex = [255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0];
    let floor = flat(0., 2., 1);
    let card = flat(1., 0.5, 0);
    let shaded = |coverage: Coverage| {
        let mut m0 = paint([1., 1., 1., 1.]);
        m0.texture = 0;
        m0.coverage = coverage;
        m0.lighting = Lighting::Lambert;
        let mut m1 = paint([1., 1., 1., 1.]);
        m1.lighting = Lighting::Lambert;
        let out = draw(
            &[floor.clone(), card.clone()],
            &[m0, m1],
            DrawOpts {
                pixels: &tex,
                lights: "Light(.ambient, intensity: 0.2)\nLight(.directional, intensity: 0.8, direction: [1, -1, 0], shadow: true)",
                camera: ".ortho(size: 4, position: [0, 8, 0])",
                shadows: true,
                ..Default::default()
            },
        );
        (i32::from(pixel(&out, 69, 50)[0]), i32::from(pixel(&out, 81, 50)[0]), i32::from(pixel(&out, 20, 50)[0]))
    };
    let (solid0, solid1, _) = shaded(Coverage::Opaque);
    let (cut0, cut1, _) = shaded(Coverage::Mask(0.5));
    let (blend0, blend1, lit) = shaded(Coverage::Blend);
    assert!(solid0.max(solid1) < lit - 30);
    assert!(cut0 < lit - 30);
    assert!((cut1 - lit).abs() <= 3, "{cut1} vs {lit}");
    assert!(blend0 < lit - 30);
    assert!((blend1 - lit).abs() <= 3, "{blend1} vs {lit}");
}
