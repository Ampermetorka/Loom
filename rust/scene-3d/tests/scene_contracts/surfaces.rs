use super::*;
use loom_model_payload::{Material, Mesh, Model, Texture, Words};
use loom_runtime::{
    model::SlotId,
    session::{Event, Input},
};
use loom_scene_3d::ModelAsset;

fn sign(stage: &mut Stage, maps: bool) {
    let uv = [0., 0., 1., 0., 1., 1., 0., 1.].map(f32::to_le_bytes);
    let indices = [0, 1, 2, 0, 2, 3].map(u32::to_le_bytes);
    let normal = [0., 0., 1.]
        .repeat(4)
        .into_iter()
        .map(f32::to_le_bytes)
        .collect::<Vec<_>>();
    let sides = [-1., 0.]
        .map(|x| [x, -1., 0., x + 1., -1., 0., x + 1., 1., 0., x, 1., 0.].map(f32::to_le_bytes));
    let words = Words::from_little_endian_words;
    let mut meshes = Vec::new();
    for (i, name) in ["body.skin", "wear.top"].into_iter().enumerate() {
        meshes.push(Mesh {
            name,
            material: i as i32,
            positions: words(&sides[i]),
            normals: words(&normal),
            indices: words(&indices),
            texcoords: words(&uv),
            colors: &[],
            targets: Vec::new(),
            joint_indices: &[],
            joint_weights: words(&[]),
            cards: words(&[]),
            morph_weights: words(&[]),
        });
    }
    let material = |name, color| Material {
        name,
        color,
        normal: maps.then_some((1, 1.)),
        finish: maps.then_some(2),
        surface: Default::default(),
        metalness: 0.5,
        roughness: 0.6,
        texture: 0,
        lighting: 1,
        double_sided: true,
    };
    let materials = vec![
        material("hood", [1., 0., 0., 1.]),
        material("coat", [0., 1., 0., 1.]),
    ];
    let mut textures = vec![Texture {
        width: 1,
        height: 1,
        rgba: &[255; 4],
    }];
    if maps {
        textures.push(Texture {
            width: 1,
            height: 1,
            rgba: &[255, 128, 128, 255],
        });
        textures.push(Texture {
            width: 1,
            height: 1,
            rgba: &[128, 10, 250, 255],
        });
    }
    let payload = Model::rigged(materials, textures, meshes, Vec::new(), Vec::new()).encoded();
    let decoded = loom_model_payload::decode(&payload, Trust::App.payload_limits()).unwrap();
    assert_eq!(
        decoded.meshes().iter().map(|m| m.name).collect::<Vec<_>>(),
        ["body.skin", "wear.top"]
    );
    assert_eq!(decoded.textures().len(), if maps { 3 } else { 1 });
    stage
        .scene
        .model_asset(
            "sign.glb",
            Some(ModelAsset::prepare(&decoded, Trust::App).unwrap()),
        )
        .unwrap();
}

fn stage(model: &str) -> Stage {
    let mut stage = Stage::new(&format!(
        r##"
 state hide = ["body.*"]
 Scene3D(camera: .ortho(size: 4,position: [0,0,5],target: [0,0,0]),shadows: false) {{
 Light(.ambient,intensity: 1)
 {model}
 }}.frame(width: 100,height: 100)"##
    ));
    sign(&mut stage, false);
    stage
}

#[test]
fn hiding_and_restoring_named_parts_changes_both_the_pixels_and_the_draw_list() {
    let mut view = stage(r#"Model("sign.glb").meshes(hide: hide)"#);
    let hidden = view.render(0., [100; 2]);
    assert_eq!(hidden.at(37, 50), [0; 4]);
    assert!(hidden.at(62, 50)[1] > 120);
    view.session
        .step(&[Event::Set(SlotId(0), Input::List(&[]))])
        .unwrap();
    let both = view.render(0., [100; 2]);
    assert!(both.at(37, 50)[0] > 120);
    assert_eq!(both.at(62, 50), hidden.at(62, 50));
    let draws = |image: &Picture| {
        image
            .draw
            .commands()
            .iter()
            .filter(|c| matches!(c, Command::Indexed { .. }))
            .count()
    };
    assert_eq!([draws(&hidden), draws(&both)], [1, 2]);
    let explicit = stage(r#"Model("sign.glb").meshes(hide: ["wear.*"],show: ["wear.top"])"#)
        .render(0., [100; 2]);
    assert!(explicit.pixels == both.pixels);
    assert!(
        compile(r#"Scene3D(shadows: false) { Model("sign.glb").meshes(drop: ["a"]) }"#).is_err()
    );
}

#[test]
fn a_named_material_overrides_the_node_tint_and_keeps_its_own_ink() {
    let image = |node| stage(node).render(0., [320, 320]);
    let plain = image(r#"Model("sign.glb")"#);
    let black =
        image(r##"Model("sign.glb").color("#ff8080").materialColors(["hood": "#111111"])"##);
    let ink = image(
        r##"Model("sign.glb",material: .glyphs("#ffffff",alphabet: "#",ink: 2)).materialColors(["hood": "#2050ff"])"##,
    );
    let count = |picture: &Picture, test: fn(i32, i32, i32) -> bool| {
        picture
            .pixels
            .chunks_exact(4)
            .filter(|p| test(p[0].into(), p[1].into(), p[2].into()))
            .count()
    };
    let red = |r, g, b| r > 70 && r > 2 * g && r > 2 * b;
    assert!(count(&plain, red) > 2000);
    assert!(count(&plain, |r, g, b| g > 60 && g > r + 25 && g > b + 25) > 500);
    assert!(count(&black, red) < count(&plain, red) / 50);
    assert!(count(&black, |r, g, b| r + g + b > 90) > 1000);
    assert!(count(&ink, |r, _, b| b > 120 && b > r + 60) > 300);
    assert!(count(&ink, red) < count(&plain, red) / 50);
}

#[test]
fn normal_and_finish_maps_survive_mirroring_and_camera_distance() {
    for linear in [false, true] {
        for mirrored in [false, true] {
            for distance in [2.6, 5., 14.] {
                let scale = if mirrored { -1.5 } else { 1.5 };
                let source = format!(
                    r#"Scene3D(camera: .perspective(fov: 40,position: [0,0,{distance}],target: [0,0,0]),linear: {linear},shadows: false) {{
 Light(.ambient,intensity: 0.35)
 Light(.directional,intensity: 1,direction: [-0.7,-0.6,-0.5])
 Model("sign.glb").scale([{scale},1.5,1])
 }}.frame(width: 100,height: 100)"#
                );
                let [plain, mapped] = [false, true].map(|maps| {
                    let mut view = Stage::new(&source);
                    sign(&mut view, maps);
                    view.render(0., [128; 2])
                });
                let textures = |picture: &Picture| {
                    picture
                        .draw
                        .resources()
                        .iter()
                        .filter(|r| matches!(r, metal::Resource::Texture(_)))
                        .count()
                };
                assert!(textures(&mapped) > textures(&plain));
                let diff = mapped
                    .pixels
                    .iter()
                    .zip(&plain.pixels)
                    .map(|(a, b)| usize::from(a.abs_diff(*b)))
                    .sum::<usize>() as f64
                    / mapped.pixels.len() as f64;
                assert!(
                    diff > if distance > 10. { 0.2 } else { 3. },
                    "linear={linear}, mirrored={mirrored}, distance={distance}: {diff}"
                );
            }
        }
    }
}
