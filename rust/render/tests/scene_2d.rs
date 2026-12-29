#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
    session::{Event, Input},
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        panic!()
    }
    fn image(&mut self, _: &str) -> Size {
        panic!()
    }
}

fn compile(source: &str) -> Vec<u8> {
    loom_compiler::compile(
        source,
        &Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .unwrap()
    .document
    .encoded()
    .unwrap()
}

#[test]
fn tile_edits_invalidate_paths_in_the_map_shown_by_the_page() {
    let source = r##"
import p2d
pixels atlas(palette: ["x": "#0077ee"], size: [1, 1], data: "x")
tilemap corridor(tileset: "atlas", tile: 1, legend: ["#": 0], collision: ["#": .solid], markers: ["@": "spawn"], data: "@..")
state route = []
state spawned = 0
state cameraWidth = 0
on read() {
    route = p2d.path(4, 4, 20, 4)
    spawned = count(p2d.objects("spawn"))
    cameraWidth = p2d.camera().w
}
on paint(gid) { p2d.setTile(12, 4, gid) }
Physics(bounds: false, camera: .fixed(at: [12, 4])) {
    Tilemap("corridor", scale: 8)
}.frame(width: 24, height: 8)
"##;
    let bytes = compile(source);
    let mut surface = Surface {
        viewport: Size {
            width: 24.,
            height: 8.,
        },
        ..Default::default()
    };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    for gid in [0, 1, 0] {
        surface.now += 1. / 60.;
        page.step(
            &[Event::Handler("paint", &[Input::Int(gid)])],
            &[],
            surface,
            &mut Host,
        )
        .unwrap();
        let s = page
            .step(&[Event::Handler("read", &[])], &[], surface, &mut Host)
            .unwrap();
        let values = s.session.values();
        let slots = s.session.state();
        assert_eq!(values.integer(slots[1]), Some(1));
        assert_eq!(values.double(slots[2]), Some(24.));
        if gid == 1 {
            assert_eq!(slots[0], loom_runtime::model::Value::Null);
        } else {
            let loom_runtime::model::Value::List(route) = slots[0] else {
                panic!()
            };
            let points = values.list(route).unwrap();
            assert_eq!(points.len(), 2);
            for (&point, x) in points.iter().zip([4., 20.]) {
                let loom_runtime::model::Value::List(pair) = point else {
                    panic!()
                };
                let coords = values.list(pair).unwrap();
                assert_eq!(coords.len(), 2);
                assert_eq!(values.double(coords[0]), Some(x));
                assert_eq!(values.double(coords[1]), Some(4.));
            }
        }
    }
}

#[test]
fn unrelated_frames_do_not_step_a_sleeping_scene_and_an_impulse_wakes_it() {
    let bytes = compile(
        r#"
import p2d
state sleeps = 0
on settle() { sleeps += 1 }
on launch() { p2d.push("ball", 0, -200) }
Physics(gravity: [0, 900]) {
    Rect().frame(width: 10, height: 10).body(.dynamic).id("ball")
}.frame(width: 192, height: 160)
"#,
    );
    let mut surface = Surface {
        viewport: Size {
            width: 192.,
            height: 160.,
        },
        ..Default::default()
    };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut at_rest = None;
    for i in 1..=300 {
        surface.now = i as f64 / 60.;
        let reply = page.step(&[], &[], surface, &mut Host).unwrap();
        let (_, _, steps, updates, _, running) =
            reply.display.drawing().unwrap().physics_stats().unwrap();
        if !reply.moves_on {
            assert!(!running);
            assert_eq!(
                reply.session.values().integer(reply.session.state()[0]),
                Some(1)
            );
            assert_eq!(*at_rest.get_or_insert((steps, updates)), (steps, updates));
        }
    }
    let (steps, _) = at_rest.unwrap();
    surface.now += 1. / 60.;
    page.step(&[Event::Handler("launch", &[])], &[], surface, &mut Host)
        .unwrap();
    surface.now += 1. / 60.;
    let reply = page.step(&[], &[], surface, &mut Host).unwrap();
    let (_, _, next, _, _, running) = reply.display.drawing().unwrap().physics_stats().unwrap();
    assert!(running && reply.moves_on);
    assert!((1..=4).contains(&(next - steps)));
}

fn surface(width: f64, height: f64) -> Surface {
    Surface {
        viewport: Size { width, height },
        ..Default::default()
    }
}

#[test]
fn page_chunks_show_normal_and_flipped_tiles_and_clip_the_edge() {
    let mut gids = [0_u32; 34];
    gids[0] = 1;
    gids[33] = 1 | (1 << 30);
    let bytes = compile(&format!(
        r##"
import p2d
pixels bands(palette: ["r": "#ff0000", "b": "#0000ff"], size: [4, 4], data: "rrrr rrrr bbbb bbbb")
tilemap board(tiled: """
{{"width":17,"height":2,"tilewidth":4,"tileheight":4,"orientation":"orthogonal",
 "tilesets":[{{"firstgid":1,"image":"bands","imagewidth":4,"imageheight":4,"tilewidth":4,"tileheight":4,"columns":1,"tilecount":1}}],
 "layers":[{{"type":"tilelayer","name":"ground","width":17,"height":2,"data":{gids:?}}}]}}
""")
Physics(bounds: false) {{ Tilemap("board", collide: false) }}.frame(width: 68, height: 8)
"##
    ));
    let s = surface(72., 8.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.game_picture_stats(), (2, 2, false));
    let drawing = loom_render::scene_drawing::SceneDrawing::new(
        scene,
        loom_render::Frame {
            x: 0.,
            y: 0.,
            width: 72.,
            height: 8.,
        },
        &(),
        reply.display,
    )
    .unwrap();
    let picture = loom_render::software::paint(
        loom_render::list::Surface {
            width: 72.,
            height: 8.,
            scale: 1.,
            effects: true,
        },
        drawing.list(),
        &drawing.content,
    )
    .unwrap();
    let pixel = |x: usize, y: usize| {
        let i = (y * 72 + x) * 4;
        &picture.bgra()[i..i + 4]
    };
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    assert_eq!(pixel(1, 0), red);
    assert_eq!(pixel(1, 3), blue);
    assert_eq!(pixel(65, 4), blue);
    assert_eq!(pixel(65, 7), red);
    assert_eq!(pixel(68, 7), [0; 4]);
}

fn board(width: usize, height: usize, options: &str, content: &str) -> Vec<u8> {
    let mut rows = vec!["#".repeat(80); 60];
    if width == 100 {
        for row in &mut rows[..48] {
            *row = ".".repeat(80);
        }
        for row in &mut rows[48..] {
            row.replace_range(..64, &".".repeat(64));
        }
    }
    let rows = rows.join("\n");
    compile(&format!(
        r##"
import p2d
pixels tiles(palette: ["r": "#ff0000"], size: [8,8], data: "rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr")
tilemap board(tileset: "tiles", tile: 8, legend: ["#": 0], data: """
{rows}
""")
Physics({options}) {{ Tilemap("board") {content} }}.frame(width: {width}, height: {height})
"##
    ))
}

#[test]
fn still_pages_finish_all_twenty_visible_chunks_without_physics_steps() {
    for options in ["paused: true, bounds: false", "bounds: false"] {
        let bytes = board(640, 480, options, "");
        let mut s = surface(640., 480.);
        s.renders_frames = true;
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        let mut drawn = 0;
        for i in 0..=3 {
            s.now = i as f64 / 60.;
            if i != 0 {
                page.step(&[], &[], s, &mut Host).unwrap();
            }
            let reply = page.snapshot().unwrap();
            let scene = reply.display.drawing().unwrap();
            let (count, next, pending) = scene.game_picture_stats();
            assert_eq!(count, 20);
            assert!(next - drawn <= 6, "frame {i} drew {next} after {drawn}");
            assert_eq!(pending, next < 20);
            assert_eq!(scene.physics_stats().unwrap().2, 0);
            if i == 3 {
                assert_eq!(next, 20);
                assert_eq!(scene.pixels.len(), 20);
                assert!(!reply.moves_on);
                assert!(scene.next_wake().is_none());
            }
            drawn = next;
        }
    }
}

#[test]
fn a_paused_camera_can_see_the_last_chunk() {
    let bytes = board(
        100,
        100,
        "paused: true, bounds: false, camera: .fixed(at: [600, 440])",
        "",
    );
    let s = surface(100., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.physics_stats().unwrap().2, 0);
    assert!(!scene.pixels.is_empty());
    assert!(
        scene
            .pixels
            .iter()
            .any(|p| p.bgra.chunks_exact(4).any(|c| c == [0, 0, 255, 255]))
    );
}

#[test]
fn an_untrusted_camera_does_not_keep_a_new_raster_for_each_step() {
    let rows = (0..64)
        .map(|i| {
            if i % 7 == 0 {
                "#".repeat(256)
            } else {
                ".".repeat(256)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = compile(&format!(
        r##"
import p2d
pixels t(palette: ["a": "#ff0000"], size: [8, 8], data: "aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa")
tilemap big(tileset: "t", tile: 8, legend: ["#": 0], collision: ["#": .solid], data: """
{rows}
""")
on place(x) {{ p2d.place("hero", x, 60) }}
Physics(bounds: false, camera: .follow("hero", smoothing: 0)) {{
    Tilemap("big")
    Rectangle().frame(width: 8, height: 8).offset(x: 4, y: 20).body(.kinematic).id("hero")
}}.frame(width: 200, height: 100)
"##
    ));
    let mut s = surface(320., 160.);
    let mut page = Page::open_bytes(&bytes, Trust::Untrusted, &[], &[], s, &mut Host).unwrap();
    for k in 0..400 {
        s.now += 1. / 60.;
        let reply = page
            .step(
                &[Event::Handler("place", &[Input::Int(5 * k)])],
                &[],
                s,
                &mut Host,
            )
            .unwrap();
        let (count, _, _) = reply.display.drawing().unwrap().game_picture_stats();
        assert!((1..=48).contains(&count), "frame {k} kept {count} pictures");
    }
}
