use loom_runtime::{
    access::AccessHost,
    controls::{Point, batch::{Change, Input, TimedInput}},
    display::{Effect, HostWallpaper, PinBounds, PinLayer, PinScroll, Step},
    identity::InstanceId,
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::Trust,
    page::{LoopPause, Page, Surface},
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size { Size::default() }
}

fn surface() -> Surface {
    Surface { viewport: Size { width: 360., height: 360. }, ..Surface::default() }
}

fn photos(draws: bool) -> (Page<'static>, Vec<InstanceId>) {
    let data = super::motion_tests::test_document(r##"
        ZStack(alignment: .topLeading) {
            for i in range(5) key i {
                Rect().fill("#ef3030").frame(width: 36, height: 36).margin(leading: 12)
                    .onTap { emit("openAuthor", i) }.rowPin(id: str(i), from: i, line: 8, edge: .bottom)
            }
        }.fillWidth().fillHeight()
    "##);
    let page = *Page::prepare_hosted(&data, Trust::App, &[], None, &[], Default::default(), surface(),
        None, Vec::new(), (HostWallpaper::Plain, 0), false, draws, false, LoopPause::FollowWindow, &mut Host).unwrap();
    let session = page.snapshot().unwrap().session;
    let ids: Vec<_> = session.instances().iter().filter(|inst| inst.properties.slice(session.properties()).unwrap().iter().any(|p| p.key == 292)).map(|item| item.identity).collect();
    assert_eq!(ids.len(), 5);
    (page, ids)
}

fn place(page: &mut Page<'_>, ids: &[InstanceId], offset: f64, extra: f64, line: f64) -> Vec<InstanceId> {
    let items: Vec<_> = ids.iter().enumerate().map(|(i, &id)| {
        let start = 160. * i as f64 + extra;
        let bounds = PinBounds { start, end: start + 156., height: 36., line };
        let pin = bounds.placement(offset, 1., 360., std::iter::empty());
        (id, pin.shift, pin.span, None)
    }).collect();
    let previous = page.track_pins(&items, offset, 1.).unwrap();
    page.pin_scroll().unwrap().updates(previous.as_deref()).map(|(id, _, _)| id).collect()
}

fn clicked(page: &mut Page<'_>, y: f64) -> Option<InstanceId> {
    let point = Point { x: 24., y };
    let events = [Input::ClickPress { point, clicks: 1 }, Input::Release { point, window_local: None, cancelled: false }];
    let inputs = events.map(|event| TimedInput { time: 1., event });
    let (snapshot, changes) = page.step_inputs(&[], &inputs, surface(), &mut Host, |_, _, _| unreachable!()).unwrap();
    changes.iter().find_map(|change| match *change {
        Change::Activate { instance, .. } => Some(snapshot.session.instances()[instance as usize].identity),
        _ => None,
    })
}

#[test]
fn collecting_pin_geometry_records_only_the_final_positions() {
    let (mut deferred, ids) = photos(true);
    let (mut eager, other) = photos(true);
    let collecting = Surface { collecting_pins: true, ..surface() };
    for offset in [0., 130., 218., 350., 210., 0.] {
        let turn = deferred.snapshot().unwrap().display.drawing().unwrap().turn();
        for line in [260., 272.] {
            place(&mut deferred, &ids, offset, 0., line);
            place(&mut eager, &other, offset, 0., line);
            let pending = deferred.step(&[], &[], collecting, &mut Host).unwrap();
            assert_eq!(pending.display.drawing().unwrap().turn(), turn);
            eager.step(&[], &[], surface(), &mut Host).unwrap();
            assert_eq!(deferred.original_pin_frame(1).unwrap(), eager.original_pin_frame(1).unwrap());
        }
        place(&mut deferred, &ids, offset, 0., 300.);
        place(&mut eager, &other, offset, 0., 300.);
        let final_page = deferred.step(&[], &[], surface(), &mut Host).unwrap();
        let reference = eager.step(&[], &[], surface(), &mut Host).unwrap();
        assert_eq!(final_page.display.drawing().unwrap().commands, reference.display.drawing().unwrap().commands);
    }
}

#[test]
fn pin_placement_snaps_resting_rows_before_the_scroll() {
    let bounds = PinBounds { start: 20.3, end: 140.3, height: 10., line: 0.3 };
    for (offset, path, shift, held) in [
        (0.1, &[][..], 20.5, None),
        (0.1, &[0., 30.][..], 20.5, Some(false)),
        (30.3, &[][..], 0.5, Some(true)),
    ] {
        let placed = bounds.along(offset, 2., 80., std::iter::empty(), path, true, offset);
        assert_eq!(placed.shift, shift);
        assert_eq!(placed.held.then_some(placed.away), held);
    }
    assert!(!bounds.along(150., 2., 80., std::iter::empty(), &[], true, 150.).held);
}

fn release(end: PinBounds, start: PinBounds, previous: Option<f64>, target: f64) -> Vec<(f64, f64)> {
    let mut keys = Vec::new();
    end.motion(start, previous, Some(target), |time, value| keys.push((time, value)));
    keys
}

fn stacked_layers() -> [PinLayer; 3] {
    let heights = [30., 24., 500.];
    let layer = |first: usize, last: usize, height, line, lower, level| {
        PinLayer::resolve(
            heights[..first].iter().sum(), heights[..last].iter().sum(), heights[last], 0., 400.,
            first as isize, last as isize, false, lower, level, PinBounds { height, line, ..Default::default() },
        ).unwrap()
    };
    [layer(0, 2, 30., 0., false, 0), layer(1, 2, 24., 0., false, 1), layer(0, 1, 36., 12., true, 0)]
}

#[test]
fn stacked_pin_releases_from_the_actual_leader() {
    let [date, topic, _] = stacked_layers();
    let follower = topic.bounds;
    let placed = follower.placement(100., 1., 400., [date.bounds].into_iter());
    assert_eq!((placed.leader, placed.top, placed.shift), (0, 130., 30.));
    let rest = PinBounds { start: follower.start - 100., end: follower.end - 100., ..follower };
    assert_eq!(release(rest, rest, Some(placed.shift), 0.), [(0., 30.), (1., 0.)]);
    assert_eq!(release(rest, rest, None, 30.), [(0., -30.), (1., 0.)]);
    assert!(release(rest, rest, Some(0.25), 0.).is_empty());
}

#[test]
fn unstacked_pin_release_keeps_its_crossing() {
    let start = PinBounds { start: 20., end: 100., height: 10., line: 0. };
    let end = PinBounds { start: -20., end: 60., ..start };
    assert_eq!(release(end, start, None, 0.), [(0., 20.), (0.5, 0.), (1., 0.)]);
}

#[test]
fn bottom_pin_respects_viewport_insets() {
    let bounds = PinLayer::resolve(
        100., 200., 50., 0., 200., 1, 3, false, true, 0,
        PinBounds { start: 3., end: 7., height: 36., line: 12. },
    ).unwrap().bounds;
    assert_eq!([bounds.start, bounds.end, bounds.height, bounds.line], [103., 243., 36., 152.]);
    assert_eq!([0., 100., -100.].map(|offset| {
        bounds.placement(offset, 1., 0., std::iter::empty()).top
    }), [152., 207., 103.]);
}

#[test]
fn low_level_pins_lead_and_hold_away_from_their_rows() {
    let layers = stacked_layers();
    let [date, topic, _] = layers.map(|layer| layer.bounds);
    let mut leaders = [usize::MAX; 3];
    let count = layers[1].leaders(&layers, &mut leaders);
    assert_eq!(leaders[..count], [0]);
    for (offset, held, top) in [(0., false, 30.), (100., true, 130.)] {
        let date = date.placement(offset, 1., 400., std::iter::empty());
        let topic = topic.placement(offset, 1., 400., leaders[..count].iter().map(|&i| layers[i].bounds));
        assert_eq!([date.held, topic.held], [held, held]);
        assert_eq!([date.top - offset, topic.top - offset], [0., top - offset]);
    }
}

#[test]
fn gliding_pins_sample_each_crossing() {
    let times: Vec<_> = (0..=20).map(|step| f64::from(step) / 20.).collect();
    let offsets: Vec<_> = (0..=20).map(|step| f64::from(step) * 40.).collect();
    for (start, added) in [(0., 1), (430., 1), (860., 0)] {
        let bounds = PinBounds { start, end: start + 430., height: 30., line: 10. };
        let top = |offset| bounds.placement(offset, 1., 300., std::iter::empty()).top;
        let mut turns = Vec::new();
        bounds.turns(std::iter::empty(), |offset| turns.push(offset));
        let samples = crate::scroll::follow(&times, &offsets, 0., &turns);
        let bytes = crate::find::<Vec<u8>>(samples.id).unwrap();
        let (pairs, rest) = bytes.as_chunks::<16>();
        assert!(rest.is_empty());
        assert_eq!(pairs.len(), times.len() + added);
        for pair in pairs {
            let time = f64::from_le_bytes(pair[..8].try_into().unwrap());
            let offset = f64::from_le_bytes(pair[8..].try_into().unwrap());
            let shift = top(offset) - offset - top(0.);
            assert!((top(0.) + shift - (top(time * 800.) - time * 800.)).abs() <= 0.001);
        }
        assert!(crate::free(samples.id));
    }
}

#[test]
fn pin_window_covers_the_viewport_and_moves_once_per_screenful() {
    let offsets: Vec<_> = (0..200).map(|row| f64::from(row) * 50.).collect();
    let heights = vec![50.; 200];
    let rows = |top, bottom, window| PinBounds::rows(&offsets, &heights, 0., top, bottom, window);
    for (top, bottom, expected) in [
        (100., 200., 2..4), (90., 201., 1..5), (-500., -100., 0..1), (99000., 99300., 199..200),
    ] {
        assert_eq!(rows(top, bottom, None), expected);
    }
    assert!(PinBounds::rows(&[], &[], 0., 0., 100., None).is_empty());
    let mut window = 0..0;
    let mut count = 0;
    let mut moves = 0;
    for offset in (0..=6000).step_by(10).map(f64::from) {
        let wide = rows(offset, 300., Some((count, window.clone())));
        if !wide.is_empty() {
            count = offsets.len();
            window = wide;
            moves += 1;
        }
        let shown = rows(offset, offset + 300., None);
        assert!(window.start <= shown.start && window.end >= shown.end);
    }
    assert!(moves <= 28);
    let mut grown = offsets.clone();
    grown.push(10000.);
    assert!(!PinBounds::rows(&grown, &[50.; 201], 0., 6000., 300., Some((count, window))).is_empty());
}

#[test]
fn a_moving_pin_turns_at_the_crossings_and_ends_at_rest() {
    let mut seed = 12_345_u32;
    let mut next = |low: f64, high: f64| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (high - low) * (f64::from(seed) / f64::from(u32::MAX))
    };
    let mut span = || {
        let start = next(-200., 400.);
        [start, start + next(36., 500.), next(200., 400.)]
    };
    let bounds = |[start, end, bottom]: [f64; 3]| PinBounds { start, end, height: 36., line: bottom - 36. };
    let pin_bottom = |[start, end, bottom]: [f64; 3]| end.min((start + 36.).max(bottom));
    for _ in 0..200 {
        let from = span();
        let to = span();
        let today = |progress| {
            pin_bottom(std::array::from_fn(|i| to[i] + (from[i] - to[i]) * (1. - progress))) - pin_bottom(to)
        };
        let mut keys = Vec::new();
        bounds(to).motion(bounds(from), None, None, |progress, value| keys.push((progress, value)));
        assert!(keys.last().unwrap().1.abs() <= 0.001);
        for &(progress, value) in &keys {
            assert!((value - today(progress)).abs() <= 0.001);
        }
        for pair in keys.windows(2) {
            let [(left, start), (right, end)] = [pair[0], pair[1]];
            assert!(left <= right);
            assert!(((start + end) / 2. - today((left + right) / 2.)).abs() <= 0.01);
        }
    }
}

#[test]
fn resting_photos_change_only_the_shared_transform_and_both_positions_accept_clicks() {
    for draws in [true, false] {
        let (mut page, ids) = photos(draws);
        place(&mut page, &ids, 48., 0., 316.);
        let mut last = Vec::new();
        for frame in 0..=60 {
            let y = 48. + frame as f64;
            assert!(page.slide_pins(y));
            page.step(&[], &[], surface(), &mut Host).unwrap();
            let pins = page.pin_scroll().unwrap();
            assert_eq!(pins.fixed_count, 1);
            assert_eq!(pins.local[&ids[0]], 120.);
            let commands = &page.snapshot().unwrap().display.drawing().unwrap().commands;
            if frame > 0 {
                assert_eq!(last.len(), commands.len());
                let changes: Vec<_> = commands.iter().zip(&last).filter(|(a,b)| a != b).collect();
                assert_eq!(changes.len(), if draws { 2 } else { 0 }, "frame {frame} at {y}");
                assert!(changes.iter().all(|(c, _)| matches!(c.step, Step::Group { effect: Effect::Transform(_), .. })));
            }
            last = commands.clone();
        }
        assert_eq!(clicked(&mut page, 30.), Some(ids[0]));
        assert_eq!(clicked(&mut page, 90.), None);
        assert_eq!(clicked(&mut page, 334.), Some(ids[2]));
    }
}

#[test]
fn an_independent_pin_keeps_its_sampled_origin_when_the_next_strip_is_ahead() {
    let (mut page, ids) = photos(true);
    let items = ids.iter().enumerate().map(|(i, &id)| {
        let start = 160. * i as f64;
        let bounds = PinBounds { start, end: start + 156., height: 36., line: 316. };
        let pose = bounds.placement(48., 2., 360., std::iter::empty());
        (id, pose.shift, pose.span, Some((bounds, pose.shift)))
    }).collect::<Vec<_>>();
    page.track_pins(&items, 48., 2.).unwrap();
    for offset in [48., 56.5, 73.] {
        assert!(page.slide_pins(offset));
        page.step(&[], &[], surface(), &mut Host).unwrap();
        let scene = page.snapshot().unwrap().display.drawing().unwrap();
        let mut pins = 0;
        for (at, command) in scene.commands.iter().enumerate() {
            let Some((pin, y)) = scene.pin_motion(at) else { continue };
            let Step::Group { effect: Effect::Transform(t), .. } = command.step else { panic!() };
            assert_eq!(y + t.ty, pin.shift(offset, 2.));
            for tick in 0..100 {
                let sample = offset + f64::from(tick) * 3.25;
                assert_eq!(pin.shift(sample, 2.), pin.placement(sample, 2., 360., std::iter::empty()).shift);
            }
            pins += 1;
        }
        assert_eq!(pins, ids.len());
    }
}

#[test]
fn a_scrolled_parent_keeps_mounted_pins_beyond_the_local_viewport() {
    let (mut page, ids) = photos(true);
    place(&mut page, &ids, 5048., 5000., 316.);
    for offset in [5048., 5060., 5108.] {
        assert!(page.slide_pins(offset));
        page.step(&[], &[], surface(), &mut Host).unwrap();
        let scene = page.snapshot().unwrap().display.drawing().unwrap();
        let mut y = Vec::new();
        for (i, command) in scene.commands.iter().enumerate() {
            if matches!(command.step, Step::Fill { .. }) {
                let shifts = scene.commands[..i].iter().filter_map(|group| match group.step {
                    Step::Group { effect: Effect::Transform(t), end } if i < end as usize => Some(t.ty),
                    _ => None,
                });
                y.push(shifts.sum::<f64>());
            }
        }
        assert_eq!(y, [5120. - offset, 5280. - offset, 316., 5480. - offset, 5640. - offset]);
    }
}

#[test]
fn each_limit_changes_hands_once_and_geometry_updates_take_effect_immediately() {
    let (mut page, ids) = photos(false);
    for reverse in [false, true] {
        let mut last = None;
        let mut hands = Vec::new();
        for step in 0..=180 {
            let y = if reverse { 300 - step } else { 120 + step } as f64;
            let writes = if step == 0 || !page.slide_pins(y) { place(&mut page, &ids, y, 0., 316.) } else { Vec::new() };
            let pins = page.pin_scroll().unwrap();
            let held = pins.fixed(ids[3]);
            if let Some(was) = last {
                let was_at = if reverse { y + 1. } else { y - 1. };
                let expected: Vec<_> = ids.iter().enumerate().filter_map(|(i, &id)| {
                    let first = 160. * i as f64 - 316.;
                    let holds = |offset| first < offset && offset < first + 120.;
                    (holds(was_at) != holds(y)).then_some(id)
                }).collect();
                assert_eq!(writes, expected);
                if was != held { hands.push(held); }
            }
            last = Some(held);
            assert!(pins.fixed_count <= 1);
            assert_eq!(pins.screen()[&ids[3]], 316_f64.clamp(480. - y, 600. - y));
        }
        assert_eq!(hands, [true, false]);
    }
    for (y, extra, line) in [(180., 0., 316.), (180., 40., 316.), (1180., 1040., 316.), (1180., 1040., 260.)] {
        place(&mut page, &ids, y, extra, line);
        let positions = page.pin_scroll().unwrap().screen();
        for (i, id) in ids.iter().enumerate() {
            let start = 160. * i as f64 + extra - y;
            assert_eq!(positions[id], line.clamp(start, start + 120.));
        }
    }
}

#[test]
fn coasting_past_stacked_headers_never_skips_a_limit_or_a_pixel_change() {
    let dates = [0., 500., 1000.].map(|start| PinBounds { start, end: start + 500., height: 20., line: 8. });
    let topic = PinBounds { start: 100., end: 1340., height: 20., line: 8. };
    for scale in [1., 1.5, 2.] {
        for direction in [-1., 1.] {
            let mut page: Option<PinScroll> = None;
            let mut active = None;
            let mut slides = 0;
            for step in 0..=1600 {
                let offset = 500. + direction * (step as f64 - 800.) / 8.;
                let pin = topic.placement(offset, scale, 300., dates.into_iter());
                let key = InstanceId(1);
                let state = (pin.held, pin.away, pin.leader, pin.span.content);
                if let Some(plan) = page.as_mut()
                    && plan.slide(offset)
                {
                    slides += 1;
                    assert_eq!(active, Some(state), "{offset}");
                    assert!((plan.screen()[&key] - pin.shift).abs() < 1e-7, "{offset}");
                } else {
                    active = Some(state);
                    page = PinScroll::plan(&[(key, pin.shift, pin.span, None)], offset, scale);
                    assert!(page.is_some());
                }
            }
            assert!(slides > 1100);
        }
    }
}
