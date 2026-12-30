use super::*;

const COURSE: &str = r#"
import g3d
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static).id("floor")
    Mesh(.box).size([2, 0.2, 4]).position([3, 0.1, 0]).body3d(.static).id("step")
    Mesh(.box).size([1, 3, 4]).position([9, 1.5, 0]).body3d(.static).id("wall")
    Mesh(.box).size([3, 0.2, 3]).position([0, 0.1, 8]).body3d(.kinematic, velocity: [1, 0, 0]).id("platform")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 2, 0]).body3d(.character, step: 0.3, jump: 5).id("hero")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 2, 8]).body3d(.character).id("rider")
}.frame(height: 300)
"#;

fn grounded(game: &Game<'_>, id: &str) -> Found {
    game.ask("g3d.grounded", &[Input::Text(id)])
}

#[test]
fn a_character_lands_steps_up_stops_at_a_wall_jumps_and_rides() {
    let bytes = compile(COURSE);
    let mut game = Game::open(&bytes, Trust::User);
    game.run(90);
    assert_eq!(grounded(&game, "hero"), Flag(true));
    near(game.at("hero")[1], 0.9, 0.06);
    game.tell("g3d.walk", &[Input::Text("hero"), Input::Int(3), Input::Int(0)]);
    game.run(72);
    let hero = game.at("hero");
    assert!(hero[0] > 2.4, "{hero:?}");
    near(hero[1], 1.1, 0.08);
    game.run(180);
    let hero = game.at("hero");
    assert!(hero[0] < 8.5 - 0.3 + 0.05 && hero[0] > 8., "{hero:?}");
    near(hero[1], 0.9, 0.08);
    game.tell("g3d.walk", &[Input::Text("hero"), Input::Int(0), Input::Int(0)]);
    game.tell("g3d.jump", &[Input::Text("hero")]);
    game.run(18);
    assert!(game.at("hero")[1] > 1.6);
    assert_eq!(grounded(&game, "hero"), Flag(false));
    game.run(120);
    assert_eq!(grounded(&game, "hero"), Flag(true));
    near(game.at("hero")[1], 0.9, 0.06);
    let (rider, platform) = (game.at("rider"), game.at("platform"));
    game.run(60);
    near(game.at("rider")[0] - rider[0], game.at("platform")[0] - platform[0], 0.05);
    assert!(game.at("rider")[0] > 3.);
    near(game.at("rider")[1], 1.1, 0.08);
    assert_eq!(grounded(&game, "floor"), Nil);
}

#[test]
fn a_character_rides_a_rising_platform() {
    let bytes = compile(
        r#"
import g3d
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.box).size([3, 0.2, 3]).position([0, 0.1, 0]).body3d(.kinematic, velocity: [0, 1, 0]).id("lift")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 1.2, 0]).body3d(.character).id("rider")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(120);
    near(game.at("rider")[1] - game.at("lift")[1], 1.02, 0.05);
    assert_eq!(grounded(&game, "rider"), Flag(true));
}

#[test]
fn a_character_with_a_layer_jumps_from_standing() {
    let bytes = compile(
        r#"
import g3d
Scene3D(layers: ["hero", "ground"]) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static, layer: "ground")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 1, 0]).body3d(.character, layer: "hero").id("hero")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(90);
    assert_eq!(grounded(&game, "hero"), Flag(true));
    near(game.at("hero")[1], 0.9, 0.06);
    game.tell("g3d.jump", &[Input::Text("hero")]);
    game.run(18);
    assert!(game.at("hero")[1] > 1.6);
    assert_eq!(grounded(&game, "hero"), Flag(false));
}
