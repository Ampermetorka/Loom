#![forbid(unsafe_code)]
#[allow(dead_code)]
mod desktop_input;
use desktop_input::{Screen, at};
use loom_render::scene_pictures::{
    ModelLibrary, PanelTexture, ScenePictures,
    metal::{Command, Draw},
};
use loom_runtime::{layout::box_model::Size, page::Surface, session::Input};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust, demo_model};
use std::sync::Arc;

#[path = "scene_delivery/panels.rs"]
mod panels;

fn open(source: &str) -> Screen {
    Screen::open(
        source,
        Surface {
            viewport: Size {
                width: 400.,
                height: 300.,
            },
            ..Default::default()
        },
    )
}

fn ready() -> ScenePictures {
    let mut pictures = ScenePictures::default();
    pictures.pipelines = Some(Arc::new(|_| true));
    pictures
}

fn show(pictures: &mut ScenePictures, screen: &Screen) {
    pictures
        .prepare(&screen.page.snapshot().unwrap(), 1.)
        .unwrap();
}

fn draws(draw: &Draw) -> usize {
    draw.commands()
        .iter()
        .filter(|c| matches!(c, Command::Draw { .. } | Command::Indexed { .. }))
        .count()
}

fn single(pictures: &ScenePictures) -> &Arc<Draw> {
    assert!(pictures.images().is_empty());
    let [list] = pictures.lists() else {
        panic!("{} lists", pictures.lists().len())
    };
    assert!(draws(&list.draw) > 0);
    &list.draw
}

#[test]
fn an_unchanged_box_keeps_its_gpu_list_and_its_color_in_a_capture() {
    let mut screen = open(
        r##"Scene3D(shadows: false) { Mesh(.box).size(2).material(.unlit("#ff8800")) }.frame(width: 96,height: 96)"##,
    );
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let first = single(&pictures).clone();
    screen.frame();
    show(&mut pictures, &screen);
    assert!(Arc::ptr_eq(&first, single(&pictures)));
    pictures
        .prepare_frame(&screen.page.snapshot().unwrap(), 1., true)
        .unwrap();
    let [image] = pictures.images() else { panic!() };
    let center = 4 * (image.width * (image.height / 2) + image.width / 2);
    assert_eq!(&image.pixels[center..center + 4], &[255, 136, 0, 255]);
}

#[test]
fn a_model_survives_movement_and_a_refused_list_falls_back_to_pixels() {
    let mut screen = open(
        r#"state top = 0
 ZStack { Scene3D(camera: .ortho(size: 4,position: [0,1,6],target: [0,1,0]),shadows: false) { Light(.ambient,intensity: 1) Model("star.glb") }.frame(width: 100,height: 100).offset(y: top) }"#,
    );
    let mut pictures = ready();
    let asset = ModelLibrary::default()
        .asset("star.glb", None, Some(&demo_model(false)), Trust::App)
        .unwrap();
    pictures.models.push(("star.glb".into(), asset));
    for y in [0, 0, 30] {
        screen.set("top", Input::Int(y));
        show(&mut pictures, &screen);
        assert_eq!(single(&pictures).size(), [100, 100]);
    }
    let refused = single(&pictures).clone();
    pictures.refuse(&refused);
    screen.frame();
    show(&mut pictures, &screen);
    let [image] = pictures.images() else { panic!() };
    assert!(image.pixels.chunks_exact(4).any(|p| p[3] > 0));
    assert!(pictures.lists().is_empty());
}

#[test]
fn an_emitter_requests_its_image_and_keeps_drawing_over_a_mesh() {
    let mut screen = open(
        r#"Scene3D(shadows: false) {
 Mesh(.box)
 Emitter3D(image: "resource:particles.png", rate: 10, warmUp: 1, life: 3)
 }.frame(width: 96,height: 96)"#,
    );
    let mut pictures = ready();
    let spark = PanelTexture::sprite(2, 2, vec![255; 16]).unwrap();
    let mut names = Vec::new();
    for i in 0..2 {
        screen.frame_at(i as f64 / 60.);
        pictures
            .prepare_with_sprites(
                &screen.page.snapshot().unwrap(),
                1.,
                false,
                |_, _| Ok(None),
                |name| {
                    names.push(name.to_owned());
                    Some(spark.clone())
                },
                |_| Ok(None),
            )
            .unwrap();
        let draw = single(&pictures);
        assert!(
            draw.commands()
                .iter()
                .any(|c| matches!(c,Command::Draw{vertices:6,instances} if *instances>=10))
        );
        assert!(
            draw.commands()
                .iter()
                .any(|c| matches!(c, Command::Indexed { .. }))
        );
    }
    assert!(
        names.iter().any(|name| name == "resource:particles.png"),
        "{names:?}"
    );
}

#[test]
fn only_visible_scene_instances_produce_lists_including_repeated_scenes() {
    for (source, count) in [
        (r#"Text("no scene")"#, 0),
        (FARM, 2),
        (
            "Scene3D(shadows: false) { Mesh(.box) }.frame(width: 64,height: 64)",
            1,
        ),
        (
            "VStack { for i in range(3) key i { Scene3D(shadows: false) { Mesh(.box) }.frame(width: 64,height: 64) } }",
            3,
        ),
    ] {
        let screen = open(source);
        let mut pictures = ready();
        show(&mut pictures, &screen);
        let ids: std::collections::BTreeSet<_> =
            pictures.lists().iter().map(|list| list.instance).collect();
        assert_eq!(ids.len(), count);
        assert_eq!(pictures.lists().len(), count);
    }
}

const FARM: &str = r##"
state showTool = true
on tap3d(id, x, y, z) {}
on hover3d(id, x, y, z) {}
ZStack(alignment: .bottomTrailing) {
 Scene3D(camera: .perspective(fov: 40, position: [0,6,8], target: [0,0,0]), background: "#203040", shadows: false) {
 Light(.ambient, intensity: 1)
 Mesh(.plane).size([20,1,20]).color("#707070").id("ground")
 Mesh(.box).size([2,2,2]).color("#ff0000").id("barn")
 }.frame(width: 400,height: 300)
 if showTool {
 Scene3D(camera: .ortho(size: 2, position: [0,0,5], target: [0,0,0]), shadows: false) {
 Light(.ambient, intensity: 1)
 Mesh(.box).size([1,1,1]).color("#00ff00").id("tool")
 }.frame(width: 120,height: 120)
 }
}.frame(width: 400,height: 300)
"##;

#[test]
fn two_scenes_keep_separate_drawables_and_transparent_corners() {
    let mut screen = open(FARM);
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let [farm, tool] = pictures.lists() else {
        panic!()
    };
    assert_ne!(farm.instance, tool.instance);
    let first = [farm.draw.clone(), tool.draw.clone()];
    assert!(!Arc::ptr_eq(&first[0], &first[1]));
    screen.frame();
    show(&mut pictures, &screen);
    for (old, new) in first.iter().zip(pictures.lists()) {
        assert!(Arc::ptr_eq(old, &new.draw));
    }
    pictures
        .prepare_frame(&screen.page.snapshot().unwrap(), 1., true)
        .unwrap();
    let [farm, tool] = pictures.images() else {
        panic!()
    };
    for (image, background, channel) in [(farm, 255, 0), (tool, 0, 1)] {
        let center = 4 * (image.width * (image.height / 2) + image.width / 2);
        assert_eq!(image.pixels[4 * (4 * image.width + 4) + 3], background);
        assert!(
            image.pixels[center + channel] > image.pixels[center + 1 - channel].saturating_add(40)
        );
    }
}

#[test]
fn removing_the_extra_scene_releases_its_list_without_dropping_the_farm() {
    let mut screen = open(FARM);
    let mut pictures = ready();
    show(&mut pictures, &screen);
    let [farm, tool] = pictures.lists() else {
        panic!()
    };
    let farm = farm.instance;
    let gone = Arc::downgrade(&tool.draw);
    screen.set("showTool", Input::Bool(false));
    show(&mut pictures, &screen);
    assert_eq!(single(&pictures).size(), [400, 300]);
    assert_eq!(pictures.lists()[0].instance, farm);
    assert!(gone.upgrade().is_none());
    screen.set("showTool", Input::Bool(true));
    show(&mut pictures, &screen);
    assert_eq!(pictures.lists().len(), 2);
    assert_eq!(pictures.lists()[1].draw.size(), [120, 120]);
}

#[test]
fn a_size_jump_leaves_the_previous_frame_intact_until_the_new_one_arrives() {
    let mut screen = open(
        "state side = 96\nZStack { Scene3D(shadows: false) { Mesh(.box) }.frame(width: side,height: side) }.frame(width: 400,height: 300)",
    );
    let mut pictures = ready();
    show(&mut pictures, &screen);
    for (before, after) in [(96, 240), (240, 260), (260, 68)] {
        let previous = single(&pictures).clone();
        screen.set("side", Input::Int(after));
        show(&mut pictures, &screen);
        assert_eq!(previous.size(), [before; 2]);
        assert_eq!(single(&pictures).size(), [after as usize; 2]);
    }
}

#[test]
fn hidden_scenes_drop_the_shadow_map_and_all_four_blur_levels() {
    let mut screen = open(
        r#"state shown = true
 state blur = 6
 VStack {
 if shown {
 Scene3D(camera: .perspective(fov: 40,position: [0,3,6],target: [0,0,0]), tiltShift: [0.5,0.12,blur]) {
 Light(.directional, intensity: 1, direction: [0,-1,-0.5])
 Mesh(.box).castShadow(true)
 Mesh(.plane).size([6,1,6])
 }.frame(width: 200,height: 152)
 }
 }"#,
    );
    let mut pictures = ready();
    let refresh = |pictures: &mut ScenePictures, screen: &Screen| {
        pictures
            .prepare(&screen.page.snapshot().unwrap(), 2.)
            .unwrap();
    };
    let levels = |draw: &Draw| {
        draw.commands()
            .iter()
            .filter_map(|command| match command {
                Command::Target {
                    size,
                    samples: 1,
                    is_passing: false,
                    ..
                } if size[0] < 400 => Some(*size),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    refresh(&mut pictures, &screen);
    let draw = single(&pictures);
    assert!(draw.commands().iter().any(|c| matches!(
        c,
        Command::Target {
            size: [1024, 1024],
            ..
        }
    )));
    assert_eq!(levels(draw), [[200, 152], [100, 76], [50, 38], [25, 19]]);
    assert!(matches!(
        draw.commands()[0],
        Command::Surface { is_read: true, .. }
    ));
    let cost = draws(draw);
    let old = Arc::downgrade(draw);
    screen.set("shown", Input::Bool(false));
    refresh(&mut pictures, &screen);
    assert!(pictures.lists().is_empty() && old.upgrade().is_none());
    screen.set("shown", Input::Bool(true));
    refresh(&mut pictures, &screen);
    assert_eq!(levels(single(&pictures)).len(), 4);
    assert!(single(&pictures).commands().iter().any(|c| matches!(
        c,
        Command::Target {
            size: [1024, 1024],
            ..
        }
    )));
    screen.set("blur", Input::Int(0));
    refresh(&mut pictures, &screen);
    let off = single(&pictures);
    assert!(levels(off).is_empty() && draws(off) < cost);
    assert!(matches!(
        off.commands()[0],
        Command::Surface { is_read: false, .. }
    ));
}

#[test]
fn one_model_request_supplies_both_gpu_lists_and_survives_a_capture() {
    use loom_render::scene_files::{Files, deliver};
    let scene = r#"Scene3D(camera: .ortho(size: 4,position: [0,1,6],target: [0,1,0]),shadows: false) { Model("loaded.glb").id("hero") }.frame(width: 200,height: 200)"#;
    let screen = open(&format!("HStack(spacing: 0) {{ {scene} {scene} }}"));
    let snapshot = screen.page.snapshot().unwrap();
    let mut files = Files::<()>::default();
    let mut pictures = ready();
    let mut requests = Vec::new();
    for step in 0..4 {
        let arrived = step >= 2;
        files.prepare(
            std::time::Instant::now(),
            &snapshot,
            &mut pictures,
            true,
            || true,
            |name, is_model, request| {
                assert_eq!((name, is_model), ("loaded.glb", true));
                requests.push(request);
                Some(())
            },
        );
        pictures.prepare(&snapshot, 1.).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(pictures.lists().len(), 2);
        for list in pictures.lists() {
            assert_eq!(draws(&list.draw) > 0, arrived);
        }
        if step == 1 {
            assert!(deliver(&requests[0], 0, 0, &demo_model(false)));
        }
    }
    pictures.prepare_frame(&snapshot, 1., true).unwrap();
    let [left, right] = pictures.images() else {
        panic!()
    };
    assert!(left.pixels.chunks_exact(4).any(|p| p[3] > 0));
    assert!(left.pixels == right.pixels);
}

#[test]
fn a_glossy_model_asks_for_its_textures_and_shows_when_they_arrive() {
    use loom_render::scene_files::{Files, deliver};
    let screen = open(
        r##"Scene3D(camera: .ortho(size: 4,position: [0,1,6],target: [0,1,0]),shadows: false,linear: true) {
            Light(.ambient, color: "#ffffff")
            Model("loaded.glb").material(.gloss("#ffffff", texture: "skin", emissive: ["asset": "shine"]))
        }.frame(width: 200,height: 200)"##,
    );
    let snapshot = screen.page.snapshot().unwrap();
    let (mut files, mut pictures) = (Files::<()>::default(), ready());
    let mut requests = Vec::new();
    for arrived in [false, true] {
        files.prepare(std::time::Instant::now(), &snapshot, &mut pictures, true, || true, |name, is_model, request| {
            requests.push((name.to_owned(), is_model, request));
            Some(())
        });
        let sprites = &files.sprites;
        pictures.prepare_with_sprites(&snapshot, 1., false, |_, _| Ok(None), |name| sprites.get(name).cloned(), |_| Ok(None)).unwrap();
        let asked: Vec<_> = requests.iter().map(|(name, is_model, _)| (name.as_str(), *is_model)).collect();
        assert_eq!(asked, [("loaded.glb", true), ("skin", false), ("shine", false)]);
        assert_eq!(draws(&pictures.lists()[0].draw) > 0, arrived);
        if !arrived {
            for (_, is_model, request) in &requests {
                let side = usize::from(!is_model);
                let bytes = if *is_model { demo_model(false).to_vec() } else { vec![255; 4] };
                assert!(deliver(request, side, side, &bytes));
            }
        }
    }
}

#[test]
fn a_clip_query_uses_the_calling_page_even_after_another_page_opens() {
    use desktop_input::{Host, compiled, square};
    use loom_runtime::{
        model::{Trust as Access, Value},
        page::Page,
    };
    let bytes = compiled(
        r#"
 import g3d
 state count = -1
 on inspect() { count = g3d.clips("hero").count }
 Scene3D(camera: .perspective()) { Model("hero.glb").id("hero") }.frame(width: 100,height: 100)"#,
    );
    let page =
        |access| Page::open_owned(&bytes, access, &[], &[], square(100.), &mut Host).unwrap();
    let mut app = page(Access::App);
    let mut user = page(Access::User);
    let mut first = ready();
    let mut other = ready();
    let asset = ModelLibrary::default()
        .asset("hero.glb", None, Some(&demo_model(false)), Trust::App)
        .unwrap();
    first.models.push(("hero.glb".into(), asset));
    first.prepare(&app.snapshot().unwrap(), 1.).unwrap();
    other.prepare(&user.snapshot().unwrap(), 1.).unwrap();
    let inspect = |page: &mut Page<'_>| {
        let event = loom_runtime::session::Event::Handler("inspect", &[]);
        page.step(&[event], &[], square(100.), &mut Host).unwrap();
        page.session().state()[0]
    };
    assert_eq!(inspect(&mut app), Value::Int(4));
    assert_eq!(inspect(&mut user), Value::Int(0));
    assert!(other.lists().iter().all(|list| draws(&list.draw) == 0));
    drop(other);
    assert_eq!(inspect(&mut app), Value::Int(4));
}

#[test]
fn a_tween_moves_the_drawn_rig_two_metres_per_second_after_warmup() {
    let mut screen = open(
        r#"
 state leg = 0
 Scene3D(camera: .ortho(size: 60,position: [0,0,10],target: [0,0,0]),shadows: false) {
 Model("rig.glb").position([leg,0,0]).rotation([0,90,0]).animation(duration: 0.5,curve: "linear").play("idle").locomotion(walk: "walk",idle: "idle",speeds: [1.2,2.8]).id("hero")
 }.frame(width: 400,height: 300)"#,
    );
    let mut pictures = ready();
    let rig = ModelLibrary::default()
        .asset("rig.glb", None, Some(&demo_model(true)), Trust::App)
        .unwrap();
    pictures.models.push(("rig.glb".into(), rig));
    show(&mut pictures, &screen);
    let mut previous = 0.;
    for frame in 0..160 {
        if frame % 8 == 0 {
            screen.set("leg", Input::Int(frame / 8 + 1));
            show(&mut pictures, &screen);
        }
        screen.frame_at((frame + 1) as f64 / 16.);
        show(&mut pictures, &screen);
        let draw = single(&pictures);
        let at = draw
            .commands()
            .iter()
            .find_map(|command| match command {
                Command::Buffer {
                    index: 1,
                    stride: 80,
                    offset,
                    ..
                } => Some(*offset + 48),
                _ => None,
            })
            .unwrap();
        let x = f32::from_le_bytes(draw.bytes()[at..at + 4].try_into().unwrap());
        if frame > 64 {
            assert!(
                ((x - previous) * 16. - 2.).abs() < 0.002,
                "{frame}: {previous} to {x}"
            );
        }
        previous = x;
    }
}

#[test]
fn repeated_overruns_freeze_terrain_logic_once_and_keep_the_last_picture() {
    use loom_runtime::model::Value;
    let mut screen = open(
        r#"
 import g3d
 state ticks = 0
 state warnings = 0
 on fixedTick(dt) { ticks += 1 }
 on budget3d(message) { warnings += 1 }
 Scene3D(tickHz: 60, tickBudget: 1, shadows: false) {
 Terrain(size: [96,96]).id("ridge")
 }.frame(width: 400,height: 300)"#,
    );
    let mut pictures = ready();
    pictures.draw_seconds = Some(0.010);
    show(&mut pictures, &screen);
    for frame in 1..=60 {
        screen.frame_at(frame as f64 / 60.);
        show(&mut pictures, &screen);
    }
    assert_eq!(screen.value("ticks"), Value::Int(38));
    let last = single(&pictures).clone();
    for frame in 61..=90 {
        screen.frame_at(frame as f64 / 60.);
        show(&mut pictures, &screen);
        assert_eq!(screen.value("warnings"), Value::Int(1));
        assert_eq!(screen.value("ticks"), Value::Int(38));
        assert!(Arc::ptr_eq(&last, single(&pictures)));
    }
}

#[test]
fn files_leave_ten_seconds_after_the_last_scene_and_a_scene_that_comes_back_starts_the_time_anew() {
    use loom_render::scene_files::{Files, deliver};
    use std::time::{Duration, Instant};
    let mut screen = open(
        r#"state shown = true
        VStack { if shown { Scene3D(camera: .ortho(size: 4,position: [0,1,6],target: [0,1,0]),shadows: false) { Model("loaded.glb") Emitter3D(image: "spark", rate: 2) }.frame(width: 200,height: 200) } }"#,
    );
    let (mut files, mut pictures, start) = (Files::<()>::default(), ready(), Instant::now());
    let mut show = |screen: &mut Screen, shown: bool, seconds: f64| {
        screen.set("shown", Input::Bool(shown));
        screen.frame();
        let snapshot = screen.page.snapshot().unwrap();
        let mut asked = 0;
        let kept = files.prepare(start + Duration::from_secs_f64(seconds), &snapshot, &mut pictures, true, || true, |_, is_model, request| {
            asked += 1;
            let bytes = if is_model { demo_model(false).to_vec() } else { vec![255; 4] };
            let side = usize::from(!is_model);
            assert!(deliver(&request, side, side, &bytes));
            Some(())
        });
        pictures.prepare(&snapshot, 1.).unwrap();
        let models: Vec<_> = pictures.models.iter().map(|(_, model)| Arc::downgrade(model)).collect();
        (asked, kept.map(|kept| kept.as_secs()), models, files.sprites.len(), files.is_due(start + Duration::from_secs_f64(seconds + 10.)))
    };
    let (asked, kept, models, sprites, due) = show(&mut screen, true, 0.);
    assert_eq!((asked, kept, models.len(), sprites, due), (2, None, 1, 1, false));
    let parts = |(asked, kept, models, sprites, due): (usize, Option<u64>, Vec<_>, usize, bool)| (asked, kept, models.len(), sprites, due);
    assert_eq!(parts(show(&mut screen, false, 1.)), (0, Some(10), 1, 1, true));
    assert_eq!(parts(show(&mut screen, false, 5.)), (0, None, 1, 1, true));
    assert_eq!(parts(show(&mut screen, true, 9.)), (0, None, 1, 1, false));
    assert_eq!(parts(show(&mut screen, false, 10.)), (0, Some(10), 1, 1, true));
    assert_eq!(parts(show(&mut screen, false, 19.)), (0, None, 1, 1, true));
    assert!(models[0].upgrade().is_some());
    assert_eq!(parts(show(&mut screen, false, 20.)), (0, None, 0, 0, false));
    assert!(models[0].upgrade().is_none());
    assert_eq!(parts(show(&mut screen, true, 30.)), (2, None, 1, 1, false));
}
