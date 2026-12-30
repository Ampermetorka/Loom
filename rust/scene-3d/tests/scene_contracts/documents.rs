use super::*;
use loom_compiler::{PropKey, PropValue, Value as Source};
use loom_runtime::{
    binary::Constants,
    layout::style::key,
    model::{PropertyValue, SlotId, Value},
    session::{Event, Input},
};

fn same_value(table: &Constants<'_>, source: &Source, loaded: Value) {
    match (source, loaded) {
        (Source::Null, Value::Null) => (),
        (Source::Bool(a), Value::Bool(b)) => assert_eq!(*a, b),
        (Source::Int(a), Value::Int(b)) => assert_eq!(*a, b),
        (Source::Double(a), Value::Double(b)) => assert_eq!(a.to_bits(), b.to_bits()),
        (Source::String(a), Value::String(b)) => assert_eq!(Some(a.as_ref()), table.string(b)),
        (Source::List(a), Value::List(b)) => {
            let items = table.list(b).unwrap();
            assert_eq!(a.len(), items.len());
            for (left, &right) in a.iter().zip(items) {
                same_value(table, left, right);
            }
        }
        (Source::Record(a), Value::Record(b)) => {
            let (keys, values) = table.record(b).unwrap();
            assert_eq!(a.len(), keys.len());
            for (&key, &value) in keys.iter().zip(values) {
                same_value(table, a.get(table.string(key).unwrap()).unwrap(), value);
            }
        }
        _ => panic!("different constant: {source:?} and {loaded:?}"),
    }
}

fn round_trip(source: &str) -> Session<'static> {
    let before = document(source).unwrap();
    let bytes = before.encoded().unwrap();
    let loaded = decode(&bytes, DecodeProfile::Bundled).unwrap();
    assert!(before.state.is_empty() && loaded.slots.is_empty());
    assert!(before.actions.is_empty() && loaded.program.actions.is_empty());
    assert!(before.exprs.is_empty() && loaded.program.expressions.is_empty());
    assert!(before.sources.is_empty() && loaded.sources.is_empty());
    assert!(before.functions.is_empty() && loaded.functions.is_empty());
    assert!(before.handlers.is_empty() && loaded.handlers.is_empty());
    assert!(before.extra.is_none());
    if let Some(meta) = loaded.meta {
        same_value(
            &loaded.constants,
            &Source::Record(before.meta.clone()),
            meta,
        );
    } else {
        assert!(before.meta.is_empty());
    }
    assert_eq!(loaded.root.0, before.root as u32);
    assert_eq!(
        loaded.constants.string(loaded.title),
        Some(before.title.as_ref())
    );
    let tree = &loaded.tree;
    assert_eq!(before.nodes.len(), tree.nodes.len());
    for (original, node) in before.nodes.iter().zip(&tree.nodes) {
        assert_eq!(
            (original.kind as u8, original.locals),
            (node.kind, node.locals)
        );
        let children = node.children.slice(&tree.children).unwrap();
        assert!(
            children
                .iter()
                .map(|child| child.0 as i32)
                .eq(original.children.iter().copied())
        );
        let properties = node.properties.slice(&tree.properties).unwrap();
        assert_eq!(properties.len(), original.props.len());
        for (a, b) in original.props.iter().zip(properties) {
            assert_eq!(a.key as u16, b.key);
            match (&a.value, b.value) {
                (PropValue::Constant(source), PropertyValue::Constant(value)) => {
                    same_value(&loaded.constants, source, value)
                }
                pair => panic!("unexpected property {pair:?}"),
            }
        }
    }
    Session::open(loaded.into_owned(), loom_runtime::model::Trust::App).unwrap()
}

#[test]
fn the_voxel_page_keeps_every_node_link_and_constant() {
    let page = round_trip(
        r##"
voxels crate(palette: ["w": "#c8874a", "d": "#8a5a2e"], size: [2, 2, 2], data: """
wd wd
dd ww
""", scale: 0.5)
Scene3D(camera: .follow("hero", offset: [0, 6, 6], smoothing: 0.2), background: "#bfe3ff", fog: [8, 30]) {
 Light(.directional, intensity: 0.8, direction: [-1, -2, -1])
 Voxels("crate").position([1, 0, 2]).id("hero")
 Group { Mesh(.sphere).size(0.5).material(.pbr("#4f7cff", roughness: 0.3)) }.position([0, 1, 0])
}.frame(height: 200)"##,
    );
    assert_eq!(DocumentScene::containers(&page, 0, None, 4).len(), 1);
    assert_eq!(
        page.properties()
            .iter()
            .filter(|p| p.key == key::NODE3D)
            .count(),
        4
    );
}

#[test]
fn legacy_perspective_content_never_starts_a_scene() {
    assert_eq!(key::SCENE3D, PropKey::Allow as u16 + 1);
    assert_eq!(key::NODE3D, PropKey::Allow as u16 + 2);
    let page = round_trip(
        r#"VStack { Text("a"); Scene3D(perspective: 400) { Rect().frame(width: 10, height: 10) } }"#,
    );
    assert!(
        page.document()
            .tree
            .properties
            .iter()
            .all(|p| !matches!(p.key, key::SCENE3D | key::NODE3D))
    );
    assert!(DocumentScene::containers(&page, 0, None, 4).is_empty());
}

#[test]
fn literal_and_run_length_voxels_preserve_cell_order() {
    use loom_terrain_particles::primitives::VoxelModel;
    let decode = |size, grid: &str| VoxelModel::decode(size, &[0, 0xff0000], grid.as_bytes(), 1.);
    let size = [2, 1, 2];
    assert_eq!(decode(size, "ABAB").unwrap().cells(), [0, 1, 0, 1]);
    assert_eq!(decode(size, "3BA").unwrap().cells(), [1, 1, 1, 0]);
    for grid in ["AB", "9B", "4C", "99999999999999999999B"] {
        assert!(decode(size, grid).is_none(), "{grid}");
    }
    assert!(decode([200, 1, 1], "200B").is_none());
}

#[test]
fn malformed_modifiers_leave_the_terrain_and_its_neighbors_in_the_scene() {
    use Input::*;
    let mut stage = Stage::new(
        r##"
state a = 0
Scene3D(camera: .perspective(fov: a)) {
 Mesh(.box).position(a).rotation(a).scale(a).size(a).material(a).color(a).move(a, wrap: a).tag(a).id("x")
 Light(.point, color: a, intensity: a, range: a)
 Voxels(palette: ["x": "#fff"], size: [1, 1, 1], data: "x").scale(a)
 Terrain(size: a, height: a, cell: a, step: a, style: a, colors: a, steep: a)
}.frame(height: 100)"##,
    );
    for value in [
        Null,
        Int(-3),
        Double(f64::NAN),
        Double(f64::INFINITY),
        Double(1e300),
        Text("#zzz"),
        List(&[]),
        List(&[Int(1), Text("x"), Null]),
        Record(&[("case", Text("pbr")), ("roughness", Double(-9.))]),
    ] {
        stage.session.step(&[Event::Set(SlotId(0), value)]).unwrap();
        let frame = stage
            .scene
            .frame_session(
                &stage.session,
                1,
                stage.root,
                1. / 60.,
                [100.; 2],
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap();
        assert_eq!(frame.snapshot.rejected, 0);
        assert_eq!(frame.picture.instances.len(), 3);
        let count = (0..16).filter(|&i| frame.snapshot.at(i).is_some()).count();
        assert_eq!(count, 4);
        assert!(
            matches!(stage.scene.world_query(stage.session.values(),"g3d.height",&[Value::Int(0);2]),Some(loom_scene_3d::GameAnswer::Height(y)) if y.is_finite())
        );
    }
}
