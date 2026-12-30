use super::*;
use loom_runtime::{model::SlotId, session::{Event, Input}};

fn rainy(clouds: &str, weather: &str, time: f64) -> Picture {
    Stage::new(&format!(r##"
 import weather from "loom:weather"
 Scene3D(camera: .perspective(fov: 45, position: [0, 3, 8], target: [0, 1, 0]), background: "#000000", shadows: false{clouds}) {{
 Light(.ambient, intensity: 0.6)
 Light(.directional, intensity: 0.8, direction: [-0.3, -1, -0.4])
 Mesh(.plane).size([60, 1, 60]).color("#303030")
 {weather}
 }}.frame(width: 240, height: 180)"##)).at_time(time)
}

#[test]
fn cloud_drift_reaches_the_shader_and_moves_shade_on_the_ground() {
    let clouds = r#", cloudShadows: ["coverage": 0.5, "scale": 4, "darkness": 0.9, "softness": 0.2, "speed": [3, 0]]"#;
    let clear = rainy("", "", 0.);
    let a = rainy(clouds, "", 0.);
    let b = rainy(clouds, "", 2.);
    assert_eq!(clear.uniform(52), [0.; 4]);
    for (actual, expected) in a.uniform(52).into_iter().zip([0.5, 4., 0.2, 0.9]) {
        assert!((actual - expected).abs() < 1e-5);
    }
    assert_ne!(a.uniform(53), b.uniform(53));
    let ground = |picture: &Picture| {
        picture
            .pixels
            .chunks_exact(4)
            .skip(480 * 180)
            .map(luma)
            .collect::<Vec<_>>()
    };
    let (plain, first, second) = (ground(&clear), ground(&a), ground(&b));
    let n = plain.len();
    let shaded = first
        .iter()
        .zip(plain)
        .filter(|(x, y)| **x < *y - 20)
        .count();
    let moved = first
        .iter()
        .zip(second)
        .filter(|(x, y)| (**x - *y).abs() > 20)
        .count();
    assert!(
        shaded > n / 6 && n - shaded > n / 6 && moved > n / 10,
        "{shaded} shaded, {moved} moved out of {n}"
    );
}

#[test]
fn rain_repeats_at_the_same_time_and_moves_above_and_below_the_horizon() {
    let rain = |time| rainy("", "weather.Rain(intensity: 0.6)", time);
    let dry = rainy("", "", 1.3);
    let wet = rain(1.3);
    let again = rain(1.3);
    let later = rain(1.45);
    assert!(wet.lively);
    assert!(wet.pixels == again.pixels && wet.pixels != later.pixels);
    assert!(wet.draw.bytes() == again.draw.bytes());
    assert!(&wet.draw.bytes()[1024..] != &later.draw.bytes()[1024..]);
    let mut changes = [0; 2];
    for (i, (a, b)) in wet
        .pixels
        .chunks_exact(4)
        .zip(dry.pixels.chunks_exact(4))
        .enumerate()
    {
        if luma(a) > luma(b) + 120 {
            changes[usize::from(i >= 480 * 120)] += 1;
        }
    }
    assert!(changes.iter().all(|&count| count > 30), "{changes:?}");
}

#[test]
fn the_ink_floor_raises_strokes_but_leaves_the_fill_dark() {
    let night = |floor| {
        Stage::new(&format!(r##"
 Scene3D(camera: .perspective(fov: 30, position: [2.2, 2.4, 4.2], target: [0, 0.6, 0]), background: "#000000", shadows: false) {{
 Light(.ambient, intensity: 0.03)
 Mesh(.box).size([1.6, 1.2, 1.6]).position([0, 0.6, 0]).material(.glyphs("#e0c090", alphabet: "stone", scale: 3, inkFloor: {floor}))
 }}.frame(width: 240, height: 180)"##)).at_time(0.)
    };
    let dark = night(0.);
    let ink = night(0.6);
    let (mut strokes, mut fill) = (0, 0);
    for (a, b) in dark.pixels.chunks_exact(4).zip(ink.pixels.chunks_exact(4)) {
        assert!(luma(a) <= 240);
        strokes += usize::from(luma(b) > 240);
        fill += usize::from(luma(b) > luma(a) + 30 && luma(b) < 120);
    }
    assert!(
        strokes > 200 && fill < strokes / 4,
        "{strokes} strokes, {fill} fill"
    );
    assert!(dark.draw.bytes() != ink.draw.bytes());
}

fn letters(live: &str, time: f64, sun: &str) -> Picture {
    Stage::new(&format!(r##"
 Scene3D(camera: .perspective(fov: 30, position: [2.2, 2.4, 4.2], target: [0, 0.6, 0]), background: "#000000", shadows: false) {{
 Light(.ambient, intensity: 0.5)
 Light(.directional, intensity: 0.9, direction: {sun})
 Mesh(.box).size([1.6, 1.2, 1.6]).position([0, 0.6, 0]).material(.glyphs("#d0b080", alphabet: "stone", scale: 3, live: {live}))
 }}.frame(width: 240, height: 180)"##)).at_time(time)
}

fn changed(a: &Picture, b: &Picture) -> usize {
    a.pixels
        .chunks_exact(4)
        .zip(b.pixels.chunks_exact(4))
        .filter(|(x, y)| u16::from(x[0].abs_diff(y[0])) + u16::from(x[1].abs_diff(y[1])) > 60)
        .count()
}
const SUN: &str = "[-0.4, -1, -0.6]";

#[test]
fn only_live_strokes_change_between_stationary_frames() {
    let rates = |view: &Picture| {
        let at = view
            .draw
            .commands()
            .iter()
            .find_map(|command| match command {
                Command::Buffer {
                    index: 3,
                    offset,
                    stride: 80,
                    count: 1,
                    ..
                } => Some(*offset + 64),
                _ => None,
            })
            .unwrap();
        view.vector(at)
    };
    assert_eq!(rates(&letters("true", 0., SUN)), [0.15, 1., 1., 1.]);
    assert_eq!(rates(&letters("false", 0., SUN)), [0.; 4]);
    let motion = letters(r#"["rate": 0, "motion": 2, "wind": 0]"#, 0., SUN);
    assert_eq!(rates(&motion), [0., 2., 0., 1.]);
    assert!(!motion.lively);
    let live = r#"["rate": 3, "motion": 0, "wind": 0]"#;
    assert_eq!(
        changed(&letters("false", 0., SUN), &letters("false", 2.5, SUN)),
        0
    );
    let start = letters(live, 0., SUN);
    let later = letters(live, 2.5, SUN);
    assert!(later.lively);
    assert_eq!(later.uniform(22)[0], 2.5);
    let n = changed(&start, &later);
    assert!(n > 200 && n < start.pixels.len() / 12, "{n}");
}

#[test]
fn wind_stays_calm_after_an_hour_and_light_only_letters_wait_for_the_sun() {
    let wind = r#"["rate": 0, "motion": 0, "wind": 3]"#;
    let a = letters(wind, 3600., SUN);
    let b = letters(wind, 3600. + 1. / 60., SUN);
    assert_eq!(a.uniform(22)[0], 3600.);
    assert!(b.uniform(22)[0] > a.uniform(22)[0]);
    let covered = a.pixels.chunks_exact(4).filter(|p| luma(p) > 30).count();
    assert!(changed(&a, &b) < covered / 12);
    let light = r#"["rate": 0, "motion": 0, "wind": 0, "light": 3]"#;
    let steady = letters(light, 5., SUN);
    assert_eq!(changed(&steady, &letters(light, 9., SUN)), 0);
    assert!(changed(&steady, &letters(light, 5., "[-0.9,-0.6,-0.2]")) > 100);
}

#[test]
fn wind_bends_a_nearby_tree_while_a_distant_tree_waits() {
    let mut stage = Stage::new(
        r#"Scene3D(camera: .perspective(position: [0,2,6], target: [0,0,0]), shadows: false) {
 Mesh(.box).size([0.2,1,0.2]).position([0,0.5,-400]).sway().id("far")
 Mesh(.box).size([0.2,1,0.2]).position([1,0.5,0]).sway().id("near")
 }.frame(width: 100,height: 100)"#,
    );
    let trees = |s: &Stage| {
        let snap = s.scene.driver.scene.snapshot();
        [0., 1.].map(|x| {
            (0..4)
                .filter_map(|i| snap.at(i))
                .find(|(_, p)| p.world[3][0] == x && p.world[3][1] == 0.5)
                .unwrap()
                .1
                .world
        })
    };
    stage.render(0., [80; 2]);
    let [distant, close] = trees(&stage);
    let mut moved = false;
    for _ in 0..30 {
        stage.render(1. / 60., [80; 2]);
        let [far, near] = trees(&stage);
        assert_eq!(far, distant);
        moved |= close != near;
    }
    assert!(moved);
}

#[test]
fn the_grass_uniform_preserves_each_pushers_position_and_radius() {
    let mut stage = Stage::new(
        r#"Scene3D(shadows: false) {
 GlyphGrass(area: [6,6], density: 4)
 }.frame(width: 100,height: 100)"#,
    );
    let frame = stage
        .scene
        .frame_session(
            &stage.session,
            1,
            stage.root,
            0.,
            [40.; 2],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    let mut scene = frame.picture.clone();
    assert!(!scene.detail.grass.is_empty());
    scene.detail.pushers = vec![[1., -0.8, 1.3], [2., 1., 0.4]];
    let draw = stage
        .frames
        .draw(
            &scene,
            &Shot {
                size: [80; 2],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        &draw.bytes()[44 * 16..46 * 16],
        &[1f32, 0., -0.8, 1.3, 2., 0., 1., 0.4]
            .map(f32::to_le_bytes)
            .concat()
    );
}

#[test]
fn the_nodes_that_a_page_names_push_its_grass_aside_until_they_hide() {
    let mut stage = Stage::new(
        r#"
state x = 1.0
state shown = true
Scene3D(camera: .perspective(position: [0, 4, 6], target: [0, 0, 0]), shadows: false) {
    GlyphGrass(area: [6, 6], density: 12, height: 0.8, sway: 0, push: ["hero", "nobody", "hero"], pushRadius: 1.5)
    GlyphGrass(area: [2, 2], density: 0, push: ["cart", "hero"])
    Mesh(.box).size(0.01).position([x, 0, 0.5]).visible(shown).id("hero")
    Mesh(.box).size(0.01).position([-2, 0, 0]).id("cart")
}.frame(width: 100, height: 100)"#,
    );
    let pushers = |stage: &mut Stage| {
        let frame = stage.scene.frame_session(&stage.session, 1, stage.root, 0., [80.; 2], &mut NoPhysics, &mut Rest).unwrap();
        frame.picture.detail.pushers.clone()
    };
    let before = stage.render(0., [160; 2]);
    assert_eq!(pushers(&mut stage), [[1., 0.5, 1.5], [-2., 0., 1.]]);
    stage.session.step(&[Event::Set(SlotId(0), Input::Double(-1.))]).unwrap();
    let after = stage.render(0., [160; 2]);
    assert_eq!(pushers(&mut stage), [[-1., 0.5, 1.5], [-2., 0., 1.]]);
    assert!(before.pixels != after.pixels);
    stage.session.step(&[Event::Set(SlotId(1), Input::Bool(false))]).unwrap();
    stage.render(0., [160; 2]);
    assert_eq!(pushers(&mut stage), [[-2., 0., 1.]]);
}

#[test]
fn wet_sheen_brightens_each_gray_without_clipping_it_to_white() {
    for color in ["#8a8a8a", "#c8c8c8", "#404040"] {
        let face = |z| {
            Stage::new(&format!(r##"Scene3D(camera: .perspective(fov: 30, position: [0,4,-4], target: [0,0,0]), background: "#000", shadows: false, wetness: 1) {{
 Light(.ambient, intensity: 0.35)
 Light(.directional, color: "#ffffff", intensity: 1.6, direction: [0,-1,{z}])
 Mesh(.plane).size([6,1,6]).material(.glyphs("{color}", alphabet: "#", scale: 2, fill: 0.4))
 }}.frame(width: 200,height: 150)"##)).render(0.,[400,300])
        };
        let away = face(1);
        let mirror = face(-1);
        assert_eq!(mirror.uniform(51)[3], 1.);
        let mut brighter = 0;
        for (a, b) in away
            .pixels
            .chunks_exact(4)
            .zip(mirror.pixels.chunks_exact(4))
        {
            if luma(a) <= 30 {
                continue;
            }
            brighter += usize::from(luma(b) * 100 > luma(a) * 105);
            assert!(luma(b) * 100 < luma(a) * 136, "{color} {a:?} {b:?}");
            assert!(a[0] >= 230 || b[..3].iter().any(|&v| v <= 250));
        }
        assert!(brighter > 200, "{color} {brighter}");
    }
}
