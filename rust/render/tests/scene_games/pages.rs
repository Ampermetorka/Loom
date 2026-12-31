use super::*;

macro_rules! gallery {
    ($id:literal) => {
        include_str!(concat!(
            "../../../../Tests/Fixtures/gallery/",
            $id,
            "/page.loom"
        ))
    };
}

#[test]
fn every_page_about_games_runs_for_three_seconds() {
    for (id, source) in [
        ("gamecore-camera", gallery!("gamecore-camera")),
        ("gamecore-layers", gallery!("gamecore-layers")),
        ("gamecore-loop", gallery!("gamecore-loop")),
        ("gamecore-navmesh", gallery!("gamecore-navmesh")),
        ("gamecore-pathfinding", gallery!("gamecore-pathfinding")),
        ("gamecore-platformer", gallery!("gamecore-platformer")),
        ("gamecore-sprites", gallery!("gamecore-sprites")),
        ("gamecore-tilemap", gallery!("gamecore-tilemap")),
    ] {
        let bytes = compile(source);
        let mut game = Game::sized(&bytes, Trust::User, 720., 900.);
        game.run(180);
        let has_world = ["g3d", "p2d"]
            .into_iter()
            .filter(|library| source.contains(&format!("import {library}\n")))
            .any(|library| matches!(game.ask(&format!("{library}.time"), &[]), Found::Number(_)));
        assert!(has_world, "{id}");
    }
}

#[test]
fn a_restarted_canyon_glide_clears_its_steering() {
    let bytes = plain(gallery!("game-glide"));
    let mut game = Game::sized(&bytes, Trust::App, 640., 500.);
    game.send(
        "tap3d",
        &[
            Input::Text("glider"),
            Input::Double(3.),
            Input::Double(2.),
            Input::Double(0.),
        ],
    );
    game.send("key", &[Input::Text("up"), Input::Bool(true)]);
    assert_eq!(
        ["sx", "sy"].map(|name| game.state(name)),
        [Whole(1), Whole(1)]
    );
    game.send("key", &[Input::Text("r"), Input::Bool(true)]);
    assert_eq!(
        ["sx", "sy"].map(|name| game.state(name)),
        [Whole(0), Whole(0)]
    );
}

#[test]
fn a_reset_of_the_joints_page_returns_the_motor_values() {
    let bytes = plain(gallery!("g3d-joints"));
    let mut game = Game::sized(&bytes, Trust::App, 640., 600.);
    for key in ["right", "down"] {
        game.send("key", &[Input::Text(key), Input::Bool(true)]);
    }
    assert_eq!(game.state("speed").number(), 90.);
    game.send("key", &[Input::Text("r"), Input::Bool(true)]);
    assert_eq!(game.state("speed").number(), 60.);
    assert_eq!(game.state("lift").number(), 0.8);
}

#[test]
fn the_hero_of_the_platformer_page_runs_and_collects_coins() {
    let bytes = compile(gallery!("gamecore-platformer"));
    let mut game = Game::sized(&bytes, Trust::User, 720., 600.);
    let hero = Input::Text("hero");
    let camera = game.ask("p2d.camera", &[]);
    game.run(60);
    assert_eq!(
        game.ask("p2d.controller", &[hero]).field("grounded"),
        &Flag(true)
    );
    for frame in 0..240 {
        game.tell(
            "p2d.input",
            &[hero, Input::Int(1), Input::Bool(frame % 40 < 20)],
        );
        game.tick(1. / 60.);
    }
    assert!(game.ask("p2d.controller", &[hero]).field("x").number() > 300.);
    game.tell(
        "p2d.place",
        &[hero, Input::Double(184.), Input::Double(90.)],
    );
    game.tell(
        "p2d.velocity",
        &[hero, Input::Double(0.), Input::Double(0.)],
    );
    for _ in 0..40 {
        game.tell("p2d.input", &[hero, Input::Int(1), Input::Bool(false)]);
        game.tick(1. / 60.);
    }
    assert_eq!(game.state("coins"), Whole(1));
    assert_eq!(game.ask("p2d.tile", &numbers(&[200., 104.])), Whole(0));
    let after = game.ask("p2d.camera", &[]);
    assert_ne!(after, camera);
    let center = after.field("x").number() + after.field("w").number() / 2.;
    assert_ne!(center, 360. / 1.25);
}

#[test]
fn the_pathfinding_page_finds_a_route() {
    let bytes = compile(gallery!("gamecore-pathfinding"));
    let game = Game::sized(&bytes, Trust::User, 720., 600.);
    let mut arguments = numbers(&[24., 24., 440., 140.]);
    arguments.push(Input::Bool(true));
    let route = game.ask("p2d.path", &arguments);
    assert!(route.list().len() > 2, "{route:?}");
}

#[test]
fn a_wall_built_by_a_click_turns_the_route_at_once() {
    let bytes = compile(gallery!("gamecore-pathfinding"));
    let mut game = Game::sized(&bytes, Trust::User, 720., 600.);
    let mut arguments = numbers(&[24., 24., 440., 140.]);
    arguments.push(Input::Bool(true));
    let before = game.ask("p2d.path", &arguments);
    let corner = &before.list()[1];
    let click = [0, 1].map(|i| corner.list()[i].number());
    game.set("build", Input::Bool(true));
    game.send("tap", &numbers(&click));
    let built = game.ask("p2d.path", &arguments);
    assert_ne!(built, before);
    assert_eq!(game.state("route"), built);
    game.send("tap", &numbers(&click));
    assert_eq!(game.state("route"), before);
}

#[test]
fn the_hero_of_the_character_page_climbs_the_stairs() {
    let bytes = compile(gallery!("physics-character-3d"));
    let mut game = Game::sized(&bytes, Trust::User, 600., 600.);
    game.tell(
        "g3d.walk",
        &[Input::Text("hero"), Input::Int(3), Input::Int(0)],
    );
    game.run(240);
    assert!(game.at("hero")[0] > 3., "{:?}", game.at("hero"));
}

#[test]
fn the_car_and_the_ragdolls_of_a_page_stay_together() {
    let bytes = compile(gallery!("physics-vehicle-ragdoll-3d"));
    let mut game = Game::sized(&bytes, Trust::User, 600., 600.);
    let mut joints = Vec::new();
    for id in ["bob", "ann"] {
        for (part, to, pin) in [
            ("torso", "pelvis", -0.22),
            ("head", "torso", -0.13),
            ("arm-1", "torso", 0.17),
            ("arm1", "torso", 0.17),
            ("forearm-1", "arm-1", 0.15),
            ("forearm1", "arm1", 0.15),
            ("thigh-1", "pelvis", 0.21),
            ("thigh1", "pelvis", 0.21),
            ("shin-1", "thigh-1", 0.2),
            ("shin1", "thigh1", 0.2),
        ] {
            let (part, to) = (format!("{id}.{part}"), format!("{id}.{to}"));
            let (a, b) = (game.at(&part), game.at(&to));
            joints.push((part, pin, to, [a[0] - b[0], a[1] + pin - b[1]]));
        }
    }
    assert_eq!(joints.len(), 20);
    game.tell(
        "g3d.drive",
        &[Input::Text("car"), Input::Int(1), Input::Double(-0.3)],
    );
    game.run(360);
    let point = |id: &str, [x, y]: [f64; 2]| {
        let body = game.body(id);
        let [at, right, up] = ["position", "right", "up"].map(|name| body.field(name).point());
        [0, 1, 2].map(|i| at[i] + right[i] * x + up[i] * y)
    };
    let distance =
        |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    for (part, pin, to, anchor) in &joints {
        let apart = distance(point(part, [0., *pin]), point(to, *anchor));
        assert!(apart < 0.05, "{part} {apart}");
    }
    for id in ["bob", "ann"] {
        let part = |name: &str| game.at(&format!("{id}.{name}"));
        assert!(distance(part("head"), part("torso")) < 0.5, "{id}");
        assert!(distance(part("shin1"), part("thigh1")) < 0.6, "{id}");
        assert!(part("head")[1] > -0.1, "{id}");
        assert!(part("torso")[1] < 1.2, "{id}");
    }
    assert!(
        game.ask("g3d.vehicle", &[Input::Text("car")])
            .field("speed")
            .number()
            .abs()
            > 2.
    );
}

#[test]
fn the_flight_page_delivers_the_letter() {
    let bytes = compile(gallery!("g3d-flight"));
    deliver_letter(&bytes);
}

fn deliver_letter(bytes: &[u8]) -> Game<'_> {
    let mut game = Game::sized(bytes, Trust::User, 800., 600.);
    game.set(
        "target",
        Input::List(&[Input::Int(18), Input::Double(6.1), Input::Int(-26)]),
    );
    let delivered = (0..40 * 60).any(|_| {
        game.tick(1. / 60.);
        game.state("delivered") == Whole(1)
    });
    let bird = game.at("bird");
    assert!(delivered, "{bird:?}");
    assert_eq!(game.ask("g3d.tickBudget", &[]).field("frozen"), &Flag(false));
    game
}

#[test]
fn both_wings_follow_the_bird_until_delivery() {
    let wing = ".rotation([0, 0, side * flapAngle(s)]).attach(to: \"bird\")";
    let page = gallery!("g3d-flight").replace(wing, &format!("{wing}.id(\"wing\\(side)\")"));
    let bytes = compile(&page);
    let game = deliver_letter(&bytes);
    let bird = game.at("bird");
    for wing in ["wing-1", "wing1"] {
        let place = game.ask("g3d.position", &[Input::Text(wing)]).point();
        let apart = (0..3)
            .map(|i| (place[i] - bird[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(apart > 0.01 && apart < 1., "{wing} {place:?} {bird:?}");
    }
}

fn pebbles(bytes: &[u8]) -> Vec<Found> {
    let mut game = Game::sized(bytes, Trust::App, 640., 560.);
    let keys = [
        "space", "left", "space", "right", "right", "space", "up", "space",
    ];
    for frame in 0..900 {
        if frame % 40 == 0 {
            game.send("key", &[Input::Text(keys[frame / 40 % keys.len()])]);
        }
        game.tick(1. / 120.);
    }
    let mut found = ["knocked", "caught", "bumps", "next", "aim", "power"]
        .map(|name| game.state(name))
        .to_vec();
    let mill = game.body("mill");
    found.extend(["rotation", "position"].map(|name| mill.field(name).clone()));
    found
}

#[test]
fn the_pebble_mill_plays_the_same_way_twice() {
    let bytes = compile(include_str!(
        "../../../../Tests/Fixtures/demos/games/pebblemill.loom"
    ));
    let first = pebbles(&bytes);
    assert_eq!(first, pebbles(&bytes));
    let [knocked, _, bumps, next, _, _, rotation, position] = &first[..] else {
        panic!()
    };
    assert_eq!(next, &Whole(11));
    assert!(!knocked.list().is_empty(), "{first:?}");
    assert!(bumps.number() > 0., "{first:?}");
    near(position.point()[0], 4.5, 0.05);
    let angle = 2. * rotation.list()[3].number().abs().min(1.).acos();
    assert!(angle > 0.1, "{angle}");
}

fn mossling(bytes: &[u8]) -> Vec<Found> {
    let mut game = Game::sized(bytes, Trust::App, 392., 640.);
    let keys = ["up", "up", "left", "up", "right", "up", "down", "up"];
    for frame in 0..1500 {
        if frame % 20 == 0 {
            let key = match game.state("dead") {
                Flag(true) => "space",
                _ => keys[frame / 20 % keys.len()],
            };
            game.send("key", &[Input::Text(key)]);
        }
        game.tick(1. / 120.);
    }
    let names = [
        "best", "lanes", "score", "row", "col", "hero", "dead", "reason", "mail", "seed",
    ];
    let mut found = names.map(|name| game.state(name)).to_vec();
    found.push(game.ask("g3d.time", &[]));
    found
}

#[test]
fn the_mossling_carries_its_mail_the_same_way_twice() {
    let bytes = compile(include_str!(
        "../../../../Tests/Fixtures/demos/games/mossling.loom"
    ));
    let first = mossling(&bytes);
    assert_eq!(first, mossling(&bytes));
    assert!(first[0].number() > 0., "{first:?}");
    assert_eq!(first[1].list().len(), 30);
}

#[test]
fn every_preset_of_the_weather_is_a_system_of_particles() {
    let bytes = plain(
        r##"
import weather from "loom:weather"
state level = 0.8
Scene3D(background: "#000", wetness: weather.wetness(level), mist: weather.mist(level), gust: 2) {
    weather.Rain(intensity: level)
    weather.HeavyRain(intensity: level)
    weather.Hail()
    weather.Snow()
    weather.Debris()
    weather.Meteors()
    weather.Fireflies(at: [2, 0.8, 1])
    weather.FallingLeaves()
    weather.Petals()
    weather.Dust()
}.frame(width: 300, height: 200)
"##,
    );
    let game = Game::open(&bytes, Trust::App);
    let nodes = records(&game, NODE3D);
    let systems: Vec<_> = nodes
        .iter()
        .filter(|node| node.field("kind").text() == "particles")
        .collect();
    assert_eq!(systems.len(), 11);
    let rain = systems[0].field("particles");
    near(rain.field("count").number(), 7200., 0.);
    assert_eq!(rain.field("follow").text(), "camera");
    assert_eq!(rain.field("collide"), &Flag(true));
    near(rain.field("splash").field("count").number(), 2., 0.);
    assert_eq!(rain.field("velocity").list()[0].point(), [0., -12., 0.]);
    near(rain.field("rings").number(), 0.8, 1e-6);
    let scene = &records(&game, SCENE3D)[0];
    near(scene.field("wetness").number(), 0.96, 1e-9);
    near(scene.field("mist").number(), 8. / 15., 1e-9);
    assert!(game.moving());
}
