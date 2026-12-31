use super::*;
use loom_raster_3d::math::transform;
use loom_scene_3d::PanelView;

fn panels(screen: &Screen, scene: &mut DocumentScene) -> Vec<PanelView> {
    let snapshot = screen.page.snapshot().unwrap();
    let root = DocumentScene::containers(snapshot.session, 0, None, 1)[0];
    scene
        .frame(&snapshot, root, 0., [400., 300.], &mut NoPhysics, &mut Rest)
        .unwrap()
        .panels
        .to_vec()
}

fn center(panel: &PanelView) -> [f64; 2] {
    let [left, top, width, height] = panel.frame;
    let [x, y, _, w] = transform(panel.placement.matrix, [0., 0., 0., 1.]);
    [
        left + width / 2. + f64::from(x / w),
        top + height / 2. + f64::from(y / w),
    ]
}

#[test]
fn the_first_placement_already_uses_the_projected_frame_and_follows_group_visibility() {
    for mode in [".layers", ".texture"] {
        let mut screen = open(&format!(
            r#"
 state show = false
 state visible = true
 Scene3D(camera: .perspective(fov: 40,position: [0,6,8],target: [0,0,0]),shadows: false) {{
 Mesh(.plane).size([20,1,20])
 if show {{
 Group {{
 Panel3D({mode},width: 2) {{ Text("ring").padding(8).id("label") }}.id("ring").position([3,0.05,1]).rotation([-90,0,0])
 }}.visible(visible)
 }}
 }}.frame(width: 400,height: 300)"#
        ));
        let mut scene = DocumentScene::new(Trust::App);
        assert!(panels(&screen, &mut scene).is_empty());
        screen.set("show", Input::Bool(true));
        let panel = screen.page.named_instance("ring").unwrap();
        let label = screen.page.named_instance("label").unwrap();
        let snapshot = screen.page.snapshot().unwrap();
        let page = snapshot.display.drawing().unwrap();
        assert!(
            page.commands
                .iter()
                .all(|c| c.instance != panel && c.instance != label),
            "{mode}"
        );
        let contents = loom_runtime::display::Display::panel(
            snapshot.layout,
            panel as usize,
            snapshot.display.surface().unwrap().1,
        )
        .unwrap();
        assert!(
            contents
                .drawing()
                .unwrap()
                .commands
                .iter()
                .any(|c| c.instance == label),
            "{mode}"
        );
        for shown in [true, false, true] {
            screen.set("visible", Input::Bool(shown));
            let views = panels(&screen, &mut scene);
            let [card] = views.as_slice() else { panic!() };
            assert_eq!(card.placement.visible, shown);
            assert_eq!(card.placement.hittable(), shown);
            if shown {
                assert_ne!(card.placement.matrix, loom_scene_3d::IDENTITY);
                let place = center(card);
                assert!(place[0] > 250. && place[1] > 150., "{place:?}");
                let (local, _) = card.hit(place).unwrap();
                for i in 0..2 {
                    assert!((local[i] - card.frame[i + 2] / 2.).abs() < 0.01);
                }
            }
        }
    }
}

#[test]
fn a_texture_panel_delivers_its_contents_in_the_scene_pass() {
    let screen = open(
        r#"Scene3D(camera: .ortho(size: 4,position: [0,0,5]), shadows: false) {
 Panel3D(.texture,width: 2) { Rect().fill(.red).frame(width: 40,height: 40) }.frame(width: 40,height: 40).material(.unlit)
 }.frame(width: 400,height: 300)"#,
    );
    let mut pictures = ready();
    let mut requested = Vec::new();
    pictures
        .prepare_panels(&screen.page.snapshot().unwrap(), 1., false, |element, _| {
            requested.push(element);
            Ok(Some(
                PanelTexture::sprite(40, 40, [255, 0, 0, 255].repeat(1600)).unwrap(),
            ))
        })
        .unwrap();
    assert_eq!(requested.len(), 1);
    let draw = single(&pictures);
    assert!(draw.resources().iter().any(|r| {
        r.upload()
            .unwrap()
            .bytes
            .starts_with(&[255, 0, 0, 255, 255, 0, 0, 255])
    }));
}

#[test]
fn the_button_in_a_projected_panel_is_hit_and_a_plain_label_is_not_a_control() {
    let mut screen = open(
        r#"
 state pressed = 0
 Scene3D(camera: .ortho(size: 8, position: [0,10,0.01], target: [0,0,0]), shadows: false) {
 Mesh(.box).size([2,1,2]).position([-2.5,0.5,0]).id("bed")
 Mesh(.box).size([2,1,2]).position([0,0.5,0]).id("well")
 Mesh(.box).size([2,1,2]).position([2.5,0.5,0]).id("barn")
 Panel3D(.layers,width: 1.6,depth: .front) { Text("Ann Lee").padding(6) }.position([-2.5,1.2,0]).rotation([-90,0,0])
 Panel3D(.layers,width: 1.6,depth: .front) { Button("Sell") { pressed += 1 }.id("sell").padding(6) }.position([0,1.2,0]).rotation([-90,0,0])
 Panel3D(.layers,width: 1.6,depth: .front) { Button("Pass") { pressed += 10 }.id("pass").padding(6) }.position([2.5,1.2,0]).rotation([-90,0,0]).hoverable(false)
 }.frame(width: 400,height: 300)"#,
    );
    let mut scene = DocumentScene::new(Trust::App);
    let mut views = panels(&screen, &mut scene);
    views.sort_by(|a, b| center(a)[0].total_cmp(&center(b)[0]));
    assert_eq!(views.len(), 3);
    let poses: Vec<_> = views
        .iter()
        .map(|card| {
            let m = card.placement.matrix.map(|row| row.map(f64::from));
            let pose = [0, 1, 3].map(|i| [m[i][0], m[i][1], m[i][3]]);
            (card.element as u32, pose.concat().try_into().unwrap())
        })
        .collect();
    let sell = screen.page.named_instance("sell").unwrap();
    for (i, panel) in views.iter().enumerate() {
        let [x, y] = center(panel);
        let hits = screen.page.transformed_hits_at(at(x, y), &poses).unwrap();
        assert_eq!(hits.iter().any(|hit| hit.instance == sell), i == 1);
        if let Some(hit) = hits.iter().find(|hit| hit.instance == sell) {
            let event = loom_runtime::session::Event::Activate {
                instance: hit.instance,
                property: loom_compiler::PropKey::OnTap as u16,
            };
            screen
                .page
                .step(&[event], &[], screen.surface, &mut desktop_input::Host)
                .unwrap();
        }
        let (name, _) = scene.pointer_hit([x, y], true).unwrap();
        assert_eq!(name, ["bed", "well", "barn"][i]);
    }
    assert_eq!(screen.value("pressed"), loom_runtime::model::Value::Int(1));
}

#[test]
fn both_scenes_use_page_coordinates_and_a_miss_in_the_tool_is_empty() {
    let mut screen = open(FARM);
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let ids: Vec<_> = pictures
        .lists()
        .iter()
        .map(|list| {
            screen.page.session().instances()[list.instance as usize]
                .identity
                .0
        })
        .collect();
    let [farm, tool] = ids[..] else { panic!() };
    let barn = [200., 150.];
    let box_at = [340., 240.];
    for (id, point, wanted) in [
        (tool, box_at, Some("tool")),
        (farm, barn, Some("barn")),
        (tool, [286., 186.], None),
    ] {
        assert!(
            screen.page.scene_pointer(id, 0, point).is_some(),
            "{id} {point:?} {ids:?}"
        );
        let tap = screen.page.scene_pointer(id, 2, point);
        assert_eq!(
            tap.as_ref().map(|(event, name, _)| (*event, name.as_str())),
            wanted.map(|s| ("tap3d", s))
        );
    }
    for (id, point, wanted) in [
        (tool, box_at, "tool"),
        (tool, barn, ""),
        (farm, barn, "barn"),
        (farm, [-1.; 2], ""),
        (tool, box_at, "tool"),
    ] {
        let (event, name, _) = screen.page.scene_pointer(id, 3, point).unwrap();
        assert_eq!((event, name.as_str()), ("hover3d", wanted));
        assert!(screen.page.scene_pointer(id, 3, point).is_none());
    }
}

#[test]
fn a_stationary_pointer_waits_for_release_before_reporting_a_new_camera_target() {
    let mut screen = open(
        r#"
 state camX = 0.0
 on hover3d(id,x,y,z) {}
 on tap3d(id,x,y,z) {}
 Scene3D(camera: .ortho(size: 8,position: [camX,10,0.01],target: [camX,0,0]),shadows: false) {
 Mesh(.box).size([2,1,2]).position([-2,0.5,0]).id("a")
 Mesh(.box).size([2,1,2]).position([2,0.5,0]).id("b")
 }.frame(width: 400,height: 300)"#,
    );
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let scene = screen.page.session().instances()[pictures.lists()[0].instance as usize]
        .identity
        .0;
    let point = [125., 150.];
    assert_eq!(screen.page.scene_pointer(scene, 3, point).unwrap().1, "a");
    assert!(screen.page.scene_pointer(scene, 0, point).is_some());
    for step in 1..=8 {
        screen.set("camX", Input::Double(f64::from(step) / 2.));
        show(&mut pictures, &screen);
        assert!(screen.page.scene_pointer(scene, 3, point).is_none());
    }
    screen.page.scene_pointer(scene, 8, point);
    assert_eq!(screen.page.scene_pointer(scene, 3, point).unwrap().1, "b");
}

#[test]
fn views_on_a_turned_panel_and_their_popovers_are_where_the_scene_shows_them() {
    let mut screen = open(
        r#"Scene3D(camera: .perspective(fov: 60,position: [0,0,4],target: [0,0,0]),shadows: false) {
 Panel3D(.texture,width: 1) {
 ZStack(alignment: .bottomLeading) {
 Rect().fill(.red).id("card").onTap { emit("tap") }
 Rect().fill(.blue).frame(width: 20,height: 20).id("corner").onTap { emit("corner") }
 }.frame(width: 100,height: 100)
 }.position([0.5,-0.4,0]).rotation([0,60,0])
 }.frame(width: 400,height: 300)"#,
    );
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let scale = 150. / 30_f64.to_radians().tan();
    let (sin, cos) = 60_f64.to_radians().sin_cos();
    for (name, middle, size) in [("card", 0., 1.), ("corner", -0.4, 0.2)] {
        let view = screen.page.named_instance(name).unwrap();
        let frame = screen.page.inspected_frame(view).unwrap();
        let anchor = screen.page.anchor(view, None).unwrap().unwrap();
        let ring = screen.page.tab_ring(view, None).unwrap().frame;
        let (x, y, depth) = (0.5 + middle * cos, 0.4 - middle, 4. + middle * sin);
        let width = size * scale * (cos / depth - x * sin / depth.powi(2));
        let height = size * scale * (1. / depth + y * sin / depth.powi(2));
        let expected = [
            200. + x / depth * scale - width / 2.,
            150. + y / depth * scale - height / 2.,
            width,
            height,
        ];
        for found in [
            [frame.x, frame.y, frame.width, frame.height],
            [anchor.x, anchor.y, anchor.width, anchor.height],
            [ring.x + 3., ring.y + 3., ring.width - 6., ring.height - 6.],
        ] {
            for (a, b) in found.into_iter().zip(expected) {
                assert!((a - b).abs() < 0.01, "{name} {found:?} {expected:?}");
            }
        }
    }
}
