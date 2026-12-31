use super::{stage::*, *};
use loom_runtime::display::{Effect, Step};

fn opened(source: &str) -> Stage {
    stage(source, Trust::App, 400., 600.)
}

fn seconds(page: &mut Stage, seconds: f64) {
    page.run((seconds * 60.) as usize, 60.);
}

fn known(page: &Stage, id: &str) -> bool {
    page.ask("p2d.body", &[Input::Text(id)]) != Is::Null
}

fn away(page: &Stage, a: &str, b: &str) -> [f64; 2] {
    let ([ax, ay], [bx, by]) = (page.place(a), page.place(b));
    [bx - ax, by - ay]
}

fn push(page: &mut Stage, id: &str, x: i64, y: i64) {
    page.act("p2d.push", &[Input::Text(id), Input::Int(x), Input::Int(y)]);
}

#[test]
fn a_reset_builds_every_scene_again() {
    let mut page = opened(
        r#"
VStack(spacing: 0) {
    Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("first") }.frame(width: 200, height: 200)
    Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("second") }.frame(width: 200, height: 200)
}
"#,
    );
    assert_eq!(page.usage().worlds, 2);
    assert!(known(&page, "second"));
    page.act("p2d.reset", &[]);
    assert_eq!(page.usage().worlds, 2);
    assert!(known(&page, "first") && known(&page, "second"));
}

#[test]
fn views_fall_by_their_pose_alone_and_sleep() {
    let mut page = opened(
        r##"
state hits = 0
state rests = 0
on collide(a, b, speed) { hits += 1 }
on settle() { rests += 1 }
Physics(gravity: [0, 1000]) {
    Rect().frame(width: 60, height: 40).fill("#ff0000").offset(x: 100, y: 20).body(.dynamic, restitution: 0.1).id("box")
    Circle().frame(width: 30, height: 30).fill("#00ff00").offset(x: 250, y: 60).body(.dynamic).id("ball")
}.frame(width: 400, height: 600)
"##,
    );
    assert_eq!(page.bodies() - 1, 2);
    let before = page.frame("box");
    seconds(&mut page, 4.);
    assert_eq!(page.frame("box"), before, "physics never changes the layout");
    let pose = page.pose("box").unwrap();
    assert!(pose[1] > 400. && pose[1] < 600. - 20. - 20. + 1., "{pose:?}");
    assert!(!page.running(), "the world went to sleep");
    assert!(page.state("hits").number() >= 1.);
    assert_eq!(page.state("rests"), Is::Int(1));
    let stats = page.scene(|scene| scene.physics_stats());
    page.step(&[]);
    assert_eq!(page.scene(|scene| scene.physics_stats()), stats, "a sleeping world does no work");
    page.update();
    assert_eq!(page.steps(), stats.unwrap().2);
    assert_eq!(page.pose("box"), Some(pose));
}

const DESKTOP_CARD: &str = r#"
import p2d
state hits = []
state rests = 0
state x = 80
state shown = true
state still = false
state height = 480
on collide(a, b, speed) { hits = hits + [a + "|" + b] }
on settle() { rests += 1 }
on shake() { p2d.shake(500) }
ZStack(align: .topLeading) {
    if shown {
        Physics(gravity: [0, 1600], paused: still) {
            Text("a").padding(14).frame(width: 150, height: 86).background(.accent).cornerRadius(16)
                .offset(x: 30, y: 20).body(.dynamic, restitution: 0.25, drag: true).id("a")
            Circle().frame(width: 44, height: 44).offset(x: x, y: 300).body(.static).id("post")
        }.frame(width: 320, height: height).id("world")
    }
}.frame(width: 320, height: 480)"#;

fn desktop_world(source: &str) -> Stage {
    stage(source, Trust::App, 320., 480.)
}

#[test]
fn a_shaken_world_replays_the_same_sixty_frames() {
    let places = || {
        let mut page = desktop_world(DESKTOP_CARD);
        page.handle("shake", &[]);
        (0..60).map(|_| {
            page.tick(1. / 60.);
            page.pose("a").unwrap()
        }).collect::<Vec<_>>()
    };
    assert_eq!(places(), places());
}

#[test]
fn odd_numbers_and_types_do_not_make_body_poses_nonfinite() {
    let extremes = [Input::Double(1e300), Input::Double(f64::NAN)];
    for value in [
        Input::Double(f64::NAN), Input::Double(f64::INFINITY), Input::Double(1e300), Input::Double(-1e300),
        Input::Double(1e-300), Input::Text("x"), Input::Null, Input::Bool(true), Input::List(&extremes),
    ] {
        let mut page = desktop_world(r#"
            state v = 0
            Physics(gravity: [v, v], scale: v, hz: v, substeps: v, seed: v, maxBodies: 5, timeScale: v, inertia: v, world: v, fields: v) {
                Rect().frame(width: 30, height: 30).offset(x: 40, y: 40).body(.dynamic, density: v, friction: v, restitution: v, velocity: [v, v], spin: v, drag: true).id("a")
                Rect().frame(width: 30, height: 30).offset(x: 90, y: 90).body(.dynamic, shape: v, radius: v, gravityScale: v).joint(to: "a", length: v, hertz: v).id("b")
            }.frame(width: 320, height: 480)
        "#);
        page.set("v", value);
        seconds(&mut page, 0.3);
        for id in ["a", "b"] {
            assert!(page.pose(id).unwrap().into_iter().all(f64::is_finite), "{id} {value:?}");
        }
    }
}

#[test]
fn rows_bring_their_bodies_and_take_them_along() {
    let mut page = opened(
        r#"
state balls = []
Physics { for b in balls key b { Circle().frame(width: 10, height: 10).offset(x: b * 12, y: 0).body(.dynamic).id("b\(b)") } }.frame(width: 400, height: 600)
"#,
    );
    let rows: Vec<_> = (0..20).map(Input::Int).collect();
    assert_eq!(page.bodies(), 1);
    page.set("balls", Input::List(&rows));
    assert_eq!(page.bodies(), 20 + 1);
    assert!(page.running());
    page.set("balls", Input::List(&rows[..5]));
    assert_eq!(page.bodies(), 5 + 1);
}

#[test]
fn an_untrusted_page_has_a_cap_of_bodies() {
    let page = stage(
        r#"
state n = range(400)
Physics { for i in n key i { Rect().frame(width: 4, height: 4).offset(x: (i % 80) * 5, y: (i / 80) * 5).body(.dynamic) } }.frame(width: 400, height: 600)
"#,
        Trust::Untrusted,
        400.,
        600.,
    );
    assert_eq!(page.bodies() - 1, 200);
}

#[test]
fn actions_move_a_body_and_wrong_ones_do_nothing() {
    let mut page = opened(
        r#"
import p2d
VStack(spacing: 0) {
    Physics(gravity: [0, 0]) {
        Rect().frame(width: 40, height: 40).offset(x: 180, y: 280).body(.dynamic).id("a")
    }.frame(width: 400, height: 600)
    Button("go") { p2d.push("a", 300, 0) }.id("go")
}
"#,
    );
    seconds(&mut page, 1.);
    assert!(!page.running());
    let start = page.pose("a").unwrap()[0];
    push(&mut page, "a", 300, 0);
    assert!(page.running(), "an action wakes the world");
    seconds(&mut page, 0.5);
    assert!(page.pose("a").unwrap()[0] - start > 100.);
    page.act("p2d.reset", &[]);
    assert_eq!(page.bodies() - 1, 1);
    let place = page.place("a");
    push(&mut page, "missing", 1, 1);
    page.act("p2d.gravity", &[Input::Text("x"), Input::Null]);
    page.attempt("p2d.velocity", &[Is::text("a")], true);
    assert_eq!(page.place("a"), place);
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 1000) as usize
    }

    fn of<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.next() % items.len()]
    }
}

fn compiles(source: &str) -> bool {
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
    loom_compiler::compile(source, &options).is_ok()
}

fn finite(page: &Stage, source: &str) {
    let mut found = 0;
    for i in 0..8 {
        let body = page.ask("p2d.body", &[Input::Text(&format!("r{i}"))]);
        if body != Is::Null {
            found += 1;
            let [x, y] = ["x", "y"].map(|name| body.field(name).number());
            assert!(x.is_finite() && y.is_finite(), "{source}");
        }
    }
    assert_eq!(found, page.usage().bodies, "{source}");
}

#[test]
fn random_bodies_stay_finite() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let values = [
        "0", "-5", "1e30", "\"circle\"", "\"capsule\"", "\"rounded\"", "\"box\"", "true", "false", "nil", "[1, 2]", "[\"a\"]", "-1e30",
        "0.000001",
    ];
    let labels = [
        "shape", "density", "friction", "restitution", "bullet", "sensor", "fixedRotation", "linearDamping", "angularDamping",
        "gravityScale", "velocity", "spin", "drag", "radius",
    ];
    let mut played = 0;
    for _ in 0..40 {
        let mut rows = String::new();
        for i in 0..8 {
            let mut arguments = vec![random.of(&[".dynamic", ".static", ".kinematic"]).to_owned()];
            for _ in 0..random.next() % 5 {
                let label = random.of(&labels);
                arguments.push(format!("{label}: {}", random.of(&values)));
            }
            let (w, h) = (random.of(&["0", "1", "20", "300", "5000"]), random.of(&["0", "2", "30", "800"]));
            let (x, y) = (random.next() as i64 - 300, random.next() as i64 - 300);
            rows += &format!(
                "Rect().frame(width: {w}, height: {h}).offset(x: {x}, y: {y}).body({}).id(\"r{i}\")\n",
                arguments.join(", ")
            );
        }
        let (x, y) = (random.next() as i64 - 500, random.next());
        let scale = random.of(&values);
        let source = format!("Physics(gravity: [{x}, {y}], scale: {scale}) {{\n{rows}}}.frame(width: 300, height: 300)");
        if !compiles(&source) {
            continue;
        }
        played += 1;
        let mut page = opened(&source);
        seconds(&mut page, 0.5);
        finite(&page, &source);
    }
    assert!(played > 0);
}

#[test]
fn a_removed_body_goes_while_another_one_shrinks_to_nothing() {
    let mut page = opened(
        r#"
state show = true
state width = 24
Physics {
    if show {
        Rect().frame(width: 20, height: 20).body(.dynamic).id("first")
    }
    Rect().frame(width: width, height: 20).body(.dynamic).id("second")
}.frame(width: 300, height: 200)
"#,
    );
    assert_eq!(page.bodies() - 1, 2);
    assert!(page.page.named_instance("first").is_some());
    let change = [
        Event::Set(loom_runtime::model::SlotId(0), Input::Bool(false)),
        Event::Set(loom_runtime::model::SlotId(1), Input::Int(0)),
    ];
    page.step(&change);
    assert!(page.page.named_instance("first").is_none());
    assert_eq!(page.bodies(), 1);
    page.set("width", Input::Int(24));
    assert!(!known(&page, "first"));
    assert_eq!(page.bodies() - 1, 1);
    assert!(known(&page, "second"));
}

#[test]
fn a_reset_shows_a_broken_body_again() {
    let mut page = opened(
        r##"
Physics {
    Rect().fill("#ff0000").frame(width: 32, height: 32).offset(x: 40, y: 20).body(.breakable, breakImpulse: 0.005).id("fragile")
}.frame(width: 300, height: 300)
"##,
    );
    let shown = |page: &Stage| {
        page.scene(|scene| {
            scene.commands.iter().any(|c| matches!(c.step, Step::Fill { shell, .. } if shell.frame.width == 32.))
        })
    };
    assert!(shown(&page));
    seconds(&mut page, 2.);
    assert!(!known(&page, "fragile"));
    let identity = page.identity("fragile").unwrap();
    assert!(page.scene(|scene| scene.broken_body(identity)));
    assert!(!shown(&page));
    page.act("p2d.reset", &[]);
    assert!(known(&page, "fragile"));
    assert!(page.scene(|scene| !scene.broken_body(identity)));
    assert!(shown(&page));
    let instance = page.page.named_instance("fragile").unwrap();
    page.scene(|scene| {
        let (at, alpha) = scene.commands.iter().enumerate().find_map(|(at, command)| match command.step {
            Step::Fill { color, .. } if command.instance == instance => Some((at, color[3])),
            _ => None,
        }).unwrap();
        assert_eq!(alpha, 1.);
        for command in &scene.commands[..at] {
            if let Step::Group { effect: Effect::Opacity(value), end } = command.step
                && at < end as usize
            {
                assert_eq!(value, 1.);
            }
        }
    });
}

#[test]
fn a_moved_floor_drops_the_body_that_rests_on_it() {
    let mut page = opened(
        r#"
state level = 200
Physics {
    Circle().frame(width: 30, height: 30).offset(x: 40, y: 20).body(.dynamic).id("ball")
    Rect().frame(width: 200, height: 20).offset(x: 0, y: level).body(.static).id("floor")
}.frame(width: 400, height: 600)
"#,
    );
    seconds(&mut page, 3.);
    assert!(!page.running());
    let (rest, top) = (page.body("ball", "y"), page.pose("floor").unwrap()[1]);
    page.set("level", Input::Int(400));
    close(page.pose("floor").unwrap()[1], top + 200., 0.5);
    assert!(page.running());
    seconds(&mut page, 3.);
    close(page.body("ball", "y"), rest + 200., 2.);
}

#[test]
fn one_element_changes_between_a_firm_and_a_soft_body() {
    let mut page = opened(
        r#"
state soft = false
Physics {
    Circle().frame(width: 40, height: 40).body(soft ? .soft : .dynamic).id("shape")
}.frame(width: 200, height: 200)
"#,
    );
    let shape = page.identity("shape");
    for soft in [false, true, false] {
        page.set("soft", Input::Bool(soft));
        assert_eq!(page.identity("shape"), shape);
        let body = page.ask("p2d.body", &[Input::Text("shape")]);
        assert_eq!(page.bodies() - 1, usize::from(!soft));
        assert_eq!((body.get("measure").is_some(), body.get("mass").is_some()), (soft, !soft));
    }
}

#[test]
fn the_shard_breaker_keeps_its_lives_after_the_wall_is_cleared() {
    let mut page = opened(include_str!("../../../../Tests/Fixtures/gallery/game-breaker/page.loom"));
    let shard = [
        ("id", Input::Text("s0")),
        ("x", Input::Int(16)),
        ("y", Input::Int(56)),
        ("hue", Input::Int(190)),
    ];
    page.set("shards", Input::List(&[Input::Record(&shard)]));
    page.set("ready", Input::Bool(false));
    page.handle("collide", &[Input::Text("ball"), Input::Text("s0"), Input::Double(100.)]);
    assert_eq!(page.state("won"), Is::Bool(true));
    page.handle("sensor", &[Input::Text("pit"), Input::Text("ball")]);
    assert_eq!(page.state("lives"), Is::Int(3));
}

#[test]
fn the_reset_of_a_demo_returns_the_sliders_to_the_motors() {
    for (source, button, state, start) in [
        (include_str!("../../../../Tests/Fixtures/gallery/native2d-controls/page.loom"), "n2d.reset", "motor", 90.),
        (include_str!("../../../../Tests/Fixtures/gallery/p2d-joints/page.loom"), "joints.reset", "lift", 60.),
    ] {
        let mut page = stage(source, Trust::App, 700., 700.);
        page.set(state, Input::Double(-100.));
        assert_eq!(page.state(state), Is::Double(-100.));
        let instance = page.page.named_instance(button).unwrap();
        page.step(&[Event::Activate { instance, property: 35 }]);
        assert_eq!(page.state(state).number(), start, "{button}");
    }
}

#[test]
fn a_page_can_turn_its_walls_on_and_off() {
    let mut page = opened(
        r#"
state walls = false
Physics(gravity: [0, 1000], bounds: walls) {
    Rect().frame(width: 40, height: 40).offset(x: 100, y: 100).body(.dynamic).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    for walls in [true, false, true] {
        page.set("walls", Input::Bool(walls));
        assert_eq!(page.bodies(), 1 + usize::from(walls));
    }
    seconds(&mut page, 3.);
    assert!(page.body("box", "y") <= 600.);
}

#[test]
fn a_spring_pulls_an_element_back_to_its_place() {
    let mut page = opened(
        r#"
import p2d
Physics(gravity: [0, 0]) {
    Rect().frame(width: 120, height: 60).offset(x: 140, y: 200).body(.dynamic, fixedRotation: true).joint(kind: .spring, hertz: 1.5, damping: 0.4).id("card")
}.frame(width: 400, height: 600)
"#,
    );
    assert_eq!(page.usage().joints, 1);
    let home = page.place("card");
    push(&mut page, "card", 900, -400);
    page.run(9, 60.);
    assert!(page.body("card", "x") - home[0] > 30.);
    seconds(&mut page, 6.);
    let back = page.place("card");
    close(back[0], home[0], 2.);
    close(back[1], home[1], 2.);
    assert!(!page.running());
}

#[test]
fn a_joint_follows_the_ids_and_goes_with_its_bodies() {
    let mut page = opened(
        r#"
state on = true
Physics(gravity: [0, 1000]) {
    Rect().frame(width: 20, height: 20).offset(x: 190, y: 40).body(.static).id("hook")
    if on {
        Circle().frame(width: 30, height: 30).offset(x: 290, y: 40).body(.dynamic).joint(to: "hook", kind: .distance).id("bob")
    }
    Rect().frame(width: 20, height: 20).offset(x: 40, y: 300).body(.dynamic).joint(to: "nobody").id("orphan")
}.frame(width: 400, height: 600)
"#,
    );
    assert_eq!(page.usage().joints, 1, "the joint to a missing id waits");
    assert!(known(&page, "orphan"));
    assert!(page.body("orphan", "x").is_finite());
    seconds(&mut page, 0.5);
    let [x, y] = away(&page, "hook", "bob");
    close(x.hypot(y), 105_f64.hypot(5.), 2.);
    assert!(y > 20., "the pendulum swings down");
    page.set("on", Input::Bool(false));
    assert!(!known(&page, "bob"));
    assert_eq!(page.usage().joints, 0);
    page.set("on", Input::Bool(true));
    assert_eq!(page.usage().joints, 1, "a body that comes back gets its joint again");
}

#[test]
fn every_kind_of_joint_is_built() {
    let kinds = ["spring", "distance", "revolute", "weld", "rope", "prismatic", "wheel"];
    let mut rows = String::new();
    for (i, kind) in kinds.iter().enumerate() {
        rows += &format!(
            "Rect().frame(width: 30, height: 30).offset(x: {}, y: 300).body(.dynamic).joint(to: \"r7\", kind: .{kind}, lower: -20, upper: 20, motor: 90).id(\"r{i}\")\n",
            20 + i * 50
        );
    }
    let source = format!(
        "Physics {{\nRect().frame(width: 400, height: 20).offset(x: 0, y: 200).body(.static).id(\"r7\")\n{rows}}}.frame(width: 400, height: 600)"
    );
    let mut page = opened(&source);
    assert_eq!(page.usage().joints, kinds.len());
    seconds(&mut page, 2.);
    assert_eq!(page.usage().bodies, kinds.len() + 1);
    finite(&page, &source);
}

#[test]
fn a_rover_drives_upright_whichever_body_has_the_joints() {
    let wheels = r#"
Rect().frame(width: 120, height: 24).offset(x: 140, y: 300).body(.dynamic, density: 2).id("chassis")
Circle().frame(width: 36, height: 36).offset(x: 140, y: 318).body(.dynamic, friction: 1).joint(to: "chassis", kind: .wheel, motor: 360).id("wl")
Circle().frame(width: 36, height: 36).offset(x: 224, y: 318).body(.dynamic, friction: 1).joint(to: "chassis", kind: .wheel, motor: 360).id("wr")
"#;
    let chassis = r#"
Rect().frame(width: 120, height: 24).offset(x: 140, y: 300).body(.dynamic, density: 2).joint(to: "wl", kind: .wheel, motor: 360).joint(to: "wr", kind: .wheel, motor: 360).id("chassis")
Circle().frame(width: 36, height: 36).offset(x: 140, y: 318).body(.dynamic, friction: 1).id("wl")
Circle().frame(width: 36, height: 36).offset(x: 224, y: 318).body(.dynamic, friction: 1).id("wr")
"#;
    for rover in [wheels, chassis] {
        let mut page = stage(
            &format!(
                "Physics(gravity: [0, 1200]) {{\nRect().frame(width: 1200, height: 20).offset(x: 0, y: 380).body(.static, friction: 0.9)\n{rover}\n}}.frame(width: 1200, height: 400)"
            ),
            Trust::App,
            1200.,
            400.,
        );
        assert_eq!(page.usage().joints, 2);
        let start = page.body("chassis", "x");
        for _ in 0..120 {
            page.tick(1. / 60.);
            assert!(page.body("chassis", "angle").to_radians().abs() < 0.3, "the rover never flips");
            let [c, l, r] = ["chassis", "wl", "wr"].map(|id| page.place(id));
            assert!(l[1].max(r[1]) - c[1] < 30., "the wheels stay below the chassis");
            close(r[0] - l[0], 84., 4.);
        }
        assert!(page.body("chassis", "x") - start > 100., "a positive motor drives it forward");
    }
}

#[test]
fn the_renderer_drives_a_position_source_after_a_velocity_change() {
    let source = r#"
import p2d
state position = [0, 0] from p2d.position("ball", 0)
on go() { p2d.velocity("ball", 100, 0) }
Physics(gravity: [0, 0]) {
    Circle().frame(width: 40, height: 40).offset(x: 20, y: 20).body(.dynamic).id("ball")
}.frame(width: 320, height: 400)
"#;
    let mut page = stage(source, Trust::App, 320., 400.);
    page.run(4, 2.);
    assert_eq!(page.state("position").list()[0].number(), 40.);
    page.handle("go", &[]);
    page.run(8, 60.);
    assert!(page.state("position").list()[0].number() > 40.);
}

#[test]
fn places_are_read_back_a_few_times_a_second_and_once_more_at_rest() {
    let mut page = opened(
        r#"
import p2d
state pos = [0, 0] from p2d.position("ball", 100)
state tilt = 0 from p2d.angle("ball")
state all = [:] from p2d.positions()
VStack(spacing: 0) {
    Physics(gravity: [0, 1000]) {
        Circle().frame(width: 30, height: 30).offset(x: 185, y: 20).body(.dynamic).id("ball")
    }.frame(width: 400, height: 600)
    Text("\(pos[1])")
}
"#,
    );
    page.run(120, 120.);
    assert!((1..=3 * 11 + 3).contains(&page.usage().reads), "{}", page.usage().reads);
    assert!(page.state("pos").list()[1].number() > 100.);
    seconds(&mut page, 5.);
    assert!(!page.running());
    close(page.state("pos").list()[1].number(), 585., 1.);
    close(page.state("all").field("ball").list()[1].number(), 585., 1.);
}

#[test]
fn an_action_finds_the_body_at_a_point_and_on_a_ray() {
    let mut page = opened(
        r#"
import p2d
state picked = "none"
state ray = [:]
on tap(x, y) { picked = p2d.pointQuery(x, y) ?? "nothing"; ray = p2d.raycast(10, 300, 390, 300) ?? [:] }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    assert_eq!(page.ask("p2d.pointQuery", &[200, 300].map(Input::Int)), Is::text("box"));
    assert_eq!(page.ask("p2d.pointQuery", &[20, 20].map(Input::Int)), Is::Null);
    let hit = page.ask("p2d.raycast", &[10, 300, 390, 300].map(Input::Int));
    assert_eq!(hit.field("id"), &Is::text("box"));
    close(hit.field("x").number(), 170., 0.5);
    close(hit.field("nx").number(), -1., 0.01);
    page.handle("tap", &[200, 300].map(Input::Int));
    assert_eq!(page.state("picked"), Is::text("box"));
    assert_eq!(page.state("ray").field("id"), &Is::text("box"));
}

#[test]
fn a_page_reads_the_place_turn_and_speed_of_a_body() {
    let mut page = opened(
        r#"
import p2d
state seen = [:]
on tap(x, y) { seen = p2d.body("box") ?? [:] }
Physics(gravity: [0, 0], bounds: false) {
    Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic, velocity: [120, -60]).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    assert!(!known(&page, "missing"));
    page.run(60, 120.);
    for (field, wanted, accuracy) in
        [("vx", 120., 1.), ("vy", -60., 1.), ("x", 200. + 60., 3.), ("y", 300. - 30., 3.), ("angle", 0., 0.1)]
    {
        close(page.body("box", field), wanted, accuracy);
    }
    page.handle("tap", &[1, 1].map(Input::Int));
    close(page.state("seen").field("vx").number(), 120., 1.);
}

#[test]
fn a_dragged_body_reports_its_way_and_the_drop() {
    let mut page = opened(
        r#"
state drags = 0
state dropped = ""
state flung = 0
on drag(id, x, y) { drags += 1 }
on drop(id, x, y, vx, vy) { dropped = id; flung = vx }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic, drag: true).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    assert!(page.pointer(4, [200., 300.]));
    assert_eq!(page.usage().joints, 1);
    for i in 1..=10 {
        page.pointer(5, [200. + f64::from(i) * 10., 300.]);
        page.tick(1. / 60.);
    }
    assert!(page.state("drags").number() >= 9.);
    page.pointer(6, [300., 300.]);
    assert_eq!(page.state("dropped"), Is::text("box"));
    assert!(page.state("flung").number() > 0.);
}

#[test]
fn a_reset_during_a_drag_keeps_the_joints_of_the_new_body() {
    let mut page = opened(
        r#"
import p2d
Physics(bounds: false) {
    Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic, drag: true).joint(kind: .spring).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    assert!(page.pointer(4, [200., 300.]));
    assert!(page.page.holds_body());
    assert_eq!(page.usage().joints, 2);
    page.act("p2d.reset", &[]);
    assert!(!page.page.holds_body());
    assert_eq!(page.usage().joints, 1);
    page.pointer(5, [220., 300.]);
    page.pointer(6, [220., 300.]);
    page.run(180, 60.);
    close(page.body("box", "y"), 300., 60.);
}

#[test]
fn a_click_on_a_body_is_a_tap_unless_the_body_can_be_dragged() {
    let mut page = opened(
        r#"
import p2d
state picked = ""
state drags = 0
on tap(x, y) { picked = p2d.pointQuery(x, y) ?? "none" }
on drag(id, x, y) { drags += 1 }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 60, height: 60).offset(x: 170, y: 270).body(.dynamic).id("box")
    Rect().frame(width: 60, height: 60).offset(x: 20, y: 20).body(.dynamic, drag: true).id("grab")
    Rect().frame(width: 60, height: 60).offset(x: 300, y: 20).body(.static, drag: true).id("pinned")
}.frame(width: 400, height: 600)
"#,
    );
    let click = |page: &mut Stage, x, y| {
        assert!(page.pointer(4, [x, y]));
        page.pointer(6, [x, y]);
    };
    click(&mut page, 200., 300.);
    assert_eq!(page.state("picked"), Is::text("box"));
    page.set("picked", Input::Text(""));
    assert!(page.pointer(4, [200., 300.]));
    for i in 1..=5 {
        page.pointer(5, [200. + f64::from(i) * 10., 300.]);
    }
    page.pointer(6, [250., 300.]);
    assert_eq!(page.state("picked"), Is::text(""), "a drag is not a tap");
    assert!(page.state("drags").number() > 0.);
    click(&mut page, 50., 50.);
    assert_eq!(page.state("picked"), Is::text(""), "a draggable body takes its own clicks");
    click(&mut page, 330., 50.);
    assert_eq!(page.state("picked"), Is::text(""), "also when it can't move");
}

#[test]
fn a_click_finds_a_moved_and_turned_body() {
    let mut page = opened(
        r#"
import p2d
state taps = 0
Physics(gravity: [0, 0]) {
    Rect().frame(width: 60, height: 60).offset(x: 20, y: 20).body(.dynamic).onTap { taps += 1 }.id("box")
}.frame(width: 400, height: 600)
"#,
    );
    page.tap(50., 50.);
    assert_eq!(page.state("taps"), Is::Int(1));
    page.act("p2d.place", &[Input::Text("box"), Input::Int(300), Input::Int(400), Input::Int(45)]);
    page.run(6, 60.);
    for (x, y, taps) in [(50., 50., 1), (300., 400., 2), (300., 362., 3), (333., 367., 3)] {
        page.tap(x, y);
        assert_eq!(page.state("taps"), Is::Int(taps), "{x} {y}");
    }
}

#[test]
fn a_scroll_shifts_bodies_on_springs_by_their_inertia() {
    let rows: String = (0..30)
        .map(|i| {
            format!(
                "Text(\"Row {i}\").frame(height: 44).fillWidth().body(.dynamic, gravityScale: 0, fixedRotation: true, collide: false).joint(kind: .spring, hertz: 4).id(\"r{i}\")\n"
            )
        })
        .collect();
    let mut page = opened(&format!(
        "ScrollView {{ Physics(gravity: [0, 0], bounds: false, inertia: 0.3) {{ VStack(spacing: 0) {{\n{rows}}} }} }}.frame(width: 400, height: 600).id(\"list\")"
    ));
    assert_eq!(page.usage().joints, 30);
    seconds(&mut page, 0.5);
    let before = page.body("r3", "y");
    page.scroll("list", 100.);
    close(page.body("r3", "y") - before, 30., 0.5);
    assert!(page.running());
    seconds(&mut page, 5.);
    close(page.body("r3", "y"), before, 1.);
}

#[test]
fn random_joints_stay_finite() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let kinds = [
        ".spring", ".distance", ".revolute", ".weld", ".rope", ".prismatic", ".wheel", "\"bogus\"", "nil", "3",
    ];
    let values = ["0", "-5", "1e30", "-1e30", "true", "nil", "[1, 2]", "[\"a\"]", "0.000001", "64", "1000", "\"x\""];
    let labels = [
        "at", "anchor", "length", "min", "max", "hertz", "damping", "lower", "upper", "motor", "torque", "axis", "collide", "links",
        "width", "color",
    ];
    let mut played = 0;
    for round in 0..40 {
        let mut rows = String::new();
        for i in 0..6 {
            let mut joints = String::new();
            for _ in 0..random.next() % 3 {
                let other = format!("\"r{}\"", random.next() % 7);
                let to = random.of(&[&other, "\"\"", "nil", "\"anchor\""]).to_owned();
                let mut arguments = vec![format!("to: {to}"), format!("kind: {}", random.of(&kinds))];
                for _ in 0..random.next() % 4 {
                    let label = random.of(&labels);
                    arguments.push(format!("{label}: {}", random.of(&values)));
                }
                joints += &format!(".joint({})", arguments.join(", "));
            }
            let kind = random.of(&[".dynamic", ".static", ".kinematic"]);
            let (w, h) = (random.of(&["0", "1", "20", "300"]), random.of(&["0", "2", "30"]));
            let (x, y) = (random.next() as i64 - 300, random.next() as i64 - 300);
            rows += &format!(
                "Rect().frame(width: {w}, height: {h}).offset(x: {x}, y: {y}).body({kind}){joints}.id(\"r{i}\")\n"
            );
        }
        let (x, y) = (random.next() as i64 - 500, random.next());
        let source = format!(
            "state n = 0\nPhysics(gravity: [{x}, {y}]) {{\nRect().frame(width: 5, height: 5).id(\"anchor\")\n{rows}}}.frame(width: 300, height: 300)"
        );
        if !compiles(&source) {
            continue;
        }
        played += 1;
        let trust = if round % 2 == 0 { Trust::Untrusted } else { Trust::App };
        let mut page = stage(&source, trust, 400., 600.);
        seconds(&mut page, 0.4);
        page.act("p2d.reset", &[]);
        seconds(&mut page, 0.2);
        finite(&page, &source);
    }
    assert!(played > 0);
}

#[test]
fn joints_reach_the_page_as_one_list() {
    let page = opened(
        r#"
Physics {
    Rect().frame(width: 20, height: 20).body(.static).id("hook")
    Rect().frame(width: 20, height: 20).offset(x: 0, y: 100).body(.dynamic).joint(to: "hook", kind: .distance).joint(kind: .spring, hertz: 2).id("bob")
}
"#,
    );
    assert_eq!(page.usage().joints, 2);
}

#[test]
fn a_swept_box_stops_at_solid_bodies_of_its_layers() {
    let mut page = stage(
        r#"
import p2d
state held = [1]
on read() { held = p2d.keys() }
Physics(gravity: [0, 0], bounds: false, layers: ["ground", "hero"]) {
    Rect().frame(width: 300, height: 20).offset(x: 0, y: 300).body(.static, layer: "ground").id("floor")
    Rect().frame(width: 20, height: 20).offset(x: 100, y: 100).body(.kinematic, layer: "hero").id("hero")
}.frame(width: 400, height: 400)
"#,
        Trust::App,
        400.,
        400.,
    );
    page.tick(1. / 60.);
    let sweep = [20, 30, 110, 0, 110, 390].map(Input::Int);
    let ground = [Input::Text("ground")];
    let hit = page.ask("p2d.boxCast", &[&sweep[..], &[Input::List(&ground), Input::Text("hero")]].concat());
    assert_eq!(hit.field("id"), &Is::text("floor"));
    close(hit.field("y").number(), 285., 1.5);
    close(hit.field("ny").number(), -1., 0.01);
    assert_eq!(page.ask("p2d.boxCast", &[20, 30, 350, 0, 350, 390].map(Input::Int)), Is::Null);
    let own = page.ask("p2d.boxCast", &[10, 10, 110, 0, 110, 200].map(Input::Int));
    assert_eq!(own.field("id"), &Is::text("hero"));
    page.handle("read", &[]);
    assert_eq!(page.state("held"), Is::List(vec![]));
}
