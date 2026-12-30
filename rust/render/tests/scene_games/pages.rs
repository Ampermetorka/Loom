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
    let mut game = Game::sized(&bytes, Trust::User, 800., 600.);
    game.set(
        "target",
        Input::List(&[Input::Int(18), Input::Double(6.1), Input::Int(-26)]),
    );
    let delivered = (0..40 * 60).any(|_| {
        game.tick(1. / 60.);
        game.state("delivered") == Whole(1)
    });
    assert!(delivered, "{:?}", game.at("bird"));
    assert_eq!(game.ask("g3d.tickBudget", &[]).field("frozen"), &Flag(false));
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
