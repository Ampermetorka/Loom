#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
};

struct Scene {
    width: f64,
    height: f64,
    rects: Vec<[f64; 4]>,
    discs: Vec<[f64; 3]>,
}

fn noise(seed: i64) -> f64 {
    let mut z = (seed as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

fn compile_runner() -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(
        "state out = nil\non run(arg) { out = placeDisc(arg) }\nText(\"\")",
        &options,
    )
    .unwrap()
    .document
    .encoded()
    .unwrap()
}

fn place(bytes: &[u8], spec: Input<'_>) -> Option<Vec<f64>> {
    let mut session = Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let doc = session.document();
    let handler = doc
        .handlers
        .iter()
        .find(|h| doc.constants.string(h.name) == Some("run"))
        .unwrap();
    session
        .step(&[Event::ActionFor(handler.action, &[spec], "")])
        .unwrap();
    let out = session.state()[0];
    match out {
        Value::Null => None,
        Value::List(range) => {
            let values = session.values();
            let items = values.list(range).unwrap();
            Some(items.iter().map(|&v| values.double(v).unwrap()).collect())
        }
        other => panic!("unexpected placeDisc output: {other:?}"),
    }
}

fn grid(scene: &Scene, margin: f64, step: f64) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    let mut y = margin;
    while y <= scene.height - margin {
        let mut x = margin;
        while x <= scene.width - margin {
            points.push((x, y));
            x += step;
        }
        y += step;
    }
    points
}

fn rect_room(scene: &Scene, x: f64, y: f64) -> f64 {
    scene.rects.iter().fold(f64::MAX, |room, r| {
        let dx = x.max(r[0]).min(r[0] + r[2]) - x;
        let dy = y.max(r[1]).min(r[1] + r[3]) - y;
        room.min(dx.hypot(dy))
    })
}

fn reference_nearest(
    scene: &Scene,
    step: f64,
    to: (f64, f64),
    reach: Option<f64>,
    inset: f64,
    clearance: f64,
) -> Option<Vec<f64>> {
    let min_x = inset;
    let max_x = scene.width - inset;
    let min_y = inset;
    let max_y = scene.height - inset;
    let mut best: Option<(f64, f64)> = None;
    let mut distance = f64::MAX;
    for p in grid(scene, inset, step) {
        if !(p.0 >= min_x && p.0 < max_x && p.1 >= min_y && p.1 < max_y) {
            continue;
        }
        if scene.rects.iter().any(|r| {
            let dx = p.0.max(r[0]).min(r[0] + r[2]) - p.0;
            let dy = p.1.max(r[1]).min(r[1] + r[3]) - p.1;
            dx.hypot(dy) < clearance
        }) {
            continue;
        }
        if scene.discs.iter().any(|d| (d[0] - p.0).hypot(d[1] - p.1) < d[2]) {
            continue;
        }
        let d = (p.0 - to.0).hypot(p.1 - to.1);
        if let Some(limit) = reach
            && d > limit
        {
            continue;
        }
        if d < distance {
            best = Some(p);
            distance = d;
        }
    }
    best.map(|(x, y)| vec![x, y])
}

fn reference_best(
    scene: &Scene,
    step: f64,
    margin: f64,
    limit: f64,
    minimum: f64,
    room: [f64; 3],
    seed: i64,
    aim: (f64, f64),
) -> Option<Vec<f64>> {
    let mut best = -f64::MAX;
    let mut result = None;
    for (index, (x, y)) in grid(scene, margin, step).into_iter().enumerate() {
        let edge_room = x.min(scene.width - x).min(y.min(scene.height - y));
        let obstacle_room = rect_room(scene, x, y);
        let mut sc = limit.min(edge_room / room[0]).min(obstacle_room / room[1]);
        for d in &scene.discs {
            sc = sc.min((d[0] - x).hypot(d[1] - y) / room[2] - d[2]);
        }
        sc *= 0.9 + 0.1 * ((edge_room - room[0] * sc) / 14.0).max(0.0).min(1.0);
        if sc < minimum {
            continue;
        }
        let mut gap = f64::MAX;
        for d in &scene.discs {
            gap = gap.min((d[0] - x).hypot(d[1] - y) - 30.0 * (d[2] + sc));
        }
        let mut aligned = 0.0;
        for d in &scene.discs {
            aligned += (1.0 - (d[1] - y).abs() / 9.0).max(0.0)
                + (1.0 - (d[0] - x).abs() / 9.0).max(0.0);
        }
        let mut mx = x * sc * sc;
        let mut my = y * sc * sc;
        let mut mw = sc * sc;
        for d in &scene.discs {
            let w = d[2] * d[2];
            mx += d[0] * w;
            my += d[1] * w;
            mw += w;
        }
        let mut score = 0.0;
        score += 1.2 * if gap < 0.0 { gap * 2.5 } else { gap.min(25.0) };
        score += 0.9 * sc * 80.0;
        score += 0.2 * edge_room.min(obstacle_room).min(80.0);
        score += -0.35 * (mx / mw - scene.width / 2.0).hypot(my / mw - scene.height / 2.0);
        score += -80.0 * aligned * 0.08;
        score += -0.04 * (x - aim.0).hypot(y - aim.1);
        score += 10.0 * noise(seed.wrapping_add(index as i64));
        if score > best {
            best = score;
            result = Some(vec![x, y, sc]);
        }
    }
    result
}

fn scenes() -> Vec<Scene> {
    (0..24)
        .map(|i| {
            let width = 300.0 + (i % 5) as f64 * 17.5;
            let height = 180.0 + (i % 3) as f64 * 21.25;
            let rects = (0..(i % 6))
                .map(|k| {
                    [
                        noise(i * 97 + k) * width * 0.7,
                        noise(i * 89 + k) * height * 0.7,
                        20.0 + noise(i * 83 + k) * 70.0,
                        10.0 + noise(i * 79 + k) * 30.0,
                    ]
                })
                .collect();
            let discs = (0..(i % 10))
                .map(|k| {
                    [
                        noise(i * 71 + k) * width,
                        noise(i * 67 + k) * height,
                        0.4 + noise(i * 61 + k) * 0.7,
                    ]
                })
                .collect();
            Scene { width, height, rects, discs }
        })
        .collect()
}

fn run_with_scene<T>(
    scene: &Scene,
    extra: &[(&str, Input<'_>)],
    f: impl FnOnce(Input<'_>) -> T,
) -> T {
    let size = [Input::Double(scene.width), Input::Double(scene.height)];
    let rect_rows: Vec<[Input<'_>; 4]> = scene
        .rects
        .iter()
        .map(|r| r.map(Input::Double))
        .collect();
    let rects: Vec<Input<'_>> = rect_rows.iter().map(|r| Input::List(r)).collect();
    let disc_rows: Vec<[Input<'_>; 3]> = scene
        .discs
        .iter()
        .map(|d| d.map(Input::Double))
        .collect();
    let discs: Vec<Input<'_>> = disc_rows.iter().map(|d| Input::List(d)).collect();
    let mut all: Vec<(&str, Input<'_>)> = vec![
        ("size", Input::List(&size)),
        ("rects", Input::List(&rects)),
        ("discs", Input::List(&discs)),
    ];
    for &(k, v) in extra {
        if let Some(slot) = all.iter_mut().find(|(key, _)| *key == k) {
            slot.1 = v;
        } else {
            all.push((k, v));
        }
    }
    f(Input::Record(&all))
}

#[test]
fn nearest_matches_brute_force() {
    let bytes = compile_runner();
    for (i, scene) in scenes().into_iter().enumerate() {
        let step = 4.0 * scene.width / 361.0;
        let inset = 12.0 + (i % 4) as f64 * 7.0;
        let to = (noise(i as i64) * scene.width, noise(i as i64 + 1000) * scene.height);
        let discs = scene.discs.iter().map(|d| [d[0], d[1], d[2] * 40.0]).collect();
        let near = Scene { width: scene.width, height: scene.height, rects: scene.rects, discs };
        let to_list = [Input::Double(to.0), Input::Double(to.1)];
        for reach in [None, Some(26.0)] {
            let mut fields = vec![
                ("mode", Input::Text("nearest")),
                ("step", Input::Double(step)),
                ("margin", Input::Double(inset)),
                ("to", Input::List(&to_list)),
                ("inset", Input::Double(inset)),
                ("clearance", Input::Double(inset * 0.72)),
            ];
            if let Some(r) = reach {
                fields.push(("reach", Input::Double(r)));
            }
            let expected = reference_nearest(&near, step, to, reach, inset, inset * 0.72);
            let actual = run_with_scene(&near, &fields, |spec| place(&bytes, spec));
            assert_eq!(actual, expected, "scene {i} reach {reach:?}");
        }
    }
}

#[test]
fn best_matches_brute_force() {
    let bytes = compile_runner();
    for (i, scene) in scenes().into_iter().enumerate() {
        let step = 5.0 * scene.width / 361.0;
        let room = [40.0, 35.2, 23.2];
        let aim = (scene.width * 0.3, scene.height * 0.6);
        let mid = [Input::Double(scene.width / 2.0), Input::Double(scene.height / 2.0)];
        let aim_list = [Input::Double(aim.0), Input::Double(aim.1)];
        let t_gap = [
            ("term", Input::Text("gap")),
            ("weight", Input::Double(1.2)),
            ("spacing", Input::Double(30.0)),
            ("overlap", Input::Double(2.5)),
            ("cap", Input::Double(25.0)),
        ];
        let t_size = [
            ("term", Input::Text("size")),
            ("weight", Input::Double(0.9)),
            ("times", Input::Double(80.0)),
        ];
        let t_room = [
            ("term", Input::Text("room")),
            ("weight", Input::Double(0.2)),
            ("cap", Input::Double(80.0)),
        ];
        let t_balance = [
            ("term", Input::Text("balance")),
            ("weight", Input::Double(-0.35)),
            ("to", Input::List(&mid)),
        ];
        let t_align = [
            ("term", Input::Text("align")),
            ("weight", Input::Double(-80.0)),
            ("times", Input::Double(0.08)),
            ("width", Input::Double(9.0)),
        ];
        let t_distance = [
            ("term", Input::Text("distance")),
            ("weight", Input::Double(-0.04)),
            ("to", Input::List(&aim_list)),
        ];
        let t_noise = [
            ("term", Input::Text("noise")),
            ("weight", Input::Double(10.0)),
            ("seed", Input::Int((i * 1000) as i64)),
        ];
        let terms = [
            Input::Record(&t_gap),
            Input::Record(&t_size),
            Input::Record(&t_room),
            Input::Record(&t_balance),
            Input::Record(&t_align),
            Input::Record(&t_distance),
            Input::Record(&t_noise),
        ];
        let room_list = room.map(Input::Double);
        let ease_list = [Input::Double(0.9), Input::Double(0.1), Input::Double(14.0)];
        let fields = [
            ("mode", Input::Text("best")),
            ("step", Input::Double(step)),
            ("margin", Input::Double(15.0)),
            ("limit", Input::Double(1.05)),
            ("min", Input::Double(0.38)),
            ("room", Input::List(&room_list)),
            ("ease", Input::List(&ease_list)),
            ("terms", Input::List(&terms)),
        ];
        let expected = reference_best(&scene, step, 15.0, 1.05, 0.38, room, (i * 1000) as i64, aim);
        let actual = run_with_scene(&scene, &fields, |spec| place(&bytes, spec));
        assert_eq!(actual, expected, "scene {i}");
    }
}

#[test]
fn malformed_or_oversized_specs_return_nil() {
    let bytes = compile_runner();
    let scene = Scene { width: 360.0, height: 220.0, rects: vec![], discs: vec![] };
    let to_1_2 = [Input::Double(1.0), Input::Double(2.0)];
    fn nearest<'a>(
        to_1_2: &'a [Input<'a>],
        overrides: &[(&'static str, Input<'a>)],
    ) -> Vec<(&'static str, Input<'a>)> {
        let mut fields = vec![
            ("mode", Input::Text("nearest")),
            ("step", Input::Double(4.0)),
            ("margin", Input::Double(10.0)),
            ("to", Input::List(to_1_2)),
            ("inset", Input::Double(10.0)),
            ("clearance", Input::Double(5.0)),
        ];
        for &(k, v) in overrides {
            if let Some(slot) = fields.iter_mut().find(|(key, _)| *key == k) {
                slot.1 = v;
            } else {
                fields.push((k, v));
            }
        }
        fields
    }

    assert_eq!(
        run_with_scene(&scene, &nearest(&to_1_2, &[]), |spec| place(&bytes, spec)),
        Some(vec![10.0, 10.0])
    );
    assert_eq!(
        run_with_scene(&scene, &nearest(&to_1_2, &[("step", Input::Double(0.5))]), |spec| place(&bytes, spec)),
        None
    );
    assert_eq!(
        run_with_scene(&scene, &nearest(&to_1_2, &[("mode", Input::Text("other"))]), |spec| place(&bytes, spec)),
        None
    );
    assert_eq!(
        run_with_scene(&scene, &nearest(&to_1_2, &[("inset", Input::Double(200.0))]), |spec| place(&bytes, spec)),
        None
    );
    let too_many_rects = Scene {
        width: 360.0,
        height: 220.0,
        rects: vec![[0.0, 0.0, 1.0, 1.0]; 65],
        discs: vec![],
    };
    assert_eq!(
        run_with_scene(&too_many_rects, &nearest(&to_1_2, &[]), |spec| place(&bytes, spec)),
        None
    );
    assert_eq!(
        run_with_scene(
            &scene,
            &nearest(&to_1_2, &[("terms", Input::Text("x")), ("mode", Input::Text("best"))]),
            |spec| place(&bytes, spec)
        ),
        None
    );
    assert_eq!(place(&bytes, Input::Text("x")), None);
    let tall = Scene { width: 1.0, height: 1e12, rects: vec![], discs: vec![] };
    assert_eq!(
        run_with_scene(&tall, &nearest(&to_1_2, &[("step", Input::Double(1.0))]), |spec| place(&bytes, spec)),
        None
    );
    let huge = Scene { width: 4e19, height: 4e19, rects: vec![], discs: vec![] };
    assert_eq!(
        run_with_scene(
            &huge,
            &nearest(
                &to_1_2,
                &[
                    ("margin", Input::Double(2e19 - 2.0)),
                    ("inset", Input::Double(1.0)),
                    ("step", Input::Double(1.0)),
                ]
            ),
            |spec| place(&bytes, spec)
        ),
        None
    );
    assert_eq!(
        run_with_scene(
            &scene,
            &nearest(&to_1_2, &[("margin", Input::Double(1e19)), ("step", Input::Double(1.0))]),
            |spec| place(&bytes, spec)
        ),
        None
    );

    let crowd = Scene {
        width: 400.0,
        height: 400.0,
        rects: vec![],
        discs: vec![[10.0, 10.0, 1.0]; 64],
    };
    let gap_term = [
        ("term", Input::Text("gap")),
        ("weight", Input::Double(1.0)),
        ("spacing", Input::Double(1.0)),
        ("overlap", Input::Double(1.0)),
        ("cap", Input::Double(1.0)),
    ];
    let terms = vec![Input::Record(&gap_term); 16];
    let room_one = [Input::Double(1.0), Input::Double(1.0), Input::Double(1.0)];
    let ease_one = [Input::Double(1.0), Input::Double(0.0), Input::Double(1.0)];
    let heavy_small = [
        ("mode", Input::Text("best")),
        ("step", Input::Double(3.0)),
        ("margin", Input::Double(0.0)),
        ("limit", Input::Double(1.0)),
        ("min", Input::Double(0.0)),
        ("room", Input::List(&room_one)),
        ("ease", Input::List(&ease_one)),
        ("terms", Input::List(&terms)),
    ];
    assert_eq!(
        run_with_scene(&crowd, &heavy_small, |spec| place(&bytes, spec)),
        None
    );
    let mut heavy_wide = heavy_small;
    heavy_wide[1] = ("step", Input::Double(40.0));
    assert!(run_with_scene(&crowd, &heavy_wide, |spec| place(&bytes, spec)).is_some());

    let to_50 = [Input::Double(50.0), Input::Double(50.0)];
    let pt_50 = [Input::Double(50.0), Input::Double(50.0)];
    let pts_one = [Input::List(&pt_50)];
    let fits = [
        ("mode", Input::Text("nearest")),
        ("to", Input::List(&to_50)),
        ("inset", Input::Double(10.0)),
        ("clearance", Input::Double(5.0)),
        ("points", Input::List(&pts_one)),
    ];
    assert_eq!(
        run_with_scene(&scene, &fits, |spec| place(&bytes, spec)),
        Some(vec![50.0, 50.0])
    );
    let blocked_rect = Scene {
        width: 360.0,
        height: 220.0,
        rects: vec![[52.0, 52.0, 10.0, 10.0]],
        discs: vec![],
    };
    assert_eq!(
        run_with_scene(&blocked_rect, &fits, |spec| place(&bytes, spec)),
        None
    );
    let blocked_disc = Scene {
        width: 360.0,
        height: 220.0,
        rects: vec![],
        discs: vec![[60.0, 50.0, 10.5]],
    };
    assert_eq!(
        run_with_scene(&blocked_disc, &fits, |spec| place(&bytes, spec)),
        None
    );
    let to_45 = [Input::Double(45.0), Input::Double(50.0)];
    let pt_350 = [Input::Double(350.0), Input::Double(50.0)];
    let pt_60 = [Input::Double(60.0), Input::Double(50.0)];
    let pt_40 = [Input::Double(40.0), Input::Double(50.0)];
    let pts_three = [Input::List(&pt_350), Input::List(&pt_60), Input::List(&pt_40)];
    let fits_multi = [
        ("mode", Input::Text("nearest")),
        ("to", Input::List(&to_45)),
        ("inset", Input::Double(10.0)),
        ("clearance", Input::Double(5.0)),
        ("points", Input::List(&pts_three)),
    ];
    assert_eq!(
        run_with_scene(&scene, &fits_multi, |spec| place(&bytes, spec)),
        Some(vec![40.0, 50.0])
    );

    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    assert!(compile("Text(str(placeDisc()))", &options).is_err());
}
