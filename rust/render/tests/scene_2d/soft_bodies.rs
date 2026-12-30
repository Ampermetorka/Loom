use super::{stage::*, *};
use loom_runtime::display::MaskOperand;

fn opened(source: &str) -> Stage {
    stage(source, Trust::App, 440., 480.)
}

fn texts(list: &Is) -> Vec<&str> {
    list.list()
        .iter()
        .map(|item| {
            let Is::Text(text) = item else { panic!() };
            &**text
        })
        .collect()
}

#[test]
fn a_page_hears_sensors_sleep_wake_and_breaks_and_a_thin_platform_holds() {
    let mut page = opened(
        r#"
import p2d
state entered = false
state exited = false
state sleeping = false
state woke = false
state broken = false
state impulse = 0
on physicsSensorEnter(id, other) { if id == "gate" && other == "ball" { entered = true } }
on physicsSensorExit(id, other) { if id == "gate" && other == "ball" { exited = true } }
on physicsSleep(id) { if id == "ball" { sleeping = true } }
on physicsWake(id) { if id == "ball" { woke = true } }
on physicsBreak(id, kind, amount) { if id == "fragile" && kind == "body" { broken = true } }
on physicsContactImpulse(a, b, amount) { if a == "fragile" || b == "fragile" { impulse = amount } }
Physics(gravity: [0, 750]) {
    Rect().frame(width: 100, height: 20).offset(x: 70, y: 102).body(.sensor).id("gate")
    Rect().frame(width: 100, height: 12).offset(x: 70, y: 185).body(.static, oneWay: true).id("platform")
    Circle().frame(width: 20, height: 20).offset(x: 110, y: 225).body(.dynamic, velocity: [0, -525]).id("ball")
    Rect().frame(width: 32, height: 32).offset(x: 230, y: 52).body(.breakable, breakImpulse: 0.005).id("fragile")
}.frame(width: 340, height: 330)
"#,
    );
    page.run(240, 60.);
    for name in ["entered", "exited", "sleeping", "broken"] {
        assert_eq!(page.state(name), Is::Bool(true), "{name}");
    }
    assert!(page.state("impulse").number() > 0.);
    close(page.body("ball", "y"), 175., 1.);
    let region = [95, 160, 128, 199].map(Input::Int);
    assert_eq!(page.ask("p2d.regionQuery", &region), Is::texts(&["ball", "platform"]));
    page.act("p2d.push", &[Input::Text("ball"), Input::Int(0), Input::Int(-100)]);
    page.tick(1. / 30.);
    assert_eq!(page.state("woke"), Is::Bool(true));
}

fn outline(page: &Stage, id: &str) -> Option<[f64; 4]> {
    let instance = page.page.named_instance(id)?;
    let identity = page.page.session().instances()[instance as usize].identity;
    page.scene(|scene| {
        let shift = scene.body_pose(identity)?;
        let data = scene.masks.iter().find_map(|mask| match mask {
            MaskOperand::Path { data, .. } => Some(data.clone()),
            _ => None,
        })?;
        let points: Vec<[f64; 2]> = data
            .split(['M', 'L', 'Z'])
            .filter(|point| !point.is_empty())
            .map(|point| {
                let (x, y) = point.split_once(' ').unwrap();
                [x, y].map(|n| n.trim().parse::<f64>().unwrap())
            })
            .collect();
        let edge = |axis: usize, pick: fn(f64, f64) -> f64, from| {
            points.iter().map(|point| point[axis]).fold(from, pick) + shift[axis]
        };
        Some([
            edge(0, f64::min, f64::INFINITY),
            edge(1, f64::min, f64::INFINITY),
            edge(0, f64::max, f64::NEG_INFINITY),
            edge(1, f64::max, f64::NEG_INFINITY),
        ])
    })
}

#[test]
fn a_region_finds_the_drawn_soft_body_in_both_directions() {
    let mut page = opened(
        r#"
Physics(gravity: [0, 0], bounds: false) {
    Circle().frame(width: 50, height: 50).offset(x: 80, y: 30).body(.soft).id("soft")
}.frame(width: 180, height: 120)
"#,
    );
    page.tick(1. / 60.);
    let [left, top, right, bottom] = outline(&page, "soft").unwrap();
    for (edge, wanted) in [(left, 80.), (top, 30.), (right, 130.), (bottom, 80.)] {
        close(edge, wanted, 0.01);
    }
    let (x, y) = ((left + right) / 2., (top + bottom) / 2.);
    let region = |corners: [f64; 4]| page.ask("p2d.regionQuery", &corners.map(Input::Double));
    assert_eq!(region([x - 1., y - 1., x + 1., y + 1.]), Is::texts(&["soft"]));
    assert_eq!(region([x + 1., y + 1., x - 1., y - 1.]), Is::texts(&["soft"]));
    assert_eq!(region([-20., -20., -10., -10.]), Is::List(vec![]));
}

#[test]
fn the_gallery_pages_run_and_report_the_cost_of_a_frame() {
    for (name, source, bodies) in [
        ("fields-buoyancy", include_str!("../../../../Tests/Fixtures/gallery/physics-fields-buoyancy/page.loom"), &[][..]),
        ("fluids-particles", include_str!("../../../../Tests/Fixtures/gallery/physics-fluids-particles/page.loom"), &["water", "sand"]),
        ("joint-playground", include_str!("../../../../Tests/Fixtures/gallery/physics-joint-playground/page.loom"), &[]),
        ("ropes-cloth", include_str!("../../../../Tests/Fixtures/gallery/physics-ropes-cloth/page.loom"), &["chain", "net"]),
        ("soft-bodies", include_str!("../../../../Tests/Fixtures/gallery/physics-soft-bodies/page.loom"), &["air", "jelly"]),
    ] {
        let mut page = opened(source);
        assert!(page.usage().bodies > 0, "{name}");
        for id in bodies {
            assert!(page.body(id, "x").is_finite(), "{name} {id}");
        }
        let mut times = Vec::new();
        for frame in 0..240 {
            if frame % 45 == 0 {
                page.act("p2d.wake", &[]);
            }
            let start = std::time::Instant::now();
            page.tick(1. / 60.);
            if frame >= 20 {
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        println!("physics2-bench {name} median={} ms p95={} ms", times[times.len() / 2], times[209]);
    }
}

#[test]
fn a_soft_body_is_clipped_to_its_outline_and_leaves_with_its_scene() {
    let mut page = opened(
        r#"
state shown = true
if shown {
    Physics { Circle().frame(width: 50, height: 50).body(.soft).id("soft") }.frame(width: 180, height: 120)
}
"#,
    );
    page.tick(1. / 60.);
    assert!(outline(&page, "soft").is_some());
    page.set("shown", Input::Bool(false));
    assert!(page.page.snapshot().unwrap().display.drawing().is_none());
    assert_eq!(page.ask("p2d.body", &[Input::Text("soft")]), Is::Null);
}

#[test]
fn motors_and_the_mouse_reach_their_marks_and_a_weak_spring_breaks() {
    let mut page = opened(
        r#"
state broken = ""
on physicsBreak(id, type, amount) { if type == "joint" { broken = id } }
Physics(gravity: [0, 0], bounds: false) {
    Rect().frame(width: 26, height: 26).offset(x: 34, y: 61).body(.dynamic, velocity: [60, 0])
        .joint(kind: .motor, hertz: 7, force: 100, torque: 10).id("servo")
    Circle().frame(width: 22, height: 22).offset(x: 125, y: 100).body(.dynamic)
        .joint(kind: .mouse, anchor: [136, 75], hertz: 6, damping: 0.8).id("mouse")
    Circle().frame(width: 18, height: 18).offset(x: 200, y: 138).body(.dynamic, velocity: [200, 0])
        .joint(kind: .spring, anchor: [209, 85], length: 25, hertz: 8, breakImpulse: 0.001).id("break")
}.frame(width: 350, height: 300)
"#,
    );
    page.run(120, 60.);
    close(page.body("servo", "x"), 47., 1.);
    close(page.body("mouse", "y"), 75., 1.);
    assert_eq!(page.state("broken"), Is::text("break"));
    assert_eq!(page.usage().joints, 2);
}

#[test]
fn soft_bodies_know_the_layers_by_name() {
    let mut page = opened(
        r#"
import p2d
Physics(gravity: [0, 900], bounds: false, layers: ["jelly", "shelf", "floor"]) {
    Circle().frame(width: 40, height: 40).offset(x: 80, y: 20).body(.soft, layer: "jelly", collidesWith: ["floor"], particles: 16).id("blob")
    Rect().frame(width: 200, height: 20).offset(x: 0, y: 100).body(.static, layer: "shelf").id("shelf")
    Rect().frame(width: 200, height: 20).offset(x: 0, y: 220).body(.static, layer: "floor").id("floor")
}.frame(width: 200, height: 300)
"#,
    );
    for (layer, id) in [("jelly", "blob"), ("floor", "floor")] {
        let ray = [Input::Int(103), Input::Int(0), Input::Int(103), Input::Int(300), Input::Text(layer)];
        assert_eq!(page.ask("p2d.raycast", &ray).field("id"), &Is::text(id));
    }
    page.run(120, 60.);
    let y = page.body("blob", "y");
    assert!(y > 140. && y < 221., "{y}");
}

#[test]
fn a_swept_circle_stops_at_the_first_body() {
    let mut page = opened(
        r#"
import p2d
Physics(gravity: [0, 0], bounds: false) {
    Rect().frame(width: 200, height: 20).offset(x: 0, y: 200).body(.static).id("floor")
}.frame(width: 300, height: 300)
"#,
    );
    page.tick(1. / 60.);
    let hit = page.ask("p2d.shapeCast", &[10, 100, 0, 100, 300].map(Input::Int));
    assert_eq!(hit.field("id"), &Is::text("floor"));
    close(hit.field("y").number(), 190., 1.5);
    assert_eq!(page.ask("p2d.shapeCast", &[10, 250, 0, 250, 300].map(Input::Int)), Is::Null);
    let ray = page.ask("p2d.raycast", &[100, 0, 100, 300].map(Input::Int));
    assert!(ray.field("y").number() > hit.field("y").number());
}

#[test]
fn a_page_hears_only_the_pairs_it_asked_for() {
    for pairs in ["[2, 1]", "[1, 2]"] {
        let mut page = opened(&format!(
            r#"
import p2d
state hits = []
state begins = []
on collide(a, b, speed) {{ hits = hits + [a + b] }}
on physicsContactBegin(a, b, impulse) {{ begins = begins + [a + b] }}
Physics(gravity: [0, 900], bounds: false, eventPairs: [{pairs}]) {{
    Rect().frame(width: 300, height: 20).offset(x: 0, y: 200).body(.static).id("floor")
    Circle().frame(width: 20, height: 20).offset(x: 60, y: 120).body(.dynamic, category: 2).id("red")
    Circle().frame(width: 20, height: 20).offset(x: 200, y: 120).body(.dynamic, category: 4).id("blue")
}}.frame(width: 300, height: 300)
"#
        ));
        page.run(90, 60.);
        let (hits, begins) = (page.state("hits"), page.state("begins"));
        assert!(!texts(&hits).is_empty());
        assert!(texts(&hits).iter().all(|pair| pair.contains("red")));
        assert!(!texts(&begins).is_empty());
        assert!(texts(&begins).iter().all(|pair| !pair.contains("blue")));
    }
}
