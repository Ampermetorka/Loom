use super::*;

fn flight(preset: &str, y: f64, speed: f64, input: &str, pilot: &str, wind: f64) -> Vec<u8> {
    let back = -speed;
    compile(&format!(
        r#"
import g3d
import flight from "loom:flight"
import wind from "loom:wind"
state s = flight.start
state seen = []
state air = wind.field([1, 0, 0], {wind:?}, 0.3, 0.5)
on fixedTick(dt) {{
    let b = g3d.body("f")
    let c = g3d.contacts("f")
    let target = {pilot}
    let hit = g3d.shapeCast(0.3, b.position[0], b.position[1], b.position[2], flight.feeler(b, 1)[0], flight.feeler(b, 1)[1], flight.feeler(b, 1)[2], ["world"])
    let pilotInput = target == nil ? nil : flight.autopilot(flight.{preset}, s, b, target, hit, true)
    let input = pilotInput ?? {input}
    s = flight.step(flight.{preset}, s, b, c, input, wind.at(air, b.position, g3d.fixedTime()), 9.81, dt)
    g3d.force("f", s.force)
    g3d.setSpin("f", s.spin)
    if s.impulse[1] != 0 {{ g3d.applyImpulse("f", s.impulse) }}
    if pilotInput != nil && pilotInput.arrived && !s.landed {{
        g3d.place("f", target[0], target[1] + 0.2, target[2])
        s = flight.step(flight.{preset}, s, g3d.body("f"), [["normal": [0, 1, 0]]], flight.still, [0, 0, 0], 9.81, dt)
    }}
    if !contains(seen, s.state) {{ seen.append(s.state) }}
}}
Scene3D(tickHz: 60, layers: ["world", "flyer"]) {{
    Mesh(.plane).size([4000, 1, 4000]).body3d(.static, layer: "world").id("ground")
    Mesh(.box).size([4, 4, 4]).position([0, 2, -40]).body3d(.static, layer: "world").id("house")
    Mesh(.box).size([0.4, 0.4, 0.6]).position([0, {y:?}, 0]).body3d(.custom, mass: 1, layer: "flyer", collidesWith: ["world"], velocity: [0, 0, {back:?}], linearDamping: 0, angularDamping: 0).id("f")
}}.frame(height: 300)
"#
    ))
}

#[test]
fn a_glider_loses_little_height_for_the_way_it_flies() {
    let bytes = flight("glider", 300., 13., "flight.still", "nil", 0.);
    let mut game = Game::open(&bytes, Trust::User);
    game.run(240);
    let a = game.at("f");
    game.run(600);
    let b = game.at("f");
    let (lost, travelled) = (a[1] - b[1], (b[0] - a[0]).hypot(b[2] - a[2]));
    assert!(lost > 1., "{lost}");
    assert!(travelled / lost > 8., "{}", travelled / lost);
    assert_eq!(game.state("s").field("stalled"), &Flag(false));
}

#[test]
fn a_slow_bird_with_its_nose_up_stalls_and_drops() {
    let bytes = flight(
        "bird",
        100.,
        3.,
        "flight.controls(1, 0, 0, 0, false)",
        "nil",
        0.,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(180);
    assert!(
        game.state("seen")
            .list()
            .contains(&Found::Text("stalled".into()))
    );
    assert!(game.at("f")[1] < 97.);
}

#[test]
fn flapping_climbs_and_a_right_bank_turns_right() {
    let bytes = flight(
        "bird",
        50.,
        8.,
        "flight.controls(0.3, 0.6, 0, 0, true)",
        "nil",
        0.,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(300);
    let bird = game.at("f");
    assert!(bird[1] > 52. && bird[0] > 3., "{bird:?}");
}

#[test]
fn a_plane_holds_its_height_and_a_drone_hovers_climbs_and_moves() {
    let bytes = flight(
        "plane",
        200.,
        22.,
        "flight.controls(0.1, 0, 0, 0.8, false)",
        "nil",
        0.,
    );
    let mut plane = Game::open(&bytes, Trust::User);
    plane.run(360);
    let place = plane.at("f");
    assert!(place[1] > 195. && place[2] < -100., "{place:?}");
    let bytes = flight("drone", 10., 0., "flight.still", "nil", 0.);
    let mut drone = Game::open(&bytes, Trust::User);
    drone.run(300);
    near(drone.at("f")[1], 10., 0.3);
    let bytes = flight(
        "drone",
        10.,
        0.,
        "flight.controls(0.5, 0, 0, 0.5, false)",
        "nil",
        0.,
    );
    let mut climb = Game::open(&bytes, Trust::User);
    climb.run(180);
    let place = climb.at("f");
    assert!(place[1] > 12. && place[2] < -2., "{place:?}");
}

#[test]
fn a_bird_lands_on_the_roof_it_is_sent_to_and_stays() {
    let bytes = flight(
        "bird",
        14.,
        8.,
        "flight.still",
        "s.landed ? nil : [0, 4, -40]",
        0.,
    );
    let mut game = Game::open(&bytes, Trust::User);
    let landed = (0..30 * 60).position(|_| {
        game.tick(1. / 60.);
        game.state("s").field("landed") == &Flag(true)
    });
    assert!(
        landed.is_some_and(|frame| frame > 0),
        "{:?} {:?}",
        game.at("f"),
        game.state("s")
    );
    game.run(60);
    let state = game.state("s");
    assert_eq!(state.field("landed"), &Flag(true));
    let bird = game.at("f");
    let away = (bird[0].powi(2) + (bird[1] - 4.2).powi(2) + (bird[2] + 40.).powi(2)).sqrt();
    near(away, 0., 0.5);
    assert_eq!(state.field("state").text(), "landed");
}

#[test]
fn a_flight_is_the_same_at_60_and_at_120_frames_a_second() {
    let bytes = flight(
        "bird",
        30.,
        8.,
        "flight.controls(0.2, 0.4, 0, 0, true)",
        "nil",
        3.,
    );
    let (mut slow, mut fast) = (
        Game::open(&bytes, Trust::User),
        Game::open(&bytes, Trust::User),
    );
    slow.run(240);
    for _ in 0..480 {
        fast.tick(1. / 120.);
    }
    assert_eq!(
        slow.ask("g3d.fixedTime", &[]),
        fast.ask("g3d.fixedTime", &[])
    );
    assert_eq!(slow.at("f"), fast.at("f"));
}
