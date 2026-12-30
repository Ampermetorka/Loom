use super::*;

#[test]
fn a_box_upload_cannot_be_used_for_its_replacement_sphere() {
    let bytes = compiled(
        r#"
state round = false
Scene3D(shadows: false) {
    if round { Mesh(.sphere) } else { Mesh(.box) }
}.frame(width: 100, height: 100)"#,
    );
    let mut page = open(&bytes, 100., 100.);
    let mut pictures = ready();
    let mut upload = |page: &Page<'_>| {
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        let meshes: Vec<_> = list(&pictures)
            .resources()
            .iter()
            .filter(|r| matches!(r, Resource::Mesh(_)))
            .collect();
        let [mesh] = meshes[..] else {
            panic!("expected a single mesh")
        };
        (mesh.id(), mesh.upload().unwrap().shape[3])
    };
    let (cube, indices) = upload(&page);
    assert_eq!(indices, 12 * 3);
    page.step(
        &[Event::Set(SlotId(0), Input::Bool(true))],
        &[],
        sized(100., 100.),
        &mut Lines,
    )
    .unwrap();
    let (sphere, indices) = upload(&page);
    assert_ne!(cube, sphere);
    assert!(indices / 3 > 12);
}

#[test]
fn a_plain_scene_uses_native_metal_only_when_available() {
    let bytes = compiled(r##"Scene3D(background: "#000") { Mesh(.box) }.frame(height: 100)"##);
    let page = open(&bytes, 100., 100.);
    for available in [true, false] {
        let mut pictures = if available {
            ready()
        } else {
            ScenePictures::default()
        };
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        assert_eq!(
            (pictures.lists().len(), pictures.images().len()),
            if available { (1, 0) } else { (0, 1) }
        );
    }
}

#[test]
fn the_host_that_leaves_files_to_the_plugin_skips_only_the_model() {
    for (node, expected_lists) in [(r#"Model("star.glb")"#, 0), ("Mesh(.box)", 1)] {
        let bytes = compiled(&format!(
            r##"Scene3D(background: "#000") {{ {node} }}.frame(height: 100)"##
        ));
        let page = open(&bytes, 100., 100.);
        let mut pictures = ready();
        pictures.leaves_files = true;
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        assert_eq!(pictures.lists().len(), expected_lists);
        assert!(pictures.images().is_empty());
    }
}

#[test]
fn hiding_a_scene_drops_its_draw_list_and_does_not_release_the_next_one() {
    let bytes = compiled(
        r#"
state shown = true
VStack {
    if !shown { Rect().frame(width: 100, height: 400) }
    Scene3D(shadows: false) { Mesh(.box) }.frame(width: 100, height: 100)
}.frame(width: 100, height: 100, alignment: .top).clip()"#,
    );
    let mut page = open(&bytes, 100., 100.);
    let mut pictures = ready();
    pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
    let old = Arc::downgrade(list(&pictures));
    for shown in [false, false, false, false, true] {
        page.step(
            &[Event::Set(SlotId(0), Input::Bool(shown))],
            &[],
            sized(100., 100.),
            &mut Lines,
        )
        .unwrap();
        pictures.prepare(&page.snapshot().unwrap(), 1.).unwrap();
        assert!(old.upgrade().is_none());
        if !shown {
            assert!(pictures.images().is_empty() && pictures.lists().is_empty());
            assert_eq!(pictures.raster_bytes(), 0);
        }
    }
    let next = Arc::downgrade(list(&pictures));
    assert!(next.upgrade().is_some());
    drop(pictures);
    assert!(next.upgrade().is_none());
}

#[test]
fn a_box_is_attached_only_to_its_own_scene() {
    let a = compiled(r#"Scene3D { Mesh(.box).id("alpha") }"#);
    let b = compiled(r#"Scene3D { Mesh(.box).id("beta") }"#);
    let first = open(&a, 100., 100.);
    let second = open(&b, 100., 100.);
    let root = |page: &Page<'_>| {
        page.snapshot()
            .unwrap()
            .session
            .instances()
            .iter()
            .position(|e| e.kind == 24)
            .unwrap() as u32
    };
    let child = first.named_descendant("alpha", root(&first)).unwrap();
    assert_eq!(first.named_instance("alpha"), Some(child));
    assert_eq!(second.named_descendant("alpha", root(&second)), None);
    assert!(second.named_descendant("beta", root(&second)).is_some());
}

#[path = "transfer/ascii.rs"]
mod ascii;
