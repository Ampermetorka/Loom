use super::*;

#[test]
fn a_voxel_model_and_the_nodes_of_a_scene_reach_the_page() {
    let bytes = compile(
        r##"
voxels crate(palette: ["w": "#c8874a", "d": "#8a5a2e"], size: [2, 2, 2], data: """
wd wd
dd ww
""", scale: 0.5)
Scene3D(camera: .follow("hero", offset: [0, 6, 6], smoothing: 0.2), background: "#bfe3ff", fog: [8, 30]) {
    Light(.directional, intensity: 0.8, direction: [-1, -2, -1])
    Voxels("crate").position([1, 0, 2]).id("hero")
    Group { Mesh(.sphere).size(0.5).material(.pbr("#4f7cff", roughness: 0.3)) }.position([0, 1, 0])
}.frame(height: 200)
"##,
    );
    let game = Game::open(&bytes, Trust::App);
    assert_eq!(records(&game, SCENE3D).len(), 1);
    let nodes = records(&game, NODE3D);
    assert_eq!(nodes.len(), 4);
    let voxels = nodes
        .iter()
        .find(|node| node.field("kind").text() == "voxels");
    let model = voxels.unwrap().field("model");
    assert_eq!(model.field("size").point(), [2.; 3]);
    assert_eq!(model.field("grid").text(), "CBC3B2C");
}

#[test]
fn a_body_and_its_joints_reach_the_page() {
    let bytes = compile(
        r#"
Scene3D(camera: .ortho(size: 8), gravity: [0, -5, 0]) {
    Mesh(.box).body3d(.kinematic, shape: .capsule, friction: 0.2).joint3d(to: "a", kind: .hinge, motor: 90).joint3d(kind: .spring, hertz: 3).id("b")
}.frame(height: 100)
"#,
    );
    let game = Game::open(&bytes, Trust::App);
    let nodes = records(&game, NODE3D);
    let node = &nodes[0];
    let body = node.field("body");
    assert_eq!(
        [body.field("type").text(), body.field("shape").text()],
        ["kinematic", "capsule"]
    );
    near(body.field("friction").number(), 0.2, 0.);
    let joints = node.field("joints").list();
    assert_eq!(joints.len(), 2);
    assert_eq!(
        [joints[0].field("kind").text(), joints[0].field("to").text()],
        ["hinge", "a"]
    );
    near(joints[0].field("motor").number(), 90., 0.);
    assert_eq!(joints[1].field("kind").text(), "spring");
    near(joints[1].field("hertz").number(), 3., 0.);
}

const DROP: &str = r#"
import g3d
state hits = []
state settled = 0
state entered = []
state showBall = true
on collide3d(a, b, speed) { hits = hits + [a + ":" + b] }
on sensor3d(s, o) { entered = entered + [s + ":" + o] }
on settle3d() { settled += 1 }
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.plane).size([20, 1, 20]).body3d(.static).id("floor")
    Mesh(.box).size([2, 0.2, 2]).position([0, 1.5, 0]).body3d(.static, sensor: true).visible(false).id("gate")
    if showBall { Mesh(.sphere).size(1).position([0, 4, 0]).body3d(.dynamic, restitution: 0.2).id("ball") }
}.frame(height: 300)
"#;

#[test]
fn a_ball_falls_rests_on_the_floor_and_the_clock_stops() {
    let bytes = compile(DROP);
    let mut game = Game::open(&bytes, Trust::App);
    assert!(game.moving());
    let evaluations = game.session().evaluations();
    game.run(24);
    assert!(game.ask("g3d.position", &[Input::Text("ball")]).point()[1] < 4.);
    game.run(300);
    near(
        game.ask("g3d.position", &[Input::Text("ball")]).point()[1],
        0.5,
        0.03,
    );
    assert_eq!(game.state("settled"), Whole(1));
    assert!(!game.moving());
    let contact = game.ask("g3d.contacts", &[Input::Text("ball")]).list()[0].clone();
    assert_eq!(contact.field("id").text(), "floor");
    assert!(contact.field("normal").point()[1] > 0.99, "{contact:?}");
    let hits = game.state("hits");
    assert!(
        hits.list()
            .iter()
            .any(|hit| ["floor:ball", "ball:floor"].contains(&hit.text())),
        "{hits:?}"
    );
    assert_eq!(game.state("entered").list()[0].text(), "gate:ball");
    let evaluated = game.session().evaluations() - evaluations;
    assert!(evaluated < 12, "{evaluated}");
}

#[test]
fn actions_and_queries_reach_a_resting_world_and_a_removed_element_leaves_it() {
    let bytes = compile(DROP);
    let mut game = Game::open(&bytes, Trust::App);
    game.run(240);
    assert!(!game.moving());
    let ball = Input::Text("ball");
    game.tell(
        "g3d.push",
        &[ball, Input::Int(0), Input::Int(6), Input::Int(0)],
    );
    assert!(game.moving());
    game.run(15);
    assert!(game.at("ball")[1] > 1.);
    game.ask("g3d.velocity", &[ball]).point();
    game.tell(
        "g3d.place",
        &[ball, Input::Int(3), Input::Int(2), Input::Int(0)],
    );
    near(game.at("ball")[0], 3., 1e-4);
    let down = game.ask("g3d.raycast", &numbers(&[0., 5., 0., 0., -5., 0.]));
    assert_eq!(down.field("id").text(), "floor");
    near(down.field("y").number(), 0., 1e-3);
    let sweep = game.ask("g3d.shapeCast", &numbers(&[0.5, -3., 5., 0., -3., -5., 0.]));
    assert_eq!(sweep.field("id").text(), "floor");
    near(sweep.field("y").number(), 0.5, 0.02);
    near(sweep.field("ny").number(), 1., 0.02);
    game.run(180);
    let bodies = |game: &Game<'_>| ["floor", "gate", "ball"].map(|id| game.body(id) != Nil);
    assert_eq!(bodies(&game), [true; 3]);
    game.set("showBall", Input::Bool(false));
    assert_eq!(bodies(&game), [true, true, false]);
    game.set("showBall", Input::Bool(true));
    assert_eq!(bodies(&game), [true; 3]);
    near(game.at("ball")[1], 4., 1e-4);
    game.tell(
        "g3d.gravity",
        &[Input::Int(0), Input::Int(0), Input::Int(0)],
    );
    game.run(60);
    near(game.at("ball")[1], 4., 1e-3);
    game.tell("g3d.reset", &[]);
    near(game.at("ball")[1], 4., 1e-4);
}

fn turn(game: &Game<'_>, id: &str) -> f64 {
    let body = game.body(id);
    let rotation = body.field("rotation").list();
    2. * rotation[2].number().atan2(rotation[3].number())
}

#[test]
fn positive_motors_and_limits_move_a_body_along_its_own_axis() {
    let bytes = compile(
        r#"
import g3d
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
    Mesh(.box).size([1, 4, 1]).position([-3, 0, 0]).body3d(.static).id("rail")
    Mesh(.box).size(0.5).position([-3, 0, 0]).body3d(.dynamic).joint3d(to: "rail", kind: .slider, axis: [0, 1, 0], lower: -0.5, upper: 1.5, motor: 1, force: 500).id("lift")
    Mesh(.box).size(0.5).position([0, 0, 0]).body3d(.dynamic).joint3d(kind: .slider, axis: [1, 0, 0], motor: 1, force: 500).id("cart")
    Mesh(.box).size([3, 0.2, 0.5]).position([3, 0, 0]).body3d(.dynamic).joint3d(kind: .hinge, axis: [0, 0, 1], lower: -30, upper: 45, motor: 90, force: 500).id("arm")
    Mesh(.box).size([3, 0.2, 0.5]).position([3, 4, 0]).body3d(.dynamic).joint3d(kind: .motor, axis: [0, 0, 1], lower: -30, upper: 45, motor: 90, force: 500).id("motorArm")
}.frame(height: 300)
"#,
    );
    use std::f64::consts::{FRAC_PI_4, FRAC_PI_6};
    let mut game = Game::open(&bytes, Trust::App);
    game.run(30);
    near(game.at("lift")[1], 0.5, 0.05);
    near(game.at("cart")[0], 0.5, 0.05);
    assert!(turn(&game, "arm") > 0. && turn(&game, "motorArm") > 0.);
    game.run(120);
    near(game.at("lift")[1], 1.5, 0.05);
    near(turn(&game, "arm"), FRAC_PI_4, 0.05);
    near(turn(&game, "motorArm"), FRAC_PI_4, 0.05);
    for (id, speed) in [("lift", -1), ("arm", -90), ("motorArm", -90)] {
        game.tell("g3d.motor", &[Input::Text(id), Input::Int(speed)]);
    }
    game.run(180);
    near(game.at("lift")[1], -0.5, 0.05);
    near(turn(&game, "arm"), -FRAC_PI_6, 0.05);
    near(turn(&game, "motorArm"), -FRAC_PI_6, 0.05);
}

#[test]
fn a_hinge_motor_turns_and_a_joint_waits_for_its_target() {
    let bytes = compile(
        r#"
import g3d
state hasHub = false
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
    Mesh(.box).size([3, 0.2, 0.5]).position([0, 2, 0]).body3d(.dynamic).joint3d(kind: .hinge, axis: [0, 0, 1], motor: 90, force: 500).id("blade")
    Mesh(.sphere).size(0.4).position([5, 2, 0]).body3d(.dynamic).joint3d(to: "hub", kind: .distance).id("bob")
    if hasHub { Mesh(.box).size(0.5).position([3, 2, 0]).body3d(.static).id("hub") }
}.frame(height: 300)
"#,
    );
    let away = |game: &Game<'_>| {
        let bob = game.at("bob");
        ((bob[0] - 3.).powi(2) + (bob[1] - 2.).powi(2) + bob[2].powi(2)).sqrt()
    };
    let push = |game: &mut Game<'_>| {
        game.tell(
            "g3d.push",
            &[
                Input::Text("bob"),
                Input::Int(0),
                Input::Int(3),
                Input::Int(0),
            ],
        );
        game.run(60);
    };
    let mut alone = Game::open(&bytes, Trust::App);
    push(&mut alone);
    near(alone.at("bob")[1], 5., 0.1);
    let mut game = Game::open(&bytes, Trust::App);
    game.run(60);
    near(game.at("blade")[0], 0., 0.02);
    near(
        turn(&game, "blade").abs(),
        std::f64::consts::FRAC_PI_2,
        0.15,
    );
    game.set("hasHub", Input::Bool(true));
    push(&mut game);
    near(away(&game), 2., 0.05);
    game.tell("g3d.motor", &[Input::Text("blade"), Input::Int(0)]);
    game.set("hasHub", Input::Bool(false));
    push(&mut game);
    assert!(away(&game) > 3., "{}", away(&game));
    game.set("hasHub", Input::Bool(true));
    let held = game.at("bob");
    push(&mut game);
    assert_eq!(
        held.map(|n| (n * 10.).round()),
        game.at("bob").map(|n| (n * 10.).round())
    );
    game.tell("g3d.reset", &[]);
    game.run(60);
    push(&mut game);
    near(away(&game), 2., 0.05);
    near(game.at("blade")[0], 0., 0.02);
    near(turn(&game, "blade").abs(), std::f64::consts::PI, 0.3);
}

#[test]
fn a_wheel_and_coupled_joints_keep_their_axes_and_ratio() {
    let bytes = compile(
        r#"
Scene3D(gravity: [0, 0, 0]) {
    Mesh(.sphere).size(0.5).position([-2, 2, 0]).body3d(.dynamic)
        .joint3d(kind: .wheel, axis: [0, 1, 0], motor: 60, force: 15, hertz: 5).id("driver")
    Mesh(.sphere).size(0.5).position([-1, 2, 0]).body3d(.dynamic)
        .joint3d(kind: .hinge, axis: [0, 1, 0])
        .joint3d(to: "driver", kind: .gear, axis: [0, 1, 0], ratio: 2).id("driven")
    Mesh(.sphere).size(0.4).position([1, 2, 0]).body3d(.dynamic, velocity: [0, -0.3, 0]).id("left")
    Mesh(.sphere).size(0.4).position([3, 2, 0]).body3d(.dynamic)
        .joint3d(to: "left", kind: .pulley, anchor: [1, 4, 0], pulleyAnchor: [3, 4, 0], ratio: 2).id("right")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    game.run(120);
    let spin = |id: &str| game.body(id).field("spin").point()[1];
    assert!(spin("driver").abs() > 0.5, "{}", spin("driver"));
    near(game.at("driver")[0], -2., 0.03);
    near(spin("driver") + 2. * spin("driven"), 0., 0.2);
    near(game.at("left")[1] + 2. * game.at("right")[1], 6., 0.04);
}

#[test]
fn a_closed_page_frees_its_physics_world() {
    let soft = "Scene3D(gravity: [0, 0, 0]) { Mesh(.sphere).body3d(.soft).id(\"soft\") }.frame(width: 200, height: 200)";
    for (source, id) in [(DROP, "ball"), (soft, "soft")] {
        let bytes = compile(source);
        let mut game = Game::sized(&bytes, Trust::App, 300., 300.);
        game.run(30);
        let above = game.ask("g3d.raycast", &numbers(&[0.1, 9., 0.1, 0.1, -9., 0.1]));
        assert_eq!(above.field("id").text(), id);
        let world = std::sync::Arc::downgrade(&game.session().mounted_scene(game.scene()).unwrap());
        assert!(world.upgrade().is_some());
        drop(game);
        assert!(world.upgrade().is_none(), "{id}");
    }
}

#[test]
fn a_soft_body_uses_layer_names() {
    let scene = |gravity: f64, others: &str| {
        compile(&format!(
            r#"
import g3d
Scene3D(gravity: [0, {gravity:?}, 0], layers: ["floor", "jelly"]) {{
    Mesh(.sphere).size(1).position([0, 2, 0]).body3d(.soft, layer: "jelly", collidesWith: ["{others}"]).id("blob")
    Mesh(.box).size([4, 0.4, 4]).body3d(.static, layer: "floor").id("floor")
}}.frame(width: 400, height: 320)
"#
        ))
    };
    let below = |game: &Game<'_>, layer: Input<'_>| {
        let mut arguments = numbers(&[0.1, 5., 0.13, 0.1, -5., 0.13]);
        arguments.push(layer);
        game.ask("g3d.raycast", &arguments)
    };
    let bytes = scene(0., "floor");
    let game = Game::sized(&bytes, Trust::App, 440., 460.);
    for (layer, id) in [
        (Input::Text("jelly"), "blob"),
        (Input::Text("floor"), "floor"),
        (Input::Int(2), "blob"),
        (Input::Int(1), "floor"),
    ] {
        assert_eq!(below(&game, layer).field("id").text(), id, "{layer:?}");
    }
    for (others, lands) in [("floor", true), ("jelly", false)] {
        let bytes = scene(-9.81, others);
        let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
        game.run(120);
        let top = below(&game, Input::Text("jelly")).field("y").number();
        assert_eq!(top > 0.2, lands, "{others} {top}");
    }
}

const CAR: &str = r#"
import g3d
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.plane).size([200, 1, 200]).body3d(.static).id("floor")
    Mesh(.box).size([1.6, 0.5, 3]).position([0, 1, 0]).body3d(.vehicle, engine: 8, steer: 30).id("car")
    for i in range(4) key i {
        Mesh(.cylinder).size([0.7, 0.3, 0.7]).rotation([0, 0, 90]).position([i % 2 == 0 ? -0.9 : 0.9, 0.75, i < 2 ? -1.1 : 1.1]).body3d(.wheel, vehicle: "car").id("w\(i)")
    }
}.frame(height: 300)
"#;

#[test]
fn a_car_rests_on_its_wheels_drives_turns_and_brakes() {
    let bytes = compile(CAR);
    let mut game = Game::open(&bytes, Trust::User);
    let car = [Input::Text("car")];
    game.run(120);
    let info = game.ask("g3d.vehicle", &car);
    assert_eq!(
        (info.field("wheels"), info.field("contacts")),
        (&Whole(4), &Whole(4))
    );
    let rest = game.at("car");
    assert!(rest[1] > 0.6 && rest[1] < 1.3, "{rest:?}");
    near(rest[0], 0., 0.05);
    near(
        game.ask("g3d.position", &[Input::Text("w0")]).point()[1],
        0.35,
        0.06,
    );
    game.tell("g3d.drive", &[Input::Text("car"), Input::Int(1)]);
    game.run(120);
    let moved = game.at("car");
    assert!(moved[2] < -3., "{moved:?}");
    near(moved[0], 0., 0.3);
    game.tell(
        "g3d.drive",
        &[Input::Text("car"), Input::Int(1), Input::Int(1)],
    );
    game.run(90);
    let turned = game.at("car");
    assert!((turned[0] - moved[0]).abs() > 1., "{turned:?}");
    game.tell(
        "g3d.drive",
        &[
            Input::Text("car"),
            Input::Int(0),
            Input::Int(0),
            Input::Int(1),
        ],
    );
    game.run(180);
    near(
        game.ask("g3d.vehicle", &car).field("speed").number(),
        0.,
        0.2,
    );
    assert!(game.at("car")[1] > 0.5);
}

#[test]
fn a_car_drives_on_a_terrain() {
    let terrain = CAR.replace(
        "Mesh(.plane).size([200, 1, 200])",
        "Terrain(size: [64, 64], cell: 3)",
    );
    assert_ne!(terrain, CAR);
    let bytes = compile(&terrain);
    let mut game = Game::open(&bytes, Trust::User);
    for _ in 0..240 {
        game.tick(1. / 120.);
    }
    let car = game.ask("g3d.vehicle", &[Input::Text("car")]);
    assert_eq!(car.field("contacts"), &Whole(4));
    game.tell("g3d.drive", &[Input::Text("car"), Input::Int(1)]);
    for _ in 0..240 {
        game.tick(1. / 120.);
    }
    assert!(game.at("car")[2] < -3., "{:?}", game.at("car"));
}

#[test]
fn a_static_body_goes_where_the_page_puts_it_and_a_kinematic_one_pushes() {
    let bytes = compile(
        r#"
state wall = 0
state paddle = -3
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
    Mesh(.box).size([1, 2, 4]).position([wall, 1, 0]).body3d(.static).id("wall")
    Mesh(.box).size([0.5, 1, 1]).position([paddle, 0.5, 0]).animation(0.5).body3d(.kinematic).id("paddle")
    Mesh(.sphere).size(1).position([-1.5, 0.5, 0]).body3d(.dynamic).id("ball")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::App);
    game.set("wall", Input::Int(5));
    near(game.at("wall")[0], 5., 1e-4);
    game.set("paddle", Input::Int(-1));
    game.run(60);
    assert!(game.at("ball")[0] > -1., "{:?}", game.at("ball"));
}

#[test]
fn fallen_crates_stay_where_they_are_when_the_list_before_them_gets_shorter() {
    let bytes = compile(
        r#"
state crates = ["a", "b", "c"]
on take() { crates = ["b", "c"] }
Scene3D(camera: .ortho(size: 10), gravity: [0, -10, 0]) {
    Mesh(.box).size([20, 1, 4]).position([0, -0.5, 0]).body3d(.static).id("floor")
    for crate, i in crates key crate {
        Mesh(.box).position([i * 2, 4, 0]).rotation([0, i * 10, 0]).body3d(.dynamic).id(crate)
    }
}.frame(height: 300)
"#,
    );
    for frames in [30, 240] {
        let mut game = Game::open(&bytes, Trust::App);
        game.run(frames);
        let before = ["b", "c"].map(|id| game.body(id));
        game.send("take", &[]);
        assert_eq!(["b", "c"].map(|id| game.body(id)), before);
        game.run(240);
        near(game.at("b")[0], 2., 0.01);
        near(game.at("c")[1], 0.5, 0.01);
    }
}

#[test]
fn a_kinematic_body_reaches_its_new_place_in_a_scene_at_rest() {
    let bytes = compile(
        r#"
state open = false
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
    Mesh(.box).position([open ? 30 : 0, 1, 0]).rotation([0, open ? 90 : 0, 0]).body3d(.kinematic).id("door")
    Group { Mesh(.box).body3d(.kinematic).id("handle") }.position([open ? 4 : 0, 3, 0])
    Mesh(.box).position([open ? 3 : 0, 5, 0]).body3d(.kinematic, velocity: [0, 1, 0]).id("bird")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::App);
    game.run(60);
    game.set("open", Input::Bool(true));
    for _ in 0..60 {
        game.tick(1. / 120.);
    }
    near(game.at("door")[0], 30., 1e-3);
    near(game.at("handle")[0], 4., 1e-3);
    near(game.at("bird")[0], 0., 1e-3);
}

#[test]
fn a_static_body_moves_with_the_animation_of_its_node() {
    for depth in ["4", "open ? 6 : 4"] {
        let bytes = compile(&format!(
            r#"
state open = false
Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {{
    Mesh(.box).size([1, 2, {depth}]).position([open ? 5 : 0, 1, 0]).animation(0.5).body3d(.static).id("door")
}}.frame(height: 300)
"#
        ));
        let mut game = Game::open(&bytes, Trust::App);
        let drawn = |game: &Game<'_>| game.ask("g3d.position", &[Input::Text("door")]).point()[0];
        game.set("open", Input::Bool(true));
        game.run(15);
        let middle = drawn(&game);
        assert!(middle > 0.5 && middle < 4.5, "{depth} {middle}");
        near(game.at("door")[0], middle, 1e-3);
        game.run(45);
        near(drawn(&game), 5., 1e-3);
        near(game.at("door")[0], 5., 1e-3);
    }
}

#[test]
fn a_breakable_body_breaks_and_its_sensor_hears_it_leave() {
    let bytes = compile(
        r#"
import g3d
state entered = false
state exited = false
state broke = false
state impact = 0
state around = []
on look() { around = g3d.regionQuery(-2, -1, -2, 2, 3, 2) }
on physicsSensorEnter3d(a, b) { if a == "gate" && b == "ball" { entered = true } }
on physicsSensorExit3d(a, b) { if a == "gate" && b == "ball" { exited = true } }
on physicsBreak3d(a, kind, value) { if a == "ball" { broke = true } }
on physicsContactImpulse3d(a, b, value) { impact = value }
Scene3D(gravity: [0, -10, 0], shadows: false) {
    Mesh(.box).size([5, 0.3, 5]).position([0, -0.15, 0]).body3d(.static).id("floor")
    Mesh(.box).size([3, 0.2, 3]).position([0, 1.5, 0]).visible(false).body3d(.sensor).id("gate")
    Mesh(.sphere).size(0.6).position([0, 3, 0]).body3d(.breakable, breakImpulse: 0.01).id("ball")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    game.run(180);
    assert_eq!(["entered", "exited", "broke"].map(|name| game.state(name)), [Flag(true), Flag(true), Flag(true)]);
    assert!(game.state("impact").number() > 0.);
    assert_eq!(game.body("ball"), Nil);
    game.send("look", &[]);
    assert_eq!(heard(&game, "around"), ["floor", "gate"]);
}

#[test]
fn a_breakable_body_without_a_limit_breaks_at_one() {
    let bytes = compile(
        r#"
state log = []
state ticks = 0
on fixedTick(dt) { ticks += 1 }
on physicsBreak3d(id, kind, amount) { log = log + ["\(id) \(kind) \(amount >= 1)"] }
Scene3D(gravity: [0, -10, 0]) {
    Mesh(.box).size([9, 0.3, 5]).position([0, -0.15, 0]).body3d(.static).id("floor")
    Mesh(.box).size(1).position([2, 2, 0]).body3d(.breakable).id("vase")
    Mesh(.box).size(0.3).position([-2, 0.5, 0]).body3d(.breakable).id("cup")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    game.run(120);
    assert!(game.state("ticks").number() > 100.);
    assert_eq!(heard(&game, "log"), ["vase body true"]);
    assert_eq!(game.body("vase"), Nil);
    near(game.at("cup")[1], 0.15, 0.02);
}

#[test]
fn a_broken_body_comes_back_with_a_reset_and_with_a_new_limit() {
    let bytes = compile(
        r#"
state limit = 0.01
state more = false
state log = []
on physicsBreak3d(id, kind, amount) { log = log + ["\(id) \(kind) \(amount > 0.01)"] }
Scene3D(gravity: [0, -10, 0]) {
    Mesh(.box).size([5, 0.3, 5]).position([0, -0.15, 0]).body3d(.static).id("floor")
    Mesh(.sphere).size(0.6).position([0, 2, 0]).body3d(.dynamic, breakImpulse: limit).id("ball")
    if more { Mesh(.box).size(0.4).position([2, 1, 0]).body3d(.dynamic).id("late") }
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    game.run(1);
    near(game.at("ball")[1], 2., 0.05);
    game.run(120);
    assert_eq!(game.body("ball"), Nil);
    assert_eq!(heard(&game, "log"), ["ball body true"]);
    game.tell("g3d.reset", &[]);
    game.run(2);
    near(game.at("ball")[1], 2., 0.05);
    game.run(120);
    assert_eq!(game.body("ball"), Nil);
    assert_eq!(heard(&game, "log"), ["ball body true"; 2]);
    game.set("more", Input::Bool(true));
    game.run(60);
    near(game.at("late")[1], 0.2, 0.05);
    assert_eq!(game.body("ball"), Nil);
    game.set("limit", Input::Int(1000));
    game.run(3);
    near(game.at("ball")[1], 2., 0.05);
    game.run(120);
    near(game.at("ball")[1], 0.3, 0.05);
    assert_eq!(heard(&game, "log").len(), 2);
}

#[test]
fn a_cloth_tells_how_many_threads_it_tore() {
    let bytes = compile(
        r#"
state torn = 0
state others = 0
on physicsBreak3d(id, kind, amount) { if id == "sail" && kind == "edge" { torn += amount } else { others += 1 } }
Scene3D(gravity: [0, 0, 0]) {
    Mesh(.plane).size([2, 1, 2]).body3d(.cloth, pinned: .left, tear: 1.2).id("sail")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    game.run(30);
    near(game.state("torn").number(), 0., 0.);
    game.tell("g3d.setVelocity", &along("sail", 60));
    game.run(30);
    let torn = game.state("torn").number();
    assert!(torn >= 1. && torn.fract() == 0., "{torn}");
    assert_eq!(game.state("others"), Whole(0));
}

#[test]
fn a_soft_body_crosses_an_invisible_sensor() {
    let bytes = compile(
        r#"
state events = []
on physicsSensorEnter3d(sensor, other) { events = events + [sensor + ":" + other] }
on physicsSensorExit3d(sensor, other) { events = events + ["left:" + other] }
Scene3D(gravity: [0, 0, 0]) {
    Mesh(.box).size([1.5, 1.5, 1.5]).visible(false).body3d(.sensor).id("gate")
    Mesh(.sphere).size(0.8).position([-2, 0, 0]).body3d(.soft).id("bubble")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    for x in [0, 2] {
        game.tell("g3d.place", &along("bubble", x));
        game.run(4);
    }
    assert_eq!(heard(&game, "events"), ["gate:bubble", "left:bubble"]);
}

#[test]
fn a_page_moves_a_soft_body_and_hears_it() {
    let bytes = compile(
        r#"
state gate = true
state events = []
on physicsSensorEnter3d(sensor, other) { events = events + [other + " enters " + sensor] }
on physicsSensorExit3d(sensor, other) { events = events + [other + " leaves " + sensor] }
on physicsSleep3d(id) { events = events + [id + " sleeps"] }
on physicsWake3d(id) { events = events + [id + " wakes"] }
Scene3D(gravity: [0, 0, 0]) {
    if gate { Mesh(.box).size(1.5).position([5, 0, 0]).visible(false).body3d(.sensor).id("gate") }
    Mesh(.sphere).size(0.8).body3d(.soft).id("bubble")
}.frame(width: 400, height: 320)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 440., 460.);
    let mut side = |order: &str, times: usize| {
        game.tell("g3d.place", &along("bubble", 0));
        for _ in 0..times {
            game.tell(order, &along("bubble", 1));
        }
        game.run(15);
        let ray = numbers(&[4., 0., 0., -4., 0., 0.]);
        game.ask("g3d.raycast", &ray).field("x").number()
    };
    let start = side("g3d.push", 0);
    let step = side("g3d.setVelocity", 1) - start;
    assert!(step > 0.1, "{step}");
    near(side("g3d.setVelocity", 2), start + step, 0.01);
    near(side("g3d.push", 1), start + step, 0.01);
    near(side("g3d.push", 2), start + 2. * step, 0.01);

    game.run(240);
    assert_eq!(heard(&game, "events"), ["bubble sleeps"]);
    game.tell("g3d.place", &along("bubble", 5));
    game.run(4);
    game.set("gate", Input::Bool(false));
    game.run(4);
    let events = ["bubble sleeps", "bubble wakes", "bubble enters gate", "bubble leaves gate"];
    assert_eq!(heard(&game, "events"), events);
}

#[test]
fn a_custom_body_answers_forces_queries_and_contacts() {
    let bytes = compile(
        r#"
import g3d
state info = ["mass": 0]
state touching = 0
state near = []
state lift = true
on fixedTick(dt) {
    let b = g3d.body("pod")
    if lift { g3d.force("pod", [0, 9.81 * b.mass, 0]) }
    info = b
    touching = count(g3d.contacts("box"))
    near = g3d.overlap([4, 0.8, 0], 0.1)
}
Scene3D(tickHz: 60) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static).id("floor")
    Mesh(.sphere).size(0.5).position([0, 3, 0]).body3d(.custom, mass: 2).id("pod")
    Mesh(.box).size(1).position([4, 0.5, 0]).body3d(.custom, mass: 5, inertia: [1, 1, 1]).id("box")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(120);
    near(game.state("info").field("mass").number(), 2., 1e-4);
    near(game.at("pod")[1], 3., 0.02);
    assert_eq!(game.state("touching"), Whole(1));
    assert_eq!(heard(&game, "near"), ["box"]);
    let spin = numbers(&[0., 2., 0.]);
    game.tell("g3d.setSpin", &[Input::Text("box"), Input::List(&spin)]);
    near(game.body("box").field("spin").point()[1], 2., 1e-4);
    let turn = numbers(&[0., 0.7071068, 0., 0.7071068]);
    game.tell("g3d.orient", &[Input::Text("pod"), Input::List(&turn)]);
    near(game.body("pod").field("forward").point()[0], -1., 1e-4);
    game.set("lift", Input::Bool(false));
    game.run(120);
    assert!(game.at("pod")[1] < 1.);
}

fn along(id: &str, x: i64) -> [Input<'_>; 4] {
    [Input::Text(id), Input::Int(x), Input::Int(0), Input::Int(0)]
}

fn heard(game: &Game<'_>, name: &str) -> Vec<String> {
    let events = game.state(name);
    events.list().iter().map(|event| event.text().to_owned()).collect()
}

#[test]
fn the_side_keys_turn_the_car_of_a_page_to_their_own_side() {
    let bytes = compile(include_str!(
        "../../../../Tests/Fixtures/gallery/physics-vehicle-ragdoll-3d/page.loom"
    ));
    for (keys, side) in [(["right", "d"], 1.), (["left", "a"], -1.)] {
        for key in keys {
            let mut game = Game::sized(&bytes, Trust::User, 600., 600.);
            game.run(60);
            for key in ["up", key] {
                game.send("key", &[Input::Text(key), Input::Bool(true)]);
            }
            game.run(60);
            let at = game.at("car");
            assert!(at[0] * side > 0.3 && at[2] < -1., "{key} {at:?}");
        }
    }
}
