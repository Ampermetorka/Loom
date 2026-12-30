use super::*;

const STACK: &str = r#"
import g3d
state ticks = 0
on fixedTick(dt) { ticks += 1 }
Scene3D(timeScale: 1, tickHz: 30) {
    Mesh(.plane).size([20, 1, 20]).body3d(.static)
    Mesh(.box).size([1, 1, 1]).position([0, 3, 0]).rotation([10, 20, 30]).body3d(.dynamic).id("a")
    Mesh(.box).size([1, 1, 1]).position([0.3, 5, 0.2]).body3d(.dynamic).id("b")
}.frame(height: 300)
"#;

#[test]
fn a_stack_falls_the_same_way_at_60_and_at_120_frames_a_second() {
    let bytes = compile(STACK);
    let (mut slow, mut fast) = (
        Game::open(&bytes, Trust::User),
        Game::open(&bytes, Trust::User),
    );
    for _ in 0..180 {
        slow.tick(1. / 60.);
    }
    for _ in 0..360 {
        fast.tick(1. / 120.);
    }
    for game in [&slow, &fast] {
        near(game.ask("g3d.fixedTime", &[]).number(), 3., 1e-6);
        assert_eq!(game.state("ticks"), Whole(90));
    }
    assert_eq!(slow.at("a"), fast.at("a"));
    assert_eq!(slow.at("b"), fast.at("b"));
}

#[test]
fn half_the_time_scale_makes_half_the_physics_steps() {
    let bytes = compile(&STACK.replace("timeScale: 1", "timeScale: 0.5"));
    let mut game = Game::open(&bytes, Trust::User);
    game.run(120);
    near(game.ask("g3d.fixedTime", &[]).number(), 1., 1e-6);
}

#[test]
fn layers_decide_what_bodies_sensors_and_rays_meet() {
    let bytes = compile(
        r#"
import g3d
state seen = ""
on sensor3d(a, b) { seen = seen + a + ":" + b + ";" }
Scene3D(layers: ["player", "enemy", "ground", "trigger"]) {
    Mesh(.box).size([20, 1, 20]).position([0, -0.5, 0]).body3d(.static, layer: "ground").id("floor")
    Mesh(.box).size([1, 1, 1]).position([-3, 2, 0]).body3d(.dynamic, layer: "player", collidesWith: ["ground"]).id("p")
    Mesh(.box).size([1, 1, 1]).position([-3, 4, 0]).body3d(.dynamic, layer: "player", collidesWith: ["ground"]).id("p2")
    Mesh(.box).size([1, 1, 1]).position([3, 2, 0]).body3d(.dynamic, layer: "enemy", collidesWith: ["trigger"]).id("ghost")
    Mesh(.box).size([2, 2, 2]).position([-3, 1, 0]).body3d(.sensor, layer: "trigger", collidesWith: ["enemy", "player"]).id("zone")
    Mesh(.box).size([2, 2, 2]).position([3, 1, 0]).body3d(.sensor, layer: "trigger", collidesWith: ["enemy", "player"]).id("zone2")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(120);
    near(game.at("p")[1], 0.5, 0.05);
    near(game.at("p2")[1], 0.5, 0.05);
    assert!(game.at("ghost")[1] < -2.);
    let seen = game.state("seen");
    assert!(seen.text().contains("zone2:ghost"), "{seen:?}");
    assert!(!seen.text().contains("zone:p"), "{seen:?}");
    let ray = |layers: Input<'_>| {
        let mut arguments = numbers(&[-3., 5., 0., -3., -5., 0.]);
        arguments.push(layers);
        game.ask("g3d.raycast", &arguments)
    };
    assert_eq!(
        ray(Input::List(&[Input::Text("ground")]))
            .field("id")
            .text(),
        "floor"
    );
    assert!(["p", "p2"].contains(&ray(Input::Text("player")).field("id").text()));
    assert_eq!(ray(Input::Text("trigger")), Nil);
}

#[test]
fn a_character_walks_through_a_layer_it_does_not_collide_with() {
    let bytes = compile(
        r#"
import g3d
Scene3D(layers: ["hero", "ground", "glass"]) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static, layer: "ground")
    Mesh(.box).size([1, 3, 4]).position([3, 1.5, 0]).body3d(.static, layer: "glass").id("glass")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 1, 0]).body3d(.character, layer: "hero", collidesWith: ["ground"]).id("hero")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(60);
    game.tell(
        "g3d.walk",
        &[Input::Text("hero"), Input::Int(3), Input::Int(0)],
    );
    game.run(180);
    let hero = game.at("hero");
    assert!(hero[0] > 5., "{hero:?}");
    near(hero[1], 0.9, 0.08);
}

#[test]
fn a_character_enters_the_sensors_of_its_layers_only() {
    let bytes = compile(
        r#"
import g3d
state hits = ""
on sensor3d(a, b) { hits = hits + a + ":" + b + ";" }
Scene3D(layers: ["hero", "ground", "trap", "secret"]) {
    Mesh(.plane).size([40, 1, 40]).body3d(.static, layer: "ground")
    Mesh(.box).size([1, 1, 4]).position([2, 0.5, 0]).body3d(.sensor, layer: "trap", collidesWith: ["hero"]).id("trap")
    Mesh(.box).size([1, 1, 4]).position([4, 0.5, 0]).body3d(.sensor, layer: "secret", collidesWith: ["hero"]).id("secret")
    Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 1, 0]).body3d(.character, layer: "hero", collidesWith: ["ground", "trap"]).id("hero")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.run(30);
    game.tell(
        "g3d.walk",
        &[Input::Text("hero"), Input::Int(3), Input::Int(0)],
    );
    game.run(150);
    assert!(game.at("hero")[0] > 5.);
    let hits = game.state("hits");
    assert!(hits.text().contains("trap:hero"), "{hits:?}");
    assert!(!hits.text().contains("secret"), "{hits:?}");
}

#[test]
fn the_follow_camera_stays_a_dead_zone_behind_and_settles_after_a_shake() {
    let bytes = compile(
        r#"
import g3d
state x = 0
Scene3D(camera: .follow("hero", offset: [0, 5, 5], smoothing: 0, deadZone: [2, 0, 2], bounds: [[-5, 0, -5], [5, 0, 5]])) {
    Mesh(.box).size([1, 1, 1]).position([x, 0, 0]).id("hero")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.tick(1. / 60.);
    assert_eq!(game.eye(), [0., 5., 5.]);
    for (x, frames, camera, accuracy) in [
        (0.5, 1, 0., 1e-5),
        (3., 1, 2., 1e-5),
        (30., 1, 5., 1e-5),
        (0., 60, 1., 1e-4),
    ] {
        game.set("x", Input::Double(x));
        game.run(frames);
        near(f64::from(game.eye()[0]), camera, accuracy);
    }
    let before = game.eye();
    game.tell("g3d.cameraShake", &[Input::Double(1.)]);
    assert!(game.moving());
    game.run(3);
    assert_ne!(game.eye(), before);
    game.run(120);
    assert!(!game.moving());
}

#[test]
fn the_follow_camera_catches_up_after_a_state_change_and_the_clock_stops() {
    for (options, camera) in [
        ("", 4.),
        ("deadZone: [1, 1, 1],", 3.5),
        ("lookAhead: 0.3,", 4.),
        ("bounds: [[-3, 0, -3], [3, 0, 3]],", 3.),
    ] {
        let bytes = compile(&format!(
            r#"
state x = 0
Scene3D(camera: .follow("hero", {options} offset: [0, 5, 5])) {{ Mesh(.box).position([x, 0, 0]).id("hero") }}.frame(height: 300)
"#
        ));
        let mut game = Game::open(&bytes, Trust::User);
        assert!(!game.moving(), "{options}");
        game.set("x", Input::Int(4));
        assert!(game.moving(), "{options}");
        for _ in 0..600 {
            if game.moving() {
                game.tick(1. / 60.);
            }
        }
        near(f64::from(game.eye()[0]), camera, 0.002);
        assert!(!game.moving(), "{options}");
    }
}

#[test]
fn a_shake_moves_a_fixed_camera_and_brings_it_back() {
    let bytes = compile(
        r#"
import g3d
Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
    Mesh(.box).id("a")
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    game.tick(1. / 60.);
    let eye = game.eye();
    game.tell("g3d.cameraShake", &[Input::Double(1.)]);
    game.run(2);
    assert_ne!(game.eye(), eye);
    game.run(120);
    assert_eq!(game.eye(), eye);
}

const LEVEL: &str = r#"
import g3d
state arrived = ""
on arrive3d(id) { arrived = id }
Scene3D(gravity: [0, -9.81, 0]) {
    Mesh(.box).size([6, 1, 6]).position([0, -0.5, 0]).body3d(.static).navmesh()
    Mesh(.box).size([2, 1, 6]).position([4, -0.5, 0]).body3d(.static).navmesh()
    Mesh(.box).size([6, 1, 6]).position([8, -0.5, 0]).body3d(.static).navmesh()
    Mesh(.box).size([6, 1, 6]).position([0, -0.5, 12]).body3d(.static).navmesh()
    Mesh(.box).size([0.6, 1.8, 0.6]).position([-2, 1, -2]).body3d(.character).id("hero")
}.frame(height: 300)
"#;

fn navigate(game: &mut Game<'_>, target: [f64; 3]) {
    let mut arguments = vec![Input::Text("hero")];
    arguments.extend(numbers(&target));
    arguments.push(Input::Double(4.));
    game.tell("g3d.navigate", &arguments);
}

#[test]
fn a_walk_follows_the_mesh_and_reports_its_arrival() {
    let bytes = compile(LEVEL);
    let mut game = Game::open(&bytes, Trust::User);
    game.run(60);
    let path = game.ask("g3d.navPath", &numbers(&[-2., 0., -2., 9., 0., 2.]));
    assert!(path.list().len() >= 2);
    near(path.list().last().unwrap().point()[0], 9., 0.01);
    assert_eq!(
        game.ask("g3d.navPath", &numbers(&[0., 0., 0., 0., 0., 12.])),
        Nil
    );
    let nearest = game.ask("g3d.navNearest", &numbers(&[20., 3., 0.])).point();
    near(nearest[0], 11., 0.01);
    near(nearest[1], 0., 0.01);
    navigate(&mut game, [9., 0., 2.]);
    game.run(300);
    assert_eq!(game.state("arrived").text(), "hero");
    let hero = game.at("hero");
    near(hero[0], 9., 0.2);
    near(hero[2], 2., 0.2);
}

#[test]
fn a_reset_stops_a_walk() {
    let bytes = compile(LEVEL);
    let mut game = Game::open(&bytes, Trust::User);
    game.run(60);
    navigate(&mut game, [9., 0., 2.]);
    game.run(30);
    assert!(game.at("hero")[0] > -1.);
    game.tell("g3d.reset", &[]);
    game.run(300);
    let hero = game.at("hero");
    near(hero[0], -2., 0.05);
    near(hero[2], -2., 0.05);
    assert_eq!(game.state("arrived").text(), "");
}

#[test]
fn a_walk_to_a_point_off_the_mesh_stops_the_walk_before_it() {
    let bytes = compile(LEVEL);
    let mut game = Game::open(&bytes, Trust::User);
    game.run(60);
    navigate(&mut game, [9., 0., 2.]);
    game.run(30);
    navigate(&mut game, [0., 0., 12.]);
    game.run(30);
    let stopped = game.at("hero");
    game.run(60);
    let hero = game.at("hero");
    near(hero[0], stopped[0], 0.05);
    near(hero[2], stopped[2], 0.05);
}

#[test]
fn the_walkable_height_follows_a_mesh_that_changes_its_shape() {
    let bytes = compile(
        r#"
import g3d
state tall = true
Scene3D(gravity: [0, -9.81, 0]) {
    if tall { Mesh(.box).size([6, 2, 6]).navmesh() } else { Mesh(.plane).size([6, 2, 6]).navmesh() }
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::User);
    let height = |game: &Game<'_>| game.ask("g3d.navNearest", &numbers(&[0., 3., 0.])).point()[1];
    near(height(&game), 1., 0.01);
    game.set("tall", Input::Bool(false));
    near(height(&game), 0., 0.01);
}

#[test]
fn a_walkable_mesh_follows_its_flag_its_place_and_its_presence() {
    let bytes = compile(
        r#"
import g3d
state active = false
state visible = true
state x = 0
Scene3D(shadows: false) {
    if visible { Mesh(.box).size([2, 1, 2]).position([x, -0.5, 0]).navmesh(active) }
    Mesh(.sphere).position([8, 1, 0])
}.frame(width: 320, height: 240)
"#,
    );
    let mut game = Game::open(&bytes, Trust::App);
    let nearest = |game: &Game<'_>, x: f64| game.ask("g3d.navNearest", &numbers(&[x, 2., 0.]));
    assert_eq!(nearest(&game, 0.), Nil);
    for (name, value, x, is_walkable) in [
        ("active", Input::Bool(true), 0., true),
        ("x", Input::Int(10), 10., true),
        ("active", Input::Bool(false), 10., false),
        ("active", Input::Bool(true), 10., true),
        ("visible", Input::Bool(false), 10., false),
    ] {
        game.set(name, value);
        let found = nearest(&game, x);
        if is_walkable {
            assert_eq!(found.point(), [x, 0., 0.], "{name} {value:?}");
        } else {
            assert_eq!(found, Nil, "{name} {value:?}");
        }
    }
}

#[test]
fn a_node_that_moves_by_itself_wraps_and_is_hit_by_its_tag() {
    let bytes = compile(
        r#"
import g3d
state x = 0
state on = true
state found = []
on look() { found = [g3d.hit("hero", "car"), g3d.pick(200, 150, true)] }
Scene3D(camera: .perspective(fov: 50, position: [3, 10, 0.01], target: [3, 0, 0])) {
    Mesh(.box).position([x, 0.5, 0]).id("hero")
    Mesh(.box).position([0, 0.5, 0]).move([2, 0, 0], wrap: [-5, 5]).tag("car").id("car")
    if on { Mesh(.sphere).position([0, 0.5, -3]).id("ball") }
}.frame(height: 300)
"#,
    );
    let mut game = Game::open(&bytes, Trust::App);
    let hit = |game: &Game<'_>| game.ask("g3d.hit", &[Input::Text("hero"), Input::Text("car")]);
    let place = |game: &Game<'_>, id: &str| game.ask("g3d.position", &[Input::Text(id)]);
    let car = Found::Text("car".into());
    assert_eq!(hit(&game), car);
    game.set("x", Input::Int(3));
    near(place(&game, "hero").point()[0], 3., 1e-4);
    assert_eq!(hit(&game), Nil);
    for (frames, x, met) in [(180, 3., &car), (240, -3., &Nil)] {
        for _ in 0..frames {
            game.tick(1. / 120.);
        }
        near(place(&game, "car").point()[0], x, 1e-3);
        assert_eq!(&hit(&game), met);
    }
    assert_ne!(place(&game, "ball"), Nil);
    game.set("on", Input::Bool(false));
    assert_eq!(place(&game, "ball"), Nil);
    let middle = [Input::Int(200), Input::Int(150), Input::Bool(true)];
    let top = game.ask("g3d.pick", &middle);
    assert_eq!(top.field("id").text(), "hero");
    near(top.field("y").number(), 1., 1e-4);
}

#[test]
fn the_time_of_a_scene_is_told_in_tenths_of_a_millisecond() {
    let bytes = compile(
        r##"
import g3d
state t = -1.0
on tick(dt) { t = g3d.time() }
Scene3D(background: "#000000") { Mesh(.box) }.frame(width: 100, height: 100)
"##,
    );
    let mut game = Game::sized(&bytes, Trust::App, 100., 100.);
    game.run(7);
    assert_eq!(game.state("t"), Found::Number(0.1167));
}

#[test]
fn the_vector_module_answers_on_a_scene_page() {
    let bytes = compile(
        r#"
import g3d
import v from "loom:vec3"
state a = v.len(v.cross([1, 0, 0], [0, 1, 0]))
state b = v.qrotate(v.qaxis([0, 1, 0], 1.5707963267948966), [1, 0, 0])[2]
state c = v.curve([[0, 0], [1, 10], [2, 0]], 1.5)
state d = v.slerp([0, 0, 0, 1], v.qaxis([0, 1, 0], 1), 0.5)[1]
state e = v.asin(0.5)
Scene3D(tickHz: 60) { Mesh(.box) }.frame(height: 100)
"#,
    );
    let game = Game::open(&bytes, Trust::User);
    for (name, expected, accuracy) in [
        ("a", 1., 1e-9),
        ("b", -1., 1e-6),
        ("c", 5., 1e-9),
        ("d", 0.25_f64.sin(), 1e-6),
        ("e", std::f64::consts::FRAC_PI_6, 1e-9),
    ] {
        near(game.state(name).number(), expected, accuracy);
    }
}

#[test]
fn a_box_follows_linear_legs_at_a_constant_speed() {
    for late in [0., 0.0625, 0.125] {
        let bytes = compile(
            r#"
state leg = 0
state legStart = 0.0
state clock = 0.0
state late = 0.0
on tick(dt) {
    clock += dt
    if clock - legStart >= 0.5 + late {
        legStart += 0.5
        leg += 1
    }
}
Scene3D(camera: .ortho(size: 8)) { Mesh(.box).position([leg, 0, 0]).animation(duration: 0.5, curve: "linear").id("a") }.frame(height: 200)
"#,
        );
        let mut game = Game::sized(&bytes, Trust::App, 300., 200.);
        game.set("late", Input::Double(late));
        let x = |game: &Game<'_>| game.ask("g3d.position", &[Input::Text("a")]).point()[0];
        let mut last = x(&game);
        let mut steps = Vec::new();
        for frame in 0..96 {
            game.tick(1. / 16.);
            let now = x(&game);
            if frame > 12 {
                steps.push(now - last);
            }
            last = now;
        }
        assert!(steps.len() > 60);
        for step in steps {
            near(step, 0.125, 1e-4);
        }
    }
}

#[test]
fn a_tick_budget_freezes_runaway_logic_and_physics_keeps_running() {
    let bytes = compile(
        r#"
import g3d
state n = 0
state diag = ""
on fixedTick(dt) { n += sum(map(range(2000), i => sin(i))) * 0 + 1 }
on budget3d(message) { diag = message }
Scene3D(tickHz: 60, tickBudget: 0.00001) {
    Mesh(.plane).size([10, 1, 10]).body3d(.static)
    Mesh(.box).position([0, 2, 0]).body3d(.custom).id("b")
}.frame(height: 200)
"#,
    );
    let mut game = Game::open(&bytes, Trust::Untrusted);
    game.scenes.draw_seconds = None;
    game.run(90);
    let frozen = game.state("n").number();
    assert!(frozen <= 40., "{frozen}");
    assert_eq!(game.ask("g3d.tickBudget", &[]).field("frozen"), &Flag(true));
    assert!(game.state("diag").text().contains("budget"));
    game.run(30);
    assert_eq!(game.state("n").number(), frozen);
    assert!(game.at("b")[1] < 1.);
}

#[test]
fn a_scene_ticks_as_often_as_it_asks_and_its_trust_allows() {
    for (options, trust, ticks) in [
        ("", Trust::App, 120),
        (", tickFps: 10", Trust::App, 20),
        (", tickFps: 1000", Trust::App, 120),
        (", tickFps: -3", Trust::App, 120),
        ("", Trust::Untrusted, 60),
        (", tickFps: 60", Trust::Untrusted, 60),
        (", tickFps: 10", Trust::Untrusted, 20),
        (", ticks: false", Trust::App, 0),
    ] {
        let bytes = compile(&format!(
            "state ticks = 0\non tick(dt) {{ ticks += 1 }}\nScene3D(camera: .ortho(size: 4){options}) {{ Mesh(.box).spin([0, 90, 0]) }}.frame(height: 100)"
        ));
        let mut game = Game::open(&bytes, trust);
        game.run(120);
        assert_eq!(game.state("ticks"), Whole(ticks), "{options} {trust:?}");
    }
}

#[test]
fn a_tick_that_changes_nothing_leaves_the_page_alone() {
    let bytes = compile(
        r#"
state left = 2
on tick(dt) { if left > 0 { left -= 1 } }
Scene3D(camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0])) {
    Mesh(.box).position([left, 0, 0]).id("box")
}.frame(width: 40, height: 40)
"#,
    );
    let mut game = Game::open(&bytes, Trust::App);
    let mut updates = 0;
    let evaluated = [0; 5].map(|_| {
        let revision = game.session().revision();
        let before = game.session().evaluations();
        game.tick(1. / 60.);
        updates += usize::from(!game.session().elements_unchanged_since(revision));
        game.session().evaluations() - before
    });
    assert_eq!(evaluated, [3, 3, 1, 1, 1]);
    assert_eq!(updates, 2);
    assert_eq!(
        game.ask("g3d.position", &[Input::Text("box")]).point(),
        [0.; 3]
    );
}

#[test]
fn a_quiet_time_is_not_told_to_the_first_tick_after_it() {
    for (style, surface) in [
        ("", ".spin([0, 90, 0])"),
        (
            "linear: true, ",
            r##".material(.gloss("#ffffff", texture: ["asset": "half", "slide": ["by": [1, 0]]]))"##,
        ),
    ] {
        let bytes = compile(&format!(
            r#"
state busy = true
state elapsed = 0.0
state ticks = 0
on tick(dt) {{ elapsed += dt; ticks += 1 }}
Scene3D(camera: .ortho(size: 4), {style}ticks: busy) {{ Mesh(.box){surface} }}.frame(height: 100)
"#,
        ));
        let mut game = Game::open(&bytes, Trust::App);
        for (busy, ticks, elapsed) in [(true, 6, 0.3), (false, 6, 0.3), (true, 12, 0.6)] {
            game.set("busy", Input::Bool(busy));
            for _ in 0..6 {
                game.tick(0.05);
            }
            assert_eq!(game.state("ticks"), Whole(ticks), "{busy}");
            near(game.state("elapsed").number(), elapsed, 1e-3);
            assert!(game.moving());
        }
    }
}

#[test]
fn a_ray_uses_the_same_bits_for_layer_names_lists_and_numbers() {
    let bytes = compile(
        r#"
import g3d
Scene3D(layers: ["player", "enemy"]) {
    Mesh(.box).position([0, 0, 0]).body3d(.static, layer: "player").id("hero")
    Mesh(.box).position([2, 0, 0]).body3d(.static, layer: "enemy").id("guard")
    Mesh(.box).position([4, 0, 0]).body3d(.static, category: 4).id("gold")
}.frame(height: 300)
"#,
    );
    let game = Game::open(&bytes, Trust::App);
    let hits = |layers: Input<'_>| {
        [0., 2., 4.].map(|x| {
            let mut args = numbers(&[x, 2., 0., x, -2., 0.]);
            args.push(layers);
            game.ask("g3d.raycast", &args) != Nil
        })
    };
    assert_eq!(hits(Input::Int(5)), [true, false, true]);
    assert_eq!(hits(Input::Double(-10.)), [false; 3]);
    assert_eq!(hits(Input::Double(f64::NAN)), [true; 3]);
    assert_eq!(hits(Input::Text("enemy")), [false, true, false]);
    let some = [Input::Text("player"), Input::Text("coin")];
    assert_eq!(hits(Input::List(&some)), [true, false, true]);
    assert_eq!(hits(Input::Text("coin")), [false, false, true]);
}
