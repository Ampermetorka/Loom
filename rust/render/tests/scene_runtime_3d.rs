#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_render::scene_pictures::ScenePictures;
use loom_runtime::{
    access::AccessHost,
    controls::Point,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust as SceneTrust};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compile(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}

#[test]
fn spatial_paused_reflects_live_scene3d_record() {
    let bytes = compile(
        r#"
state paused = false
Scene3D(paused: paused) { Mesh(.box).id("box") }.frame(width: 64, height: 64)
"#,
    );
    let surface = Surface {
        viewport: Size { width: 64., height: 64. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scene = DocumentScene::new(SceneTrust::App);
    let snap = page.snapshot().unwrap();
    let root = snap.session.instances().iter().position(|e| e.kind == 24).unwrap();
    scene
        .frame(&snap, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(!scene.driver.paused);
    assert_eq!(scene.driver.listener().map(|(_, paused)| paused), Some(false));

    page.step(&[Event::Set(SlotId(0), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    let snap = page.snapshot().unwrap();
    scene
        .frame(&snap, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(scene.driver.paused);
    assert_eq!(scene.driver.listener().map(|(_, paused)| paused), Some(true));
}

#[test]
fn dispatch_physics_events_handles_settle_reentrancy_safely() {
    let bytes = compile(
        r#"
state shown = true
state settled = 0
on settle3d() {
    settled += 1
    shown = false
}
VStack {
    if shown {
        Scene3D(shadows: false) {
            Mesh(.plane).size([10, 1, 10]).body3d(.static).id("floor")
            Mesh(.sphere).position([0, 1.5, 0]).body3d(.dynamic).id("ball")
        }.frame(width: 64, height: 64)
    }
}
"#,
    );
    let mut surface = Surface {
        viewport: Size { width: 64., height: 64. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    for _ in 0..240 {
        surface.now += 1. / 60.;
        let frame = page.step(&[], &[], surface, &mut Host).unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
    }
    let snap = page.snapshot().unwrap();
    assert_eq!(snap.session.values().double(snap.session.state()[1]), Some(1.));
    assert_eq!(snap.session.state()[0], Value::Bool(false));
    assert!(!page.snapshot().unwrap().session.scene_moving());
}

#[test]
fn scene_settles_when_config_changes_in_the_same_frame() {
    let bytes = compile(
        r#"
state gust = 0
state settled = 0
on settle3d() { settled += 1 }
Scene3D(shadows: false, gust: gust) {
    Mesh(.plane).size([10, 1, 10]).body3d(.static).id("floor")
    Mesh(.sphere).position([0, 1.5, 0]).body3d(.dynamic).id("ball")
}.frame(width: 64, height: 64)
"#,
    );
    let mut surface = Surface {
        viewport: Size { width: 64., height: 64. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    let mut settled = 0.;
    for step in 0..600 {
        if settled > 0. {
            break;
        }
        surface.now += 1. / 60.;
        let frame = page
            .step(&[Event::Set(SlotId(0), Input::Int(step % 2))], &[], surface, &mut Host)
            .unwrap();
        scenes.prepare_frame(&frame, 1., true).unwrap();
        settled = frame.session.values().double(frame.session.state()[1]).unwrap();
    }
    assert_eq!(settled, 1.);
    assert!(!page.snapshot().unwrap().session.scene_moving());
}

#[test]
fn tick_budget_uses_single_game_budget_on_scene_driver() {
    let bytes = compile(
        r#"
import g3d
state budget = nil
on check() { budget = g3d.tickBudget() }
Scene3D(tickBudget: 1.5) { Mesh(.box).id("box") }.frame(width: 64, height: 64)
"#,
    );
    let surface = Surface {
        viewport: Size { width: 64., height: 64. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    let frame = page
        .step(&[Event::Handler("check", &[])], &[], surface, &mut Host)
        .unwrap();
    let values = frame.session.values();
    let Value::Record(record) = frame.session.state()[0] else {
        panic!("expected budget record");
    };
    let (keys, fields) = values.record(record).unwrap();
    let budget_ms = keys
        .iter()
        .zip(fields)
        .find(|&(&k, _)| values.string(k).unwrap() == "budgetMs")
        .and_then(|(_, &v)| values.double(v))
        .unwrap();
    assert!((budget_ms - 1.5).abs() < 0.0001);
}

#[test]
fn pointer_interaction_handles_grab_tap_slop_and_hover_paused() {
    let bytes = compile(
        r#"
state paused = false
on tap3d(id, x, y, z) {}
on hover3d(id, x, y, z) {}
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), gravity: [0, 0, 0], shadows: false) {
    Mesh(.box).size(1).position([0, 0, 0]).body3d(.dynamic, drag: true).id("cube")
}.hoverPaused(paused).frame(width: 100, height: 100)
"#,
    );
    let surface = Surface {
        viewport: Size { width: 100., height: 100. },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes.prepare_frame(&page.snapshot().unwrap(), 1., true).unwrap();
    let identity = page
        .snapshot()
        .unwrap()
        .session
        .instances()
        .iter()
        .find(|e| e.kind == 24)
        .unwrap()
        .identity
        .0;

    assert!(page.scene_pointer(identity, 0, [50., 50.]).is_some());
    assert!(page.scene_pointer(identity, 1, [75., 50.]).is_some());
    assert!(page.scene_pointer(identity, 2, [75., 50.]).is_none());

    assert!(page.scene_pointer(identity, 0, [10., 10.]).is_some());
    assert!(page.scene_pointer(identity, 1, [20., 10.]).is_none());
    assert!(page.scene_pointer(identity, 2, [10., 10.]).is_none());

    let hover = page.scene_pointer(identity, 3, [50., 50.]).unwrap();
    assert_eq!(hover.0, "hover3d");
    assert_eq!(hover.1, "cube");

    let frame = page
        .step(&[Event::Set(SlotId(0), Input::Bool(true))], &[], surface, &mut Host)
        .unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    assert!(page.scene_pointer(identity, 3, [200., 200.]).is_none());

    let frame = page
        .step(&[Event::Set(SlotId(0), Input::Bool(false))], &[], surface, &mut Host)
        .unwrap();
    scenes.prepare_frame(&frame, 1., true).unwrap();
    let leave = page.scene_pointer(identity, 3, [200., 200.]).unwrap();
    assert_eq!(leave.0, "hover3d");
    assert_eq!(leave.1, "");
}

fn panel_hits(nodes: &str, points: &[[f64; 2]]) -> Vec<Vec<&'static str>> {
    let bytes = compile(&format!(
        r##"
state near = false
VStack(spacing: 0) {{
    Rect().frame(width: 200, height: 30)
    Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) {{ {nodes} }}.frame(width: 200, height: 200)
}}
"##
    ));
    let surface = Surface {
        viewport: Size {
            width: 200.,
            height: 230.,
        },
        ..Surface::default()
    };
    let mut page = Page::open_owned(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut scenes = ScenePictures::default();
    scenes
        .prepare_frame(&page.snapshot().unwrap(), 1., true)
        .unwrap();
    let names = ["one", "two"].map(|name| (page.named_instance(name), name));
    points
        .iter()
        .map(|&[x, y]| {
            let hits = page.hits_at(Point { x, y }).unwrap();
            hits.iter()
                .filter_map(|hit| {
                    names
                        .iter()
                        .find(|(at, _)| *at == Some(hit.instance))
                        .map(|(_, name)| *name)
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_view_in_a_panel_is_hit_where_the_camera_shows_it() {
    let panel = |id: &str, look: &str| {
        format!(
            r##"Panel3D(.texture, width: 2) {{ Rect().fill("#ff0000").frame(width: 40, height: 40).id("{id}") }}.frame(width: 100, height: 100){look}; "##
        )
    };
    let points = [[100., 130.], [100., 100.], [20., 50.], [165., 130.]];
    let nothing: Vec<&str> = Vec::new();
    let one = vec!["one"];
    let hits = panel_hits(&panel("one", ""), &points);
    assert_eq!(
        hits,
        [
            one.clone(),
            nothing.clone(),
            nothing.clone(),
            nothing.clone()
        ]
    );
    let moved = panel_hits(&panel("one", ".position([1.3, 0, 0])"), &points);
    assert_eq!(
        moved,
        [
            nothing.clone(),
            nothing.clone(),
            nothing.clone(),
            one.clone()
        ]
    );
    for look in [".hoverable(false)", ".visible(false)"] {
        assert_eq!(
            panel_hits(&panel("one", look), &points),
            vec![nothing.clone(); 4],
            "{look}"
        );
    }
    let wall = r#"Mesh(.box).size([4, 4, 0.2]).position([0, 0, 3]); "#;
    assert_eq!(
        panel_hits(&format!("{wall}{}", panel("one", "")), &points),
        vec![nothing; 4]
    );
}

#[test]
fn the_nearest_panel_is_hit_first_whatever_the_order_in_the_document() {
    for (first, second, expected) in [(0., 1., ["two", "one"]), (1., 0., ["one", "two"])] {
        let nodes: String = [("one", first), ("two", second)]
            .iter()
            .map(|(id, z)| format!(r##"Panel3D(.texture, width: 2) {{ Rect().fill("#ff0000").id("{id}") }}.frame(width: 100, height: 100).position([0, 0, {z}]); "##))
            .collect();
        assert_eq!(panel_hits(&nodes, &[[100., 130.]]), [expected.to_vec()]);
    }
}
