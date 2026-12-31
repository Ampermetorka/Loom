use super::super::{
    queries::query,
    stage::{Reply, Stage, packet},
};
use super::*;
use Input::{Bool, Double, Int, List, Text};
use loom_runtime::model::Frame;

fn ask(stage: &Stage, args: &[Input<'_>]) -> Vec<u8> {
    stage.ask(&[&[Text("navigation")][..], args].concat())
}

fn advance(stage: &Stage, data: &[u8]) -> u32 {
    let answer = crate::loom_page_advance(stage.id, data.as_ptr(), data.len());
    if answer.id != 0 {
        crate::free(answer.id);
    }
    answer.state
}

fn open(width: f64, rtl: bool, reduced: bool) -> Stage {
    let mut stage = Stage::open(include_str!("../../../../compiler/plans/NavigationLayout.loom"));
    stage.size = [width, 600.];
    stage.right_to_left = rtl;
    stage.draw(0., &[]);
    ask(&stage, &[Text("open"), Int(1), Int('A' as i64), Int(1), Double(0.4), Bool(reduced)]);
    stage.draw(0., &[]);
    stage
}

fn scroll(stage: &Stage, phase: Phase, dx: f64, source: &[&str]) -> Vec<u8> {
    let y = if source.contains(&"diagonal") { 1. } else { 0. };
    ask(
        stage,
        &[
            Text("scroll"),
            Int(phase.0 as i64),
            Double(dx),
            Double(y),
            Double(stage.time),
            Bool(source.contains(&"horizontal")),
        ],
    )
}

fn play(stage: &mut Stage, input: &str) -> Vec<u8> {
    let number = |s: &str| s.parse::<f64>().unwrap();
    let wait = |stage: &mut Stage, millis| {
        stage.draw(stage.time + number(millis) / 1000., &[]);
    };
    let event: Vec<_> = input.split_whitespace().collect();
    let answer = match event.as_slice() {
        ["window", width, direction, options @ ..] => {
            *stage = open(number(width), *direction == "rtl", options.contains(&"reduced"));
            return vec![];
        }
        ["wait", millis] => {
            wait(stage, millis);
            return vec![];
        }
        ["push", name, options @ ..] => ask(
            stage,
            &[
                Text("push"),
                Int(name.parse::<char>().unwrap() as i64),
                Int(1),
                Bool(options.contains(&"full")),
                Bool(options.contains(&"disabled")),
                Bool(options.contains(&"distance")),
            ],
        ),
        ["header", height] => ask(stage, &[Text("header"), Int(7), Double(number(height))]),
        ["sheet", state] => ask(stage, &[Text("covered"), Bool(*state == "on")]),
        [action @ ("root" | "back")] => ask(stage, &[Text(action)]),
        ["escape" | "left" | "command" | "pointer"] => ask(stage, &[Text("key")]),
        ["begin", dx, source @ ..] => scroll(stage, Phase::BEGAN, number(dx), source),
        ["move", dx, millis] => {
            wait(stage, millis);
            scroll(stage, Phase::CHANGED, number(dx), &[])
        }
        [end @ ("end" | "cancel"), millis] => {
            wait(stage, millis);
            scroll(stage, if *end == "end" { Phase::ENDED } else { Phase::CANCELLED }, 0., &[])
        }
        _ => panic!("unknown event {input}"),
    };
    stage.draw(stage.time, &[]);
    answer
}

fn slots(stage: &Stage) -> Vec<(u64, Frame, f64, f64, Vec<u8>)> {
    let packet = query(stage.id, &[Text("mediaSlots")]).unwrap();
    let mut r = Reply(&packet);
    let mut slots = Vec::new();
    for _ in 0..r.count() {
        assert_eq!(r.byte(), loom_runtime::layout::tree::Kind::Media as u8);
        let id = u64::from_le_bytes(*r.0.split_off(..8).unwrap().first_chunk().unwrap());
        r.0 = &r.0[12..];
        let [x, y, width, height, parent] = r.numbers();
        assert_eq!((r.byte(), r.count(), r.count()), (0, 0, 0));
        let [_, alpha] = r.numbers();
        for _ in 0..r.count() {
            assert_eq!(r.byte(), 0);
        }
        let properties = r.count();
        let child = r.0.split_off(..properties).unwrap().to_vec();
        slots.push((id, Frame { x, y, width, height }, parent, alpha, child));
    }
    assert!(r.0.is_empty());
    slots
}

fn view(stage: &Stage, name: &str) -> (Frame, f64) {
    let key = stage.identity(name);
    let (_, frame, parent, alpha, _) = slots(stage).into_iter().find(|&(id, ..)| id == key).unwrap();
    (frame, parent * alpha)
}

fn number(v: f64) -> String {
    if v == 0. {
        "0".into()
    } else if v.fract() == 0. {
        v.to_string()
    } else {
        format!("{v:.6}")
    }
}

fn snapshot(stage: &Stage, answer: &[u8]) -> String {
    let taken = match answer.first() {
        Some(1) => "yes",
        Some(0) => "no",
        _ => "-",
    };
    let phases = answer
        .iter()
        .skip(1)
        .map(|&v| format!("{:?}", nav::read_phase(v)).to_lowercase())
        .collect::<Vec<_>>()
        .join(",");
    let phases = if phases.is_empty() { "-" } else { &phases };
    let name = |id| char::from_u32(id as u32).unwrap();
    let (mut line, layers) = stage.page(|live| {
        let stack = &live.screen_stack.as_ref().unwrap().stack;
        let order: String = stack.order.screens().iter().copied().map(name).collect();
        let displayed = name(stack.order.displayed());
        let lock = if stack.order.locked() { "locked" } else { "free" };
        let tracking = if stack.gesture.is_some() { "+swipe" } else { "" };
        let running = if stack.moving() { "moving" } else { "still" };
        (format!("{taken} {order} {displayed} {lock}{tracking} {phases} {running}"), stack.layers().to_vec())
    });
    let media = slots(stage);
    let mut rendered = media.iter();
    let mut read = |slot: &str| {
        let &(id, frame, parent, opacity, ref child) = rendered.next().unwrap();
        assert_eq!(id, stage.identity(slot), "paint order at {slot}");
        let names = child.windows(slot.len()).filter(|part| *part == slot.as_bytes()).count();
        assert_eq!(names, 2, "the slot and its child page at {slot}");
        (frame, parent, opacity)
    };
    for layer in layers {
        let id = layer.screen;
        let name = name(id);
        let back = if name == 'A' { "" } else { "+" };
        let (_, parent, backdrop) = read(&format!("backdrop:{id}:1"));
        let (body, body_parent, alpha) = read(&format!("page:{id}:1"));
        let (bar, bar_parent, bar_alpha) = read(&format!("bar:{id}:1{back}"));
        let opacity = body_parent * alpha;
        assert_eq!(bar_parent * bar_alpha, opacity, "bar opacity for {name}");
        assert_eq!(parent, opacity, "backdrop parent for {name}");
        let mut motion = String::new();
        let running = stage.page(|live| {
            let layout = live.page.snapshot().unwrap().layout;
            let at = live.page.named_instance(&format!("backdrop:{id}:1")).unwrap();
            let shade = layout.element(at as usize).unwrap();
            let body = layout.layout.tree.host(shade).unwrap();
            let slide = layout.layout.tree.host(body).unwrap();
            [slide, body, shade].map(|e| layout.implicit_motion(e))
        });
        for (runs, flag) in running.into_iter().zip(['s', 'f', 'b']) {
            if runs {
                motion.push(flag);
            }
        }
        if motion.is_empty() {
            motion.push('-');
        }
        line.push_str(&format!(
            " | {name} {},{} {} {} {name}{back}@{},{} {motion}",
            number(body.x),
            number(body.y),
            number(opacity),
            number(backdrop),
            number(bar.x),
            number(bar.y)
        ));
    }
    if let Some((header, height)) = stage.page(|live| live.screen_stack.as_ref().unwrap().header) {
        assert_eq!(read(&format!("header:{header}")).0.height, height);
    }
    assert!(rendered.next().is_none(), "unexpected child page");
    line
}

#[test]
fn page_navigation_matches_the_swift_recording() {
    let mut stage = open(400., false, false);
    let mut events = 0;
    for (i, line) in include_str!("../../../tests/fixtures/navigation.txt").lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let (input, swift) = line.split_once(" | ").unwrap();
        let answer = play(&mut stage, input);
        let expected = if i + 1 == 130 {
            assert_eq!(view(&stage, "backdrop:67:1").1, 0.);
            swift.strip_suffix('b').expect("Swift records a fade on the invisible backdrop")
        } else {
            swift
        };
        assert_eq!(snapshot(&stage, &answer), expected, "line {}: {input}", i + 1);
        events += 1;
    }
    assert_eq!(events, 129, "incomplete navigation recording");
}

fn popping() -> Stage {
    let mut stage = open(400., false, false);
    for command in ["push B", "wait 500", "push C", "wait 500", "back", "wait 60"] {
        play(&mut stage, command);
    }
    stage
}

#[test]
fn old_completion_cannot_release_a_returned_page_or_unlock_its_turn() {
    let mut stage = popping();
    let turn = stage.page(|live| live.screen_stack.as_ref().unwrap().stack.displayed().turn);
    play(&mut stage, "push C");
    stage.page(|live| {
        let stack = &mut live.screen_stack.as_mut().unwrap().stack;
        assert_eq!(stack.order.depart(turn, true, false, false), loom_motion::stack::Departure::Stay);
        stack.order.unlock(turn);
        assert!(stack.order.locked());
        assert_eq!(stack.displayed().screen, 'C' as u64);
    });
    play(&mut stage, "wait 350");
    assert!(stage.page(|live| live.screen_stack.as_ref().unwrap().stack.order.locked()));
    play(&mut stage, "wait 60");
    assert!(!stage.page(|live| live.screen_stack.as_ref().unwrap().stack.order.locked()));
}

#[test]
fn reversing_a_pop_resumes_the_visible_slide_and_backdrop() {
    let mut stage = popping();
    let read = |s: &Stage| (view(s, "page:67:1").0.x, view(s, "backdrop:67:1").1);
    let (x, alpha) = read(&stage);
    assert!(x > 0. && x < 400. && alpha > 0. && alpha < 1.);
    play(&mut stage, "push C");
    assert_eq!(read(&stage), (x, alpha));
    play(&mut stage, "wait 60");
    let (back, shade) = read(&stage);
    assert!(back < x && shade > alpha);

    let mut stage = open(360., false, true);
    for event in ["push B disabled", "wait 500", "push C distance", "wait 500", "begin 5", "move 5 10", "move 200 200"]
    {
        play(&mut stage, event);
    }
    assert_eq!(play(&mut stage, "cancel 20"), [1, 3]);
    assert_eq!(stage.page(|live| live.screen_stack.as_ref().unwrap().stack.layers()[1].shade), 0.);
    assert_eq!(play(&mut stage, "push C"), [1]);
    assert_eq!(view(&stage, "page:67:1").1, 0.);
    play(&mut stage, "wait 60");
    let alpha = view(&stage, "page:67:1").1;
    assert!(alpha > 0. && alpha < 1., "returning opacity {alpha}");
    play(&mut stage, "wait 400");
    assert_eq!(view(&stage, "page:67:1").1, 1.);
}

#[test]
fn pushing_during_a_swipe_restores_the_departing_page_first() {
    let mut stage = open(400., false, false);
    for event in ["push B", "wait 500", "begin 5", "move 5 10", "move 200 200"] {
        play(&mut stage, event);
    }
    let (page, alpha) = view(&stage, "page:66:1");
    assert_eq!((page.x, alpha), (200., 0.));
    assert_eq!(play(&mut stage, "push C"), [1]);
    let (page, alpha) = view(&stage, "page:66:1");
    assert_eq!((page.x, alpha), (0., 1.));
    assert_eq!(view(&stage, "page:67:1").0.x, 400.);
    assert!(stage.page(|live| live.page.named_instance("page:65:1").is_none()));
}

#[test]
fn a_full_swipe_retires_the_page_by_the_last_wake() {
    let mut stage = open(400., false, false);
    for event in ["push B", "wait 500", "begin 5", "move 5 10", "move 400 200"] {
        play(&mut stage, event);
    }
    assert_eq!(play(&mut stage, "end 100"), [1, 3]);
    assert_eq!(stage.wake(), None);
    assert!(stage.page(|live| live.page.named_instance("page:66:1").is_none()));
}

#[test]
fn releasing_after_an_undrawn_move_or_resize_retires_the_page() {
    let results = [false, true].map(|resize| {
        let mut stage = open(400., false, false);
        for event in ["push B", "wait 500", "begin 5", "move 5 10"] {
            play(&mut stage, event);
        }
        play(&mut stage, if resize { "move 300 200" } else { "move 400 200" });
        stage.time += 0.1;
        if !resize {
            assert_eq!(scroll(&stage, Phase::CHANGED, -100., &[]), [1, 2]);
        }
        assert_eq!(scroll(&stage, Phase::ENDED, 0., &[]), [1, 3]);
        if resize {
            stage.size[0] = 500.;
        }
        assert_eq!(stage.draw(stage.time, &[]), None);
        stage.page(|live| {
            (live.page.named_instance("page:66:1").is_none(), live.screen_stack.as_ref().unwrap().stack.order.locked())
        })
    });
    assert_eq!(results, [(true, false); 2]);
}

#[test]
fn a_header_needs_a_finite_nonnegative_height() {
    let stage = open(400., false, false);
    for height in [-1., f64::INFINITY, f64::NAN] {
        let data = packet(b"LPS1LPI1", &[Text("navigation"), Text("header"), Int(7), Double(height)]);
        assert_eq!(advance(&stage, &data), crate::REFUSED);
    }
    assert!(stage.page(|live| live.screen_stack.as_ref().unwrap().header.is_none()));
}

#[test]
fn resizing_while_opening_a_header_reserves_its_displayed_height() {
    let mut stage = open(400., false, false);
    stage.size[0] = 500.;
    play(&mut stage, "header 40");
    let frame = view(&stage, "page:65:1").0;
    assert_eq!((frame.y, frame.height), (40., 560.));
}

#[test]
fn a_long_push_finishes_on_the_last_frame_requested_by_the_renderer() {
    let mut stage = open(400., false, false);
    ask(&stage, &[Text("open"), Int(1), Int(65), Int(1), Double(11.), Bool(false)]);
    stage.draw(0., &[]);
    play(&mut stage, "push B");
    assert!(stage.wake().is_some());
    while let Some(delay) = stage.wake() {
        assert!(stage.time < 11.);
        stage.draw(stage.time + if delay == 0. { 1. / 60. } else { delay }, &[]);
    }
    assert!((10.0..10.1).contains(&stage.time), "last frame at {}", stage.time);
    assert_eq!(view(&stage, "page:66:1").0.x, 0.);
    assert_eq!(stage.page(|live| live.page.host_motion_schedule()), (false, f64::INFINITY));
    let gone = stage.page(|live| live.page.named_instance("page:65:1").is_none());
    assert_eq!((gone, ask(&stage, &[Text("back")])[0]), (true, 1));
}

#[test]
fn pushing_the_root_keeps_its_record_and_the_next_back_target() {
    let mut stage = open(400., false, false);
    ask(&stage, &[Text("open"), Int(1), Int(65), Int(1), Double(0.), Bool(false)]);
    assert_eq!(ask(&stage, &[Text("field"), Int(1), Int(65), Int(1), Int(46)]), [1]);
    assert_eq!(play(&mut stage, "push B"), [1]);
    assert_eq!(play(&mut stage, "push A"), [1]);
    let root = play(&mut stage, "root");
    assert_eq!(play(&mut stage, "push C"), [1]);
    assert_eq!(play(&mut stage, "back"), [1]);
    assert_eq!(root, [0]);
    assert_eq!(ask(&stage, &[Text("field"), Int(1), Int(65), Int(1), Input::Null]), 46u64.to_le_bytes());
    assert_eq!(view(&stage, "page:65:1").0.x, 0.);
}

#[test]
fn pushing_an_existing_page_moves_its_state_to_the_top_once() {
    let mut stage = open(400., false, false);
    play(&mut stage, "push B full");
    play(&mut stage, "wait 500");
    assert_eq!(ask(&stage, &[Text("field"), Int(1), Int(66), Int(1), Int(46)]), [1]);
    play(&mut stage, "push C");
    play(&mut stage, "wait 500");
    assert_eq!(play(&mut stage, "push B"), [1]);
    play(&mut stage, "wait 500");
    assert_eq!(view(&stage, "page:66:1").0.x, 0.);
    stage.page(|live| {
        let nav = live.screen_stack.as_ref().unwrap();
        assert_eq!(nav.stack.order.screens(), &[65, 67, 66]);
        assert!(nav.active().metrics.full_slide);
    });
    assert_eq!(ask(&stage, &[Text("field"), Int(1), Int(66), Int(1), Input::Null]), 46u64.to_le_bytes());
}

#[test]
fn opening_a_new_stack_discards_the_previous_header_and_reservation() {
    let mut stage = open(400., false, false);
    play(&mut stage, "header 40");
    play(&mut stage, "wait 300");
    assert_eq!(view(&stage, "page:65:1").0.height, 560.);
    ask(&stage, &[Text("open"), Int(2), Int(66), Int(1), Double(0.4), Bool(false)]);
    stage.draw(stage.time, &[]);
    let frame = view(&stage, "page:66:1").0;
    assert_eq!((frame.y, frame.height), (0., 600.));
    assert!(stage.page(|live| live.page.named_instance("header:7").is_none()));
}

#[test]
fn only_finite_nonnegative_durations_can_open_a_stack() {
    let mut stage = Stage::open(include_str!("../../../../compiler/plans/NavigationLayout.loom"));
    stage.draw(0., &[]);
    let install = |duration| {
        let data = packet(
            b"LPS1LPI1",
            &[Text("navigation"), Text("open"), Int(1), Int(65), Int(1), Double(duration), Bool(false)],
        );
        advance(&stage, &data)
    };
    assert_eq!([f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.].map(install), [crate::REFUSED; 4]);
    assert!(stage.page(|live| live.screen_stack.is_none()));
    assert_eq!(install(0.), crate::DONE);
    assert_eq!(ask(&stage, &[Text("push"), Int(66), Int(1), Bool(false), Bool(false), Bool(false)]), [1]);
    assert_eq!(ask(&stage, &[Text("back")]), [1]);
    play(&mut stage, "push B");
    assert_eq!(view(&stage, "page:66:1").0.x, 0.);
}

#[test]
fn a_new_backing_scale_finishes_the_push_by_the_last_wake() {
    let mut stage = open(400., false, false);
    play(&mut stage, "push B");
    assert!(stage.wake().is_some());
    stage.time = 0.06;
    let mut surface = stage.surface();
    surface[4] = Int(2);
    let data = packet(b"LPS1LPI1", &[Text("render"), List(&surface), List(&[])]);
    assert_eq!(advance(&stage, &data), crate::DONE);
    assert_eq!(view(&stage, "page:66:1").0.x, 0.);
    assert_eq!(stage.wake(), None);
    assert_eq!(stage.page(|live| live.page.host_motion_schedule()), (false, f64::INFINITY));
    let gone = stage.page(|live| live.page.named_instance("page:65:1").is_none());
    assert_eq!((gone, ask(&stage, &[Text("back")])[0]), (true, 1));
}

#[test]
fn clock_tick_finishes_the_push_before_the_next_command() {
    let results = ["clock", "frame", "placedTree"].map(|path| {
        let mut stage = open(400., false, false);
        play(&mut stage, "push B");
        stage.time = 0.5;
        let surface = stage.surface();
        let data = match path {
            "clock" => [b"LPI0".as_slice(), &stage.time.to_le_bytes()].concat(),
            "frame" => packet(b"LPI1", &[List(&surface), List(&[]), List(&[]), List(&[])]),
            _ => packet(b"LPS1LPI1", &[Text(path), List(&surface), List(&[])]),
        };
        assert_eq!(advance(&stage, &data), crate::DONE, "{path}");
        let gone = stage.page(|live| live.page.named_instance("page:65:1").is_none());
        (gone, ask(&stage, &[Text("back")])[0])
    });
    assert_eq!(results, [(true, 1); 3]);
}

#[test]
fn a_new_generation_starts_apart_from_the_departing_page() {
    let mut stage = popping();
    let old = view(&stage, "page:67:1");
    ask(&stage, &[Text("push"), Int(67), Int(2), Bool(false), Bool(false), Bool(false)]);
    stage.draw(stage.time, &[]);
    assert_eq!(view(&stage, "page:67:1"), old);
    assert_eq!(view(&stage, "page:67:2").0.x, 400.);
    play(&mut stage, "wait 350");
    assert!(stage.page(|live| live.page.named_instance("page:67:1").is_none()));
    assert_eq!(ask(&stage, &[Text("back")]), [0]);
    play(&mut stage, "wait 60");
    assert_eq!(view(&stage, "page:67:2").0.x, 0.);
    assert_eq!(ask(&stage, &[Text("back")]), [1]);
}

#[test]
fn installed_depth_drives_both_the_transition_and_the_swipe() {
    let mut stage = open(600., false, false);
    stage.set("tokens", Input::Record(&[("navigationDepth", Int(4))]));
    for event in ["push B", "wait 500", "push C", "wait 500", "back"] {
        play(&mut stage, event);
    }
    let start = view(&stage, "page:66:1").0.x;
    for event in ["wait 500", "begin 5", "move 5 10", "move 200 200"] {
        play(&mut stage, event);
    }
    assert_eq!((start, view(&stage, "page:65:1").0.x), (-150., -100.));
}

#[test]
fn a_late_first_frame_starts_the_slide_and_backdrop_together() {
    let mut stage = open(400., false, false);
    ask(&stage, &[Text("push"), Int(66), Int(1), Bool(false), Bool(false), Bool(false)]);
    stage.size[0] = 800.;
    assert!(stage.draw(10., &[]).is_some());
    assert_eq!(view(&stage, "page:66:1").0.x, 800.);
    assert_eq!(view(&stage, "backdrop:66:1").1, 0.);
    stage.draw(10.06, &[]);
    let progress = view(&stage, "page:66:1").0.x / 800.;
    assert!((progress - 0.60247498).abs() < 1e-8);
    assert!((view(&stage, "page:65:1").0.x + 267. * (1. - progress)).abs() < 1e-6);
    assert_eq!(number(view(&stage, "backdrop:66:1").1), "0.916016");
}

#[test]
fn a_popped_page_lives_until_its_last_frame() {
    let mut stage = popping();
    stage.page(|live| {
        let nav = live.screen_stack.as_ref().unwrap();
        assert_eq!(nav.stack.order.screens(), &['A' as u64, 'B' as u64]);
        assert_eq!(nav.screens.len(), 2);
    });
    play(&mut stage, "wait 330");
    assert!(view(&stage, "page:67:1").0.x > 0.);
    play(&mut stage, "wait 20");
    stage.page(|live| {
        assert!(live.page.named_instance("page:67:1").is_none());
        assert!(!live.screen_stack.as_ref().unwrap().screens.contains_key(&('C' as u64)));
    });
}

#[test]
fn a_field_returns_once_to_the_same_window_page_and_generation() {
    let mut stage = open(400., false, false);
    let field = |w, p, g, f| ask(&stage, &[Text("field"), Int(w), Int(p), Int(g), f]);
    assert_eq!(field(1, 65, 1, Int(46)), [1]);
    play(&mut stage, "push B");
    play(&mut stage, "wait 500");
    let take = |stage: &Stage, w, p, g| ask(stage, &[Text("field"), Int(w), Int(p), Int(g), Input::Null]);
    assert!(take(&stage, 1, 65, 1).is_empty());
    play(&mut stage, "back");
    assert!(take(&stage, 2, 65, 1).is_empty());
    assert!(take(&stage, 1, 65, 2).is_empty());
    play(&mut stage, "sheet on");
    assert!(take(&stage, 1, 65, 1).is_empty());
    play(&mut stage, "sheet off");
    assert_eq!(take(&stage, 1, 65, 1), 46u64.to_le_bytes());
    assert!(take(&stage, 1, 65, 1).is_empty());
}

#[test]
fn reversing_a_header_keeps_the_bottom_edge_in_place() {
    let mut stage = open(400., false, false);
    play(&mut stage, "header 40");
    stage.time = 0.09;
    play(&mut stage, "header 0");
    let page = view(&stage, "page:65:1").0;
    assert!(page.y > 0. && page.y < 40., "{page:?}");
    let header = view(&stage, "header:7").0;
    assert_eq!((header.y + header.height, header.height), (page.y, 40.));
    assert!((page.y + page.height - 600.).abs() < 1e-6, "{page:?}");
    play(&mut stage, "wait 60");
    assert!(view(&stage, "header:7").0.y < header.y);
    play(&mut stage, "wait 220");
    assert_eq!(snapshot(&stage, &[]), "- A A free - still | A 0,0 1 1 A@0,0 -");
    assert_eq!(view(&stage, "page:65:1").0.height, 600.);
}

#[test]
fn reduced_motion_places_the_header_without_sliding_the_rows() {
    for reduced in [false, true] {
        let mut stage = open(400., false, reduced);
        play(&mut stage, "header 40");
        assert_eq!(view(&stage, "header:7").0.height, 40.);
        let records = stage.value("navigation");
        let revision = |stage: &Stage| stage.page(|live| live.page.snapshot().unwrap().revision);
        let before = revision(&stage);
        play(&mut stage, "wait 90");
        assert_eq!(stage.value("navigation"), records);
        let y = view(&stage, "bar:65:1").0.y;
        let page = view(&stage, "page:65:1").0;
        assert_eq!(page.y, y);
        assert!((view(&stage, "header:7").0.y + 40. - y).abs() < 1e-6);
        assert!((page.y + page.height - 600.).abs() < 1e-6, "{page:?}");
        if reduced {
            assert_eq!(y, 40.);
        } else {
            assert!(y > 0. && y < 40.);
            assert_eq!(revision(&stage), before + 1);
        }
        play(&mut stage, "wait 150");
        assert_eq!(view(&stage, "page:65:1").0.height, 560.);
    }
}
