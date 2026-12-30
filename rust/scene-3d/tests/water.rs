#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

fn compile(source: &str) -> Vec<u8> {
    let libs = Libraries::standard();
    let opts = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &opts).unwrap().document.encoded().unwrap()
}

#[test]
fn water_reflects_the_lamp_and_keeps_the_clock_while_it_is_shown() {
    let document = compile(
        r##"state shown = true
        Scene3D(camera: .perspective(fov: 40, position: [0, 4, 8], target: [0, 0, 0]), background: "#0000ff", shadows: false) {
            Light(.ambient, intensity: 0.3)
            Light(.point, color: "#ff4000", intensity: 3, range: 6).position([0, 1.2, -3])
            Mesh(.plane).size([20, 1, 20]).material(.water("#0c2030", alphabet: "◇", weight: "heavy")).visible(shown)
        }.frame(width: 100, height: 100)"##,
    );
    let mut session =
        Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    scene.driver.glyph_mask = Some(|_, [width, height], _| Some(vec![255; width * height]));
    let mut renderer = loom_raster_3d::Renderer::default();
    let mut draw = |session: &Session<'_>, dt| {
        let frame = scene.frame_session(session, 1, root, dt, [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
        let clocks = [frame.lively, frame.reads_time];
        let letters = &frame.picture.detail.letters;
        let ready = [b'-', b'=', 128].map(|code| letters.get(512 + usize::from(code)).is_some_and(Option::is_some));
        (renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec(), clocks, ready)
    };
    let (first, clocks, ready) = draw(&session, 0.);
    assert_eq!((clocks, ready), ([true; 2], [true; 3]));
    let lit: Vec<_> = (0..10_000).filter(|i| i32::from(first[i * 4]) - i32::from(first[i * 4 + 2]) > 150).collect();
    let rows: std::collections::BTreeSet<_> = lit.iter().map(|i| i / 100).collect();
    assert!(rows.len() > 10, "{rows:?}");
    assert!(lit.iter().all(|i| (i % 100).abs_diff(50) < 8));
    assert_ne!(draw(&session, 0.1).0, first);
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    let (empty, clocks, _) = draw(&session, 0.);
    assert_eq!(empty[(50 * 100 + 50) * 4..][..4], [0, 0, 255, 255]);
    assert_eq!(clocks, [false; 2]);
}

#[test]
fn ripples_and_rain_follow_the_shown_sources() {
    let document = compile(
        r##"state x = 0.0
        state show = true
        state rain = true
        Scene3D(shadows: false) {
            Mesh(.plane).material(.water("#06121c", ripples: ["buoy", "absent"]))
            Mesh(.box).position([x, 0, 0]).visible(show).id("buoy")
            Particles3D(count: 12, rings: 0.5).visible(rain)
            Particles3D(count: 6, rings: 0.25)
        }.frame(width: 64, height: 64)"##,
    );
    let mut session =
        Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut water = |session: &Session<'_>| {
        let frame = scene.frame_session(session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest).unwrap();
        frame.picture.detail.water.clone()
    };
    let near = std::f32::consts::PI / 40.;
    let first = water(&session);
    assert_eq!((first.ripples.as_slice(), first.rain), ([[0., 0.]].as_slice(), 0.5));
    session.step(&[Event::Set(SlotId(2), Input::Bool(false))]).unwrap();
    let still = water(&session);
    assert_eq!(still.rain, 0.25);
    let crest = |water: &loom_raster_3d::Water, x| {
        loom_raster_3d::Water { rain: 0., ..water.clone() }.waves([x, 0.], 0., 0., 0.)
    };
    assert!(crest(&still, near) > 0.8);
    session.step(&[Event::Set(SlotId(0), Input::Double(1.))]).unwrap();
    let moved = water(&session);
    assert!(crest(&moved, near) < 0.1);
    assert!((crest(&moved, near + 1.) - crest(&still, near)).abs() < 0.001);
    session.step(&[Event::Set(SlotId(1), Input::Bool(false))]).unwrap();
    assert!(water(&session).ripples.is_empty());
}

fn pictures(options: &str, sources: &str, changes: &[(u32, Input<'_>)]) -> Vec<Vec<u8>> {
    let document = compile(&format!(
        r##"state shown = true
        state x = 0.0
        Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: false) {{
            Light(.ambient, intensity: 0.3)
            Mesh(.plane).size([4, 1, 4]).material(.water("#80a0ff"{options}))
            {sources}
        }}.frame(width: 100, height: 100)"##
    ));
    let mut session =
        Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    scene.driver.glyph_mask = Some(|letter, [width, height], _| {
        let code = letter.encode_utf8(&mut [0; 4]).as_bytes()[0];
        Some(vec![code.wrapping_mul(37); width * height])
    });
    let mut renderer = loom_raster_3d::Renderer::default();
    let mut draw = |session: &Session<'_>| {
        let frame = scene.frame_session(session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
        renderer.draw(frame.picture, 100, 100).unwrap().pixels.to_vec()
    };
    let mut seen = vec![draw(&session)];
    for &(slot, value) in changes {
        session.step(&[Event::Set(SlotId(slot), value)]).unwrap();
        seen.push(draw(&session));
    }
    seen
}

#[test]
fn ripples_follow_the_source_and_disappear_when_it_hides() {
    let ripples = r#", ripples: ["buoy", "absent"]"#;
    let buoy = r#"Mesh(.box).size(0.01).position([x, 0, 0]).visible(shown).id("buoy")"#;
    let seen = pictures(ripples, buoy, &[(1, Input::Double(1.)), (0, Input::Bool(false))]);
    assert!(seen[0] != pictures("", buoy, &[])[0]);
    assert!(seen[0].iter().zip(&seen[1]).filter(|(a, b)| a != b).count() > 400);
    assert!(seen[1] == pictures(ripples, &buoy.replace("[x,", "[1,"), &[])[0]);
    assert!(seen[2] == pictures("", "", &[])[0]);
}

#[test]
fn rain_falls_only_from_shown_sources() {
    let calm = "Particles3D(count: 6, rings: 0)";
    let rain = format!("Particles3D(count: 12, rings: 1).visible(shown); {calm}");
    let seen = pictures("", &rain, &[(0, Input::Bool(false))]);
    let dry = &pictures("", calm, &[])[0];
    assert!(seen[0] != *dry);
    assert!(seen[1] == *dry);
}
