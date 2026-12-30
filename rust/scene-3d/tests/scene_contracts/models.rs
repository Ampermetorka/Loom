use super::*;
use loom_raster_3d::{Binding, IDENTITY, Instance, Mesh, Scene, Surface, Vertex};
use loom_scene_3d::{Assets, ModelAsset, demo_model};

fn triangle() -> Mesh {
    let vertices = [[-0.2, -0.2, 0.5], [0.2, -0.2, 0.5], [0., 0.2, 0.5]].map(|position| Vertex {
        position,
        normal: [0., 0., 1.],
        color: u32::MAX,
        uv: [0.; 2],
    });
    let binding = Binding {
        weights: [1., 0., 0., 0.],
        ..Default::default()
    };
    Mesh::model(vertices.into(), vec![0, 1, 2], vec![binding; 3]).unwrap()
}

fn object(mesh: Mesh, x: f32) -> Instance {
    let mut transform = IDENTITY;
    transform[3][0] = x;
    Instance {
        mesh,
        transform,
        color: u32::MAX,
        surface: Surface::default(),
    }
}

fn plan(objects: Vec<Instance>, triangles: usize) -> Arc<Draw> {
    let mut scene = Scene {
        instances: objects,
        ..Default::default()
    };
    scene.view.triangles = triangles;
    let draw = Frames::default()
        .draw(
            &scene,
            &Shot {
                size: [64; 2],
                ..Default::default()
            },
        )
        .unwrap()
        .clone();
    metal::check(draw.commands(), draw.bytes().len(), draw.resources()).unwrap();
    draw
}

fn calls(draw: &Draw) -> Vec<(usize, usize)> {
    draw.commands()
        .iter()
        .filter_map(|command| match command {
            Command::Indexed { count, instances } => Some((count / 3, *instances)),
            _ => None,
        })
        .collect()
}

#[test]
fn interleaved_meshes_keep_each_actors_bone_range_across_batches() {
    let first = triangle();
    let second = triangle();
    let rigid = triangle();
    let actor = |x| {
        let mut turn = IDENTITY;
        turn[3][1] = x;
        let bones: Arc<[_]> = Arc::from([IDENTITY, turn]);
        [&first, &second].map(|mesh| object(mesh.posed(bones.clone()).unwrap(), x))
    };
    let mut objects = actor(-1.).to_vec();
    objects.push(object(rigid, 0.));
    objects.extend(actor(1.));
    for (budget, expected) in [
        (
            5,
            vec![(-1., 0, 2), (1., 2, 2), (-1., 0, 2), (1., 2, 2), (0., 0, 0)],
        ),
        (3, vec![(-1., 0, 2), (-1., 0, 2), (0., 0, 0)]),
    ] {
        let draw = plan(objects.clone(), budget);
        let mut seen = Vec::new();
        for command in draw.commands() {
            if let Command::Buffer {
                index: 1,
                offset,
                stride: 80,
                count,
                ..
            } = *command
            {
                for i in 0..count {
                    let word = |index| {
                        u32::from_le_bytes(
                            draw.bytes()[offset + i * 80 + index..][..4]
                                .try_into()
                                .unwrap(),
                        )
                    };
                    seen.push((f32::from_bits(word(48)), word(72), word(76)));
                    if word(76) == 0 {
                        assert_eq!(word(68) & 3, 0);
                    }
                }
            }
        }
        assert_eq!(seen, expected);
        let actors = if budget == 5 { 2 } else { 1 };
        assert_eq!(calls(&draw), [(1, actors), (1, actors), (1, 1)]);
    }
}

#[test]
fn primitives_and_models_spend_the_same_triangle_budget_in_document_order() {
    let model = object(triangle(), 0.);
    let mut grid = loom_terrain_particles::Mesh::default();
    loom_terrain_particles::primitives::Primitive::Plane
        .build(&mut grid)
        .unwrap();
    let plane = object(loom_scene_3d::generated_mesh(grid, Trust::App).unwrap(), 0.);
    for (order, budget, expected) in [
        ([model.clone(), plane.clone()], 2, vec![(1, 1)]),
        ([plane.clone(), model.clone()], 2, vec![(2, 1)]),
        ([model, plane], 3, vec![(2, 1), (1, 1)]),
    ] {
        assert_eq!(calls(&plan(order.into(), budget)), expected);
    }
}

#[test]
fn fifty_characters_share_one_upload_and_cost_no_draws_outside_the_frustum() {
    let mut assets = Assets::<Rest>::default();
    let hero = assets
        .asset("hero.glb", None, Some(&demo_model(false)), Trust::App)
        .unwrap();
    let draw = |offset| {
        let actors:String=(0..50).map(|i|{
 let x=f64::from(i%10)*1.3-5.8;
 let z=f64::from(i/10)*1.4-2.8+offset;
 format!(r#"Model("hero.glb").position([{x},0,{z}]).play("walk", loop: true).id("c{i}") "#)
 }).collect();
        let mut stage = Stage::new(&format!(
            r#"Scene3D(camera: .perspective(fov: 48, position: [0,8,16], target: [0,1,0]), shadows: false) {{ {actors} }}.frame(width: 320,height: 320)"#
        ));
        stage
            .scene
            .model_resource("hero.glb", Some(hero.clone()))
            .unwrap();
        let view = stage.render(0., [120; 2]);
        assert_eq!(stage.scene.driver.scene.snapshot().models().len(), 50);
        view
    };
    let shown = draw(0.);
    let away = draw(100.);
    assert!(matches!(calls(&shown.draw).as_slice(),[(n,50)] if *n>0));
    let meshes = |p: &Picture| {
        p.draw
            .resources()
            .iter()
            .filter(|r| matches!(r, metal::Resource::Mesh(_)))
            .count()
    };
    assert_eq!(meshes(&shown), 1);
    assert_eq!(meshes(&away), 0);
    assert!(calls(&away.draw).is_empty());
}

#[test]
fn a_model_outlives_the_cache_only_while_a_scene_uses_it() {
    let mut assets = Assets::<Rest>::default();
    assets.register("hero.glb", Some(demo_model(false).into()));
    let load =
        |assets: &mut Assets<Rest>| assets.asset("hero.glb", None, None, Trust::App).unwrap();
    let original = load(&mut assets);
    let weak = Arc::downgrade(&original);
    let mut first = Stage::new(r#"Scene3D(shadows: false) { Model("hero.glb") }"#);
    let mut second = Stage::new(r#"Scene3D(shadows: false) { Model("hero.glb") }"#);
    first
        .scene
        .model_resource("hero.glb", Some(original))
        .unwrap();
    second
        .scene
        .model_resource("hero.glb", Some(load(&mut assets)))
        .unwrap();
    assert_eq!(assets.cached().0, 1);
    assets.clear_cache();
    assert_eq!(assets.cached(), (0, 0));
    drop(first);
    assert!(weak.upgrade().is_some());
    assert!(!calls(&second.render(0., [64; 2]).draw).is_empty());
    drop(second);
    assert!(weak.upgrade().is_none());
    assert!(!load(&mut assets).clips.is_empty());
}

#[test]
fn a_cached_app_asset_cannot_be_installed_in_a_user_scene() {
    let mut assets = Assets::<Rest>::default();
    assets.register("hero.glb", Some(demo_model(false).into()));
    let model = assets.asset("hero.glb", None, None, Trust::App).unwrap();
    let mut app = Stage::new(r#"Scene3D(shadows: false) { Model("hero.glb").id("hero") }"#);
    app.scene
        .model_resource("hero.glb", Some(model.clone()))
        .unwrap();
    assert!(!calls(&app.render(0., [96; 2]).draw).is_empty());
    for trust in [Trust::User, Trust::Untrusted] {
        let mut scene = DocumentScene::new(trust);
        assert!(
            assets
                .asset("hero.glb", Some("other"), None, trust)
                .is_err()
        );
        assert!(
            scene
                .model_resource("hero.glb", Some(model.clone()))
                .is_err()
        );
    }
    assert!(!calls(&app.render(0., [96; 2]).draw).is_empty());
}

#[test]
fn the_model_outline_keeps_part_ranges_and_bounds_without_geometry() {
    let bytes = demo_model(true);
    let payload = loom_model_payload::decode(&bytes, Trust::App.payload_limits()).unwrap();
    let model = ModelAsset::prepare(&payload, Trust::App).unwrap();
    let outline = model.outline();
    assert!(
        outline
            .meshes
            .iter()
            .all(|m| m.positions.is_empty() && m.indices.is_empty())
    );
    let mut checked = 0;
    for name in &model.joint_names {
        let full = model.part(name).unwrap();
        if full.pieces.is_empty() {
            continue;
        }
        let kept = outline.part(name).unwrap();
        assert_eq!(kept.pieces, full.pieces);
        assert_eq!(kept.triangles, full.triangles);
        assert_eq!(kept.bounds, full.bounds);
        checked += 1;
    }
    assert!(checked >= 4, "{checked} parts");
}
