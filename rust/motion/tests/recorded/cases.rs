use crate::support::{Clock, Random, Record, same};
use loom_motion::*;

pub fn part(name: &str) -> fn(&mut Random, &mut Record) {
    match name {
        "swipe" => swipe,
        "momentum" => momentum,
        "band" => band,
        "gesture" => gesture,
        "glide" => glide,
        "keyframes" => keyframes,
        "radial" => radial,
        "linear" => linear,
        "press" => press,
        "fire" => fire,
        _ => panic!("{name}"),
    }
}

fn size(random: &mut Random, width: f64, height: f64) -> Size {
    Size { width: random.number(1.0, width), height: random.number(1.0, height) }
}

fn springs(motion: &SwipeMotion) -> Vec<f64> {
    let own = [motion.body(), motion.surface(), motion.surface_opacity(), motion.expansion()];
    let scales = motion.buttons().iter().map(|button| &button.scale);
    let opacities = motion.buttons().iter().map(|button| &button.opacity);
    own.into_iter().chain(scales).chain(opacities).flat_map(|s| [s.value, s.velocity, s.target, s.response]).collect()
}

fn swipe_layout(random: &mut Random) -> SwipeLayout {
    let (count, icons) = (random.below(6), random.below(3));
    let buttons: Vec<ButtonLabel> = (0..count)
        .map(|_| {
            let title = size(random, 90.0, 20.0);
            if icons == 0 || icons == 1 && random.chance(2) {
                let (size, offset) = (size(random, 80.0, 80.0), random.number(-3.0, 3.0));
                return ButtonLabel { title, icon: Some(SwipeIcon { size, offset, fits: !random.chance(4) }) };
            }
            ButtonLabel { title, icon: None }
        })
        .collect();
    let frame = size(random, 800.0, 120.0);
    let line = random.number(8.0, 20.0);
    let metrics = SwipeMetrics::fitting(frame.height, &buttons, random.chance(3), line);
    let width = if random.chance(3) { 375.0 } else { frame.width };
    SwipeLayout {
        metrics,
        buttons,
        direction: if random.chance(2) { -1.0 } else { 1.0 },
        size: Size { width, height: frame.height },
        scale: random.pick(&[1.0, 2.0, 2.0, 3.0, 1.5]),
    }
}

fn show_swipe(motion: &SwipeMotion, layout: &SwipeLayout, frames: &mut Vec<ButtonFrame>, record: &mut Record) {
    record.frame();
    record.number(match motion.state() {
        SwipeState::Closed => 0.0,
        SwipeState::Dragging => 1.0,
        SwipeState::Settling { open: false } => 2.0,
        SwipeState::Settling { open: true } => 3.0,
        SwipeState::Open => 4.0,
        SwipeState::Filling => 5.0,
    });
    for flag in [motion.is_armed(), motion.wants_open(), motion.is_expanded(), motion.is_at_rest()] {
        record.flag(flag);
    }
    record.numbers(&springs(motion));
    let header = layout.frame(motion, frames);
    record.number(header.offset);
    record.rect(&header.strip);
    record.number(header.surface_opacity);
    for button in frames.iter() {
        record.rect(&button.slot);
        record.numbers(&[button.opacity, button.scale]);
        record.rect(&button.background);
        record.number(button.radius);
        record.rect(&button.icon);
        record.rect(&button.title);
        record.number(button.title_opacity);
    }
    for index in 0..2 {
        let (count, parameters) = (motion.parameters().count, motion.parameters());
        let after = SwipeGeometry::at(count + index, motion.body().value, motion.expansion().value, parameters);
        record.numbers(&[after.center, after.width, after.scale, after.opacity]);
    }
    for index in 0..frames.len() {
        record.flag(icon_plays_in(motion, index, layout, index % 2 == 0));
    }
}

fn swipe(random: &mut Random, record: &mut Record) {
    let mut layout = swipe_layout(random);
    let mut clock = Clock::new(random);
    let mut motion = SwipeMotion::default();
    let frames = &mut Vec::new();
    motion.configure(layout.parameters(random.chance(3)));
    let m = layout.metrics;
    record.numbers(&[m.scale, m.shape.width, m.shape.height, m.slot_width, m.title_width, m.icon_side]);
    record.numbers(&[m.corner_radius, m.expanded_icon_inset, m.spacing, m.edge_inset]);
    for _ in 0..1 + random.below(4) {
        let reduced = random.chance(8);
        motion.begin(if random.chance(3) { random.number(0.0, 1.0) } else { 0.0 });
        let (mut translation, mut speed) = (0.0, random.number(-1500.0, 1500.0));
        for _ in 0..random.below(50) {
            if random.chance(9) {
                speed = random.number(-3000.0, 3000.0);
            }
            let seconds = clock.tick(random);
            translation += speed * 0.01;
            if !random.chance(5) {
                let edge = if random.chance(3) { random.number(0.0, 120.0) } else { f64::MAX };
                motion.change(translation, speed, edge, reduced);
            }
            motion.advance(seconds);
            show_swipe(&motion, &layout, frames, record);
        }
        match random.below(8) {
            0 => motion.settle(random.number(0.0, 500.0), speed, true, true),
            1 => motion.settle(motion.parameters().width, 0.0, !random.chance(3), true),
            2 => motion.reset(),
            3 => {
                layout = swipe_layout(random);
                motion.configure(layout.parameters(random.chance(3)));
                record.flag(motion.end(translation, speed, false, true));
            }
            _ => {
                let cancelled = random.chance(4);
                record.flag(motion.end(translation, speed, cancelled, !random.chance(10)));
            }
        }
        for _ in 0..if random.chance(3) { random.below(30) } else { 500 } {
            if motion.is_at_rest() {
                break;
            }
            motion.advance(clock.tick(random));
            show_swipe(&motion, &layout, frames, record);
        }
    }
    for _ in 0..600 {
        if motion.is_at_rest() {
            break;
        }
        motion.advance(1.0 / 60.0);
    }
    motion.advance(1.0 / 120.0);
    let (still, state) = (springs(&motion), motion.state());
    for _ in 0..4 {
        motion.advance(clock.tick(random));
    }
    show_swipe(&motion, &layout, frames, record);
    record.rest(motion.is_at_rest() && motion.state() == state && same(&springs(&motion), &still));
}

fn momentum(random: &mut Random, record: &mut Record) {
    let clip_height = random.number(50.0, 900.0);
    let document_height = match random.below(10) {
        0 | 1 => random.number(0.0, 900.0),
        2 | 3 => random.number(40_000.0, 400_000.0),
        _ => random.number(900.0, 40_000.0),
    };
    let top = if random.chance(4) { random.number(-500.0, 500.0) } else { 0.0 };
    let origin = if random.chance(5) {
        random.number(-200.0, 0.0)
    } else {
        let room = document_height - clip_height;
        random.number(0.0, if room >= 1.0 { room } else { 1.0 })
    };
    let model = Momentum::new(MomentumInput {
        origin: if random.chance(3) { origin.round() } else { origin },
        velocity: match random.below(12) {
            0 => 0.0,
            1..=3 => random.number(-80.0, 80.0),
            4 | 5 => random.number(-90_000.0, 90_000.0),
            _ => random.number(-9000.0, 9000.0),
        },
        document_height,
        clip_height,
        constrained_min_origin: if random.chance(4) { random.number(-50.0, 50.0) } else { top },
        document_origin: top,
        tolerance: random.pick(&[0.5, 1.0, 1.0 / 3.0, 0.0]),
        deceleration_rate: if random.chance(6) { random.number(1.0, 5000.0) } else { 0.0 },
        rounds_to_points: !random.chance(5),
    });
    record.numbers(&[model.input().velocity, model.input().deceleration_rate, model.destination()]);
    record.numbers(&[model.duration_until_stop(), model.free_flight_duration(), model.free_flight_displacement()]);
    record.maybe(model.duration_until_rubber_band());
    let mut clock = Clock::new(random);
    let (start, mut left) = (clock.now, 6);
    for _ in 0..500 {
        if left == 0 {
            break;
        }
        let time = clock.now - start;
        record.frame();
        record.numbers(&[model.position(time), model.moving_position(time), model.speed(time), model.velocity(time)]);
        record.flag(model.is_rubber_banding(time));
        if model.duration_until_stop().is_nan() || time >= model.duration_until_stop() {
            left -= 1;
        }
        clock.tick(random);
    }
    let (elapsed, stop) = (clock.now - start, model.duration_until_stop());
    let late = if stop >= elapsed { stop } else { elapsed } + 1e6;
    record.rest(same(&[model.position(late)], &[model.destination()]));
}

fn band_geometry(random: &mut Random) -> BandGeometry {
    let clip_height = random.number(0.0, 900.0);
    if random.chance(3) {
        let low = if random.chance(2) { 0.0 } else { random.number(-300.0, 100.0) };
        return BandGeometry::between(low, random.number(0.0, 5000.0), clip_height);
    }
    BandGeometry {
        document_origin: if random.chance(2) { 0.0 } else { random.number(-300.0, 300.0) },
        document_height: random.number(0.0, 6000.0),
        clip_height,
        constrained_origin: if random.chance(2) { 0.0 } else { random.number(-100.0, 100.0) },
    }
}

fn band(random: &mut Random, record: &mut Record) {
    let geometry = band_geometry(random);
    let mut model = RubberBand::new(geometry, if random.chance(3) { 0.0 } else { random.number(-100.0, 5000.0) });
    model.coefficient = if random.chance(5) { random.number(-0.1, 1.0) } else { 0.075 };
    model.points_per_pixel = random.pick(&[0.5, 1.0, 1.0 / 3.0, 0.5]);
    let mut speed = random.number(-40.0, 40.0);
    for _ in 0..20 + random.below(180) {
        record.frame();
        if random.chance(15) {
            speed = random.number(-60.0, 60.0);
        }
        if random.chance(30) {
            speed = 0.0;
        }
        match random.below(40) {
            0 => model.set_position(random.number(-100.0, 5000.0)),
            1 => model.reset(),
            2 => model.geometry = band_geometry(random),
            3..14 => {
                let sideways = if random.chance(2) { 0.0 } else { speed };
                record.flag(model.synchronize(model.position(), model.geometry, [sideways, speed], speed * 60.0));
            }
            _ => model.add_delta(if random.chance(2) { speed.round() } else { speed }, speed * 120.0),
        }
        record.numbers(&[model.position(), model.overflow(), model.filtered_delta(), model.filtered_velocity()]);
        record.number(model.stretch());
        record.flag(model.is_stretched());
    }
    let still = model.position();
    let moves = (0..4).filter(|_| model.synchronize(still, model.geometry, [0.0, 0.0], 0.0)).count();
    record.rest(moves == 0 && same(&[model.position()], &[still]));
}

fn gesture(random: &mut Random, record: &mut Record) {
    let mode = AxisMode::from_number(random.below(5) as i64).unwrap();
    let mut clock = Clock::new(random);
    let geometry = band_geometry(random);
    let origin = random.number(-20.0, 3000.0);
    let first = [random.number(-9.0, 9.0), random.number(-9.0, 9.0)];
    let mut band = RubberBand::new(geometry, origin);
    band.points_per_pixel = random.pick(&[0.5, 1.0]);
    let mut loose = GestureVelocity::new(first, clock.now, mode);
    let mut model = TrackpadGesture::new(loose, band);
    loose.coalesces_deltas = false;
    let mut filter = AxisFilter::new(mode);
    let mut speed = [random.number(-20.0, 20.0), random.number(-60.0, 60.0)];
    let kinds = [
        Phase::NONE,
        Phase::BEGAN,
        Phase::STATIONARY,
        Phase::CHANGED,
        Phase::ENDED,
        Phase::CANCELLED,
        Phase::MAY_BEGIN,
        Phase(Phase::BEGAN.0 | Phase::CHANGED.0),
    ];
    let mut script = vec![1];
    for _ in 0..1 + random.below(3) {
        script.extend(vec![3; random.below(40)]);
        script.push(if random.chance(3) { 3 } else { 4 });
        script.extend(vec![13; random.below(30)]);
        script.extend([14, random.below(8), 1]);
    }
    for step in script {
        record.frame();
        if random.chance(9) {
            speed = [random.number(-20.0, 20.0), random.number(-60.0, 60.0)];
        }
        for _ in 0..[1, 1, 1, 0, 2][random.below(5)] {
            let time = clock.now + random.between(0.0, 0.004);
            let is_momentum = step >= 10;
            let event = ScrollEvent {
                accelerated: [speed[0], if random.chance(4) { speed[1].round() } else { speed[1] }],
                unaccelerated: [speed[0] / 2.0, speed[1] / 2.0],
                timestamp: time,
                phase: if is_momentum { Phase::NONE } else { kinds[step % 10] },
                momentum_phase: if is_momentum { kinds[step % 10] } else { Phase::NONE },
                scroll_count: random.below(5) as i64,
            };
            if is_momentum && random.chance(2) {
                model.observe_momentum(&event);
            } else {
                model.receive(&event);
            }
            loose.monitor(&event);
            record.numbers(&filter.filter(speed, time));
            record.numbers(&filter.velocity());
            record.numbers(&loose.pending());
            record.numbers(&loose.velocity());
        }
        if random.chance(20) {
            model.move_origin(random.number(-20.0, 3000.0));
        }
        if random.chance(30) {
            model.geometry = band_geometry(random);
        }
        if random.chance(30) {
            record.flag(filter.reset_if_out_of_date(clock.now));
        }
        record.flag(model.momentum_end_freezes_glide(random.number(-20.0, 3000.0)));
        record.flag(model.monitor().delta_is_accelerated());
        let tick = model.synchronize();
        record.numbers(&tick.consumed.delta);
        record.numbers(&tick.consumed.velocity);
        record.numbers(&[tick.filtered_delta, tick.filtered_velocity, tick.origin, tick.release_velocity]);
        record.flag(tick.is_stretched);
        record.flag(tick.applied);
        clock.tick(random);
    }
    let (origin, velocity) = model.lift();
    record.numbers(&[origin, velocity]);
    let moves = (0..4).filter(|_| model.synchronize().applied).count();
    record.rest(moves == 0 && same(&[model.origin()], &[origin]));
}

fn show_plan(plan: &GlidePlan, record: &mut Record) {
    record.numbers(&[plan.anchor_time(), plan.anchor(), plan.finish(), plan.rest()]);
    record.maybe(plan.bounce_time());
    record.numbers(&[plan.frames().phase(), plan.frames().period()]);
}

fn show_keys(plan: &GlidePlan, time: f64, limit: Option<f64>, samples: &mut GlideSamples, record: &mut Record) {
    let is_long = limit.is_none() && plan.finish() - time >= 60.0;
    if is_long {
        record.shorten();
    }
    plan.samples(time, if is_long { Some(time + 60.0) } else { limit }, samples);
    record.count(samples.times.len());
    record.numbers(&samples.times);
    record.numbers(&samples.offsets);
}

fn glide(random: &mut Random, record: &mut Record) {
    let mut clock = Clock::new(random);
    let mut furthest = if random.chance(6) { random.number(-10.0, 50.0) } else { random.number(50.0, 20_000.0) };
    let (bounces_at_start, bounces_at_end) = (random.chance(2), random.chance(2));
    let anchor = if random.chance(5) {
        random.number(-150.0, 0.0)
    } else {
        random.number(0.0, if furthest >= 1.0 { furthest } else { 1.0 })
    };
    let start = clock.now;
    let frames = random.chance(2).then(|| {
        GlideFrames::new(start - random.between(0.0, 1.0), random.pick(&[1.0 / 60.0, 1.0 / 120.0, 0.0, 1.0 / 144.0]))
    });
    let anchor = if random.chance(2) { anchor.round() } else { anchor };
    let velocity = random.number(-9000.0, 9000.0);
    let edges = Edges { furthest, length: random.number(50.0, 900.0), bounces_at_start, bounces_at_end };
    let mut plan = GlidePlan::new(start, anchor, velocity, edges, random.pick(&[1.0, 2.0, 3.0, 0.0]), frames);
    let samples = &mut GlideSamples::default();
    show_plan(&plan, record);
    show_keys(&plan, start, None, samples, record);
    let mut left = 5;
    for _ in 0..500 {
        if left == 0 {
            break;
        }
        record.frame();
        let time = clock.now;
        record.numbers(&[plan.offset(time), plan.speed(time)]);
        record.flag(plan.is_bouncing(time));
        record.number(plan.momentum_end_sample_time(time));
        if random.chance(25) {
            record.number(plan.time_reaching(random.number(0.0, 20_000.0)));
        }
        if random.chance(60) {
            let limit = if random.chance(2) { None } else { Some(time + random.between(0.0, 0.5)) };
            show_keys(&plan, time, limit, samples, record);
            let aligned = plan.frames().frame(plan.frames().nearest_index(time)) - plan.frames().period() / 2.0;
            show_keys(&plan, aligned, limit, samples, record);
        }
        if random.chance(80) {
            let moved = random.number(-300.0, 300.0);
            furthest += moved;
            plan = plan.translated(moved, furthest);
            show_plan(&plan, record);
        }
        if time >= plan.finish() {
            left -= 1;
        }
        clock.tick(random);
    }
    let is_still = [clock.now, clock.now + 1.0, clock.now + 1e6].into_iter().all(|time| {
        let time = if plan.finish() >= time { plan.finish() } else { time };
        same(&[plan.offset(time), plan.speed(time)], &[plan.rest(), 0.0])
    });
    record.rest(plan.finish().is_finite() && is_still);
}

fn timing(random: &mut Random) -> Timing {
    match random.below(9) {
        0 => Timing::named("linear"),
        1 => Timing::named("easeIn"),
        2 => Timing::named("easeOut"),
        3 => Timing::named("easeInOut"),
        4 => Timing::named("default"),
        5 => Timing::named("unknown"),
        6 => Timing::Bezier([1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0]),
        _ => Timing::Bezier(bezier_points(random)),
    }
}

fn bezier_points(random: &mut Random) -> [f64; 4] {
    [random.between(0.0, 1.0), random.number(-1.0, 2.0), random.between(0.0, 1.0), random.number(-1.0, 2.0)]
}

fn keyframes(random: &mut Random, record: &mut Record) {
    let mut options = KeyframeOptions::default();
    let count = if random.chance(6) {
        20 + random.below(200)
    } else if random.chance(20) {
        0
    } else {
        1 + random.below(8)
    };
    if !random.chance(3) {
        let length = if random.chance(8) { count + 1 } else { count };
        let mut times: Vec<f64> = (0..length)
            .map(|_| if random.chance(6) { random.pick(&[0.0, 0.5, 1.0]) } else { random.number(0.0, 1.0) })
            .collect();
        if !random.chance(6) && times.iter().all(|time| !time.is_nan()) {
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        }
        options.times = Some(times);
    }
    options.duration = random.number(0.05, 4.0);
    options.repeat_count = random.pick(&[0.0, 1.0, 2.5, 3.0, f64::INFINITY]) as f32;
    options.autoreverse = random.chance(3);
    options.delay = if random.chance(2) { 0.0 } else { random.number(0.0, 1.0) };
    options.offset = if random.chance(2) { 0.0 } else { random.number(0.0, 3.0) };
    options.timing = timing(random);
    if random.chance(2) {
        options.curves = (0..random.below(6)).map(|_| timing(random)).collect();
    }
    let mut clock = Clock::new(random);
    if random.chance(3) {
        options.since = Some(clock.now - random.between(-0.5, 3.0));
    }
    options.is_global = random.chance(4);
    let mut found = Vec::new();
    for name in ["x", "opacity", "blur", "lineWidth", "strokeEnd", "lineDashPhase"] {
        if random.chance(2) {
            let length = if random.chance(8) { count + 2 } else { count };
            let values: Vec<f64> =
                (0..length).map(|_| if random.chance(3) { 5.0 } else { random.number(-300.0, 300.0) }).collect();
            found.push((name, values, random.chance(3).then(|| timing(random))));
        }
    }
    let matrices = random.chance(8).then_some(count);
    let blur = random.pick(&[200.0, 30.0]);
    let tracks: Vec<(Vec<f64>, Segments)> = found
        .into_iter()
        .filter(|(name, values, _)| !values.is_empty() && !folds_offset(name, values.len(), matrices))
        .map(|(name, values, own)| {
            let property = Property::named(name);
            let segments = Segments::new(values.len(), &options, own);
            (values.into_iter().map(|value| property.played(value, blur)).collect(), segments)
        })
        .collect();
    let shift = random.between(-1.0, 1.0);
    let media_offset = if random.chance(2) { 0.0 } else { shift };
    let timer = KeyframeClock::new(&options, clock.now, media_offset, |time| time - shift);
    record.numbers(&[timer.end(), timer.duration()]);
    record.count(tracks.len());
    let since = clock.now;
    let timeline = KeyframeTimeline {
        from: random.number(0.0, 1.0),
        to: random.number(1.0, 3.0),
        duration: random.number(0.1, 2.0),
        curve: timing(random),
    };
    let mut ended = 0;
    for _ in 0..150 {
        if ended == 4 {
            break;
        }
        record.frame();
        let progress = timer.progress(clock.now);
        record.maybe(progress);
        record.number(timer.elapsed(clock.now));
        record.maybe(timer.wait(0.75, clock.now));
        let warp = KeyframeWarp::new(&timeline, since, timer.duration(), clock.now);
        record.maybe(warp.map(|warp| warp.progress()));
        for (values, segments) in &tracks {
            let track = Track { values, segments };
            record.number(track.value(progress.unwrap_or(1.0)));
            record.maybe(track.rest(progress.unwrap_or(1.0)));
            if let Some(warp) = &warp {
                record.number(track.warped_value(warp));
            }
        }
        if progress.is_none() {
            ended += 1;
        }
        clock.tick(random);
    }
    if timer.end() == f64::INFINITY {
        record.endless();
    } else {
        let last = if timer.end() >= clock.now { timer.end() } else { clock.now };
        record.rest((1..=5).all(|step| timer.progress(last + f64::from(step * step)).is_none()));
    }
}

fn show_content(content: Content, record: &mut Record) {
    match content {
        Content::Morph { value, stem } => {
            record.numbers(&[-1.0, value]);
            record.flag(stem);
        }
        Content::Glyph(glyph) => record.number(match glyph {
            Glyph::None => 0.0,
            Glyph::Remote => 1.0,
            Glyph::Fetching => 2.0,
            Glyph::Impossible => 3.0,
            Glyph::Play => 4.0,
            Glyph::Success => 5.0,
            Glyph::Icon(name) => 10.0 + f64::from(name),
        }),
    }
}

fn show_body(body: &BodyKey, record: &mut Record) {
    show_content(body.content, record);
    record.numbers(&[body.alpha, body.scale, body.old_alpha, body.old_scale]);
    record.maybe(body.flow);
    if let Some(old) = body.old {
        show_content(old, record);
    }
}

fn show_frame(frame: &Frame, record: &mut Record) {
    record.numbers(&[frame.time, frame.ring_alpha, frame.progress]);
    record.flag(frame.is_rotating);
    record.numbers(&[frame.rotation_begin, frame.rotation_from]);
    show_body(&frame.shown_body(), record);
    show_body(&frame.body, record);
    record.numbers(&[frame.ring().alpha, frame.ring().progress]);
}

fn shape(model: &mut RadialProgress, random: &mut Random) {
    model.diameter = if random.chance(3) { 40.0 } else { random.number(16.0, 80.0) };
    model.line_width = random.number(1.0, 4.0);
    model.twist = !random.chance(4);
    model.clockwise = !random.chance(5);
    model.has_cancel_icon = random.chance(6);
    model.finishes_ring_fade = random.chance(3);
    model.scale = random.pick(&[1.0, 2.0, 3.0]);
}

fn radial(random: &mut Random, record: &mut Record) {
    let (mut model, mut clock, mut spinning) = (RadialProgress::default(), Clock::new(random), SpinState::default());
    shape(&mut model, random);
    let names = ["none", "download", "cancel", "impossible", "play", "done", "icon", "icon"];
    for _ in 0..2 + random.below(8) {
        if random.chance(10) {
            shape(&mut model, random);
        }
        let name = if random.chance(2) { names[1 + random.below(2)] } else { names[random.below(8)] };
        let glyph = Glyph::named(name, Some(random.below(3) as u32));
        let state = RadialState { glyph, progress: random.number(0.0, 1.0), force: random.chance(6) };
        let animated = !random.chance(5);
        model.set(state, animated, clock.now, random.chance(8));
        let frames = model.frames(clock.now);
        record.count(frames.len());
        record.number(model.horizon());
        for frame in frames.iter() {
            show_frame(frame, record);
        }
        let spin = Spin::new(&frames);
        record.maybe(spin.map(|spin| spin.begin));
        record.maybe(spin.map(|spin| spin.from));
        record.maybe(spin.map(|spin| spin.duration));
        record.maybe(spin.map(|spin| spin.angle(clock.now + 0.7)));
        record.number(match spinning.change(spin, random.chance(2)) {
            SpinChange::Keep => 0.0,
            SpinChange::Stop => 1.0,
            SpinChange::Turn(_) => 2.0,
        });
        for _ in 0..if random.chance(2) { random.below(15) } else { 100 } {
            if !model.is_animating() {
                break;
            }
            clock.tick(random);
            record.frame();
            show_frame(&model.frame(clock.now), record);
            model.advance(clock.now);
            let frame = Frame::new(&model, clock.now);
            show_frame(&frame, record);
            record.numbers(&[model.morph(), model.flow_value(), model.ring().target_progress]);
            record.maybe(model.rotation_start());
            let (cutout, masked) = (random.chance(2), random.chance(2));
            match RingPicture::new(frame.ring(), cutout, masked, !model.is_animating()) {
                RingPicture::Arc { ring, opacity } => record.numbers(&[0.0, ring.alpha, ring.progress, opacity]),
                RingPicture::Cut(ring) => record.numbers(&[1.0, ring.alpha, ring.progress]),
                RingPicture::Uncut => record.number(2.0),
                RingPicture::Unchanged => record.number(3.0),
            }
        }
    }
    if random.chance(4) {
        let mut cache = FlowCache::default();
        let path = cache.path(model.diameter, model.ring_center(), model.ring_radius());
        let measure = &path.measure;
        record.numbers(&[path.total(), measure.entry_distance, measure.entry_angle, measure.stem_length]);
        record.number(measure.handoff_progress());
        for point in &path.points {
            record.point(*point);
        }
        record.numbers(&path.distances);
    }
    if model.is_animating() {
        let end = model.horizon();
        clock.now = if end >= clock.now { end } else { clock.now };
        model.advance(clock.now);
        show_frame(&Frame::new(&model, clock.now), record);
    }
    let still = |time: f64| {
        let frame = model.frame(time);
        let body = frame.body;
        let count = model.frames(time).len() as f64;
        let turn = [frame.rotation_begin, frame.rotation_from, count, model.horizon()];
        [[frame.ring_alpha, frame.progress, body.alpha, body.scale], turn].concat()
    };
    let now = still(clock.now);
    record.rest(!model.is_animating() && same(&now, &still(clock.now + 1.0)) && same(&now, &still(clock.now + 1e6)));
}

fn curve(random: &mut Random) -> Curve {
    let duration = random.number(0.05, 0.8);
    let delay = if random.chance(2) { 0.0 } else { random.number(0.0, 0.3) };
    match random.below(5) {
        0 => {
            let names = ["linear", "easeIn", "easeOut", "easeInOut", "default", "other"];
            Curve::named(names[random.below(6)], duration, delay)
        }
        1 => Curve::new(CurveKind::Bezier(bezier_points(random)), duration, delay),
        2 => {
            let kind = CurveKind::Spring {
                mass: random.number(0.5, 3.0),
                stiffness: random.number(10.0, 900.0),
                damping: random.number(1.0, 90.0),
                spring_duration: if random.chance(2) { 0.0 } else { random.number(0.1, 2.0) },
            };
            Curve::new(kind, duration, delay)
        }
        _ => Curve::spring(random.number(0.1, 0.9), random.number(-0.5, 0.9), delay),
    }
}

fn show_parts(parts: &LinearParts, record: &mut Record) {
    record.rect(&parts.container);
    record.rect(&parts.fetching);
    record.maybe_rect(parts.preview.as_ref());
    record.rect(&parts.progress);
    record.maybe_rect(parts.scrubber.as_ref());
}

fn places(parts: &LinearParts) -> [f64; 3] {
    let scrubber = parts.scrubber.unwrap_or(Rect::ZERO).origin;
    [parts.progress.size.width, scrubber.x, scrubber.y]
}

fn linear_geometry(random: &mut Random) -> LinearGeometry {
    let options = LinearOptions {
        align: [Align::Bottom, Align::Center, Align::Top][random.below(3)],
        round: random.chance(2),
        radius: random.chance(3).then(|| random.number(0.0, 9.0)),
        minimum: random.chance(3),
        fetching: random.number(0.0, 1.0),
        preview: random.chance(3).then(|| random.number(0.0, 1.0)),
        scrub_uses_control_width: random.chance(3),
        ranges: (0..random.below(4))
            .map(|_| {
                let start = random.between(0.0, 1.0);
                Range { start, end: start + random.between(0.0, 0.5) }
            })
            .collect(),
    };
    LinearGeometry {
        options,
        height: if random.chance(2) { 4.0 } else { random.number(1.0, 20.0) },
        insets: Insets { leading: random.number(0.0, 20.0), trailing: random.number(0.0, 20.0), ..Insets::default() },
    }
}

fn linear(random: &mut Random, record: &mut Record) {
    let mut clock = Clock::new(random);
    let mut geometry = linear_geometry(random);
    let scale = random.pick(&[1.0, 2.0, 3.0, 0.5]);
    let origin = Point { x: random.number(-20.0, 20.0), y: 0.0 };
    let mut bounds = Rect { origin, size: size(random, 600.0, 50.0) };
    let knob = if random.chance(3) { None } else { Some(size(random, 20.0, 20.0)) };
    let parts = |geometry: &LinearGeometry, bounds: &Rect, value: f64, record: &mut Record| {
        let parts = geometry.parts(value, bounds, scale, knob);
        show_parts(&parts, record);
        for range in geometry.visible_ranges(value) {
            record.rect(&geometry.range_frame(range, &parts.container, scale));
        }
        record.numbers(&[geometry.radius(), geometry.progress_radius()]);
        parts
    };
    let mut value = random.number(0.0, 1.0);
    let mut end = parts(&geometry, &bounds, value, record);
    let mut glide: Option<LinearGlide> = None;
    for _ in 0..1 + random.below(4) {
        let before = value;
        value = random.number(0.0, 1.0);
        if random.chance(8) {
            bounds.size.width = random.number(1.0, 600.0);
        }
        if random.chance(8) {
            geometry = linear_geometry(random);
        }
        let shown = glide.map_or(end, |glide| glide.place(end, clock.now));
        end = parts(&geometry, &bounds, value, record);
        record.flag(geometry.keeps_playback_layout(before, value));
        let x = random.number(-30.0, 600.0);
        record.numbers(&[geometry.fraction(x, &bounds, scale), geometry.scrub_fraction(x, &bounds, scale)]);
        let from = if random.chance(12) { None } else { Some(&shown) };
        let curve = if random.chance(12) { None } else { Some(curve(random)) };
        glide = LinearGlide::new(from, &end, curve, clock.now);
        record.flag(glide.is_some());
        for _ in 0..if random.chance(2) { random.below(20) } else { 200 } {
            let Some(moving) = glide else { break };
            record.frame();
            show_parts(&moving.place(end, clock.now), record);
            record.flag(moving.is_over(clock.now));
            if moving.is_over(clock.now) {
                let (next, late) = (clock.now + 1.0, clock.now + 1e6);
                let is_still = same(&places(&moving.place(end, next)), &places(&moving.place(end, late)));
                record.rest(is_still && moving.is_over(next) && moving.is_over(late));
                glide = None;
            }
            clock.tick(random);
        }
        if let Some(moving) = glide {
            let (late, later) = (clock.now + 1e5, clock.now + 1e6);
            let is_still = same(&places(&moving.place(end, late)), &places(&moving.place(end, later)));
            record.rest(is_still && moving.is_over(late) && moving.is_over(later));
        }
    }
    play(random, record, &mut clock, &end);
}

fn play(random: &mut Random, record: &mut Record, clock: &mut Clock, end: &LinearParts) {
    let mut run = LinearPlayback::default();
    let mut source = Playback {
        duration: random.number(1.0, 20.0),
        begin: if random.chance(2) { None } else { Some(clock.now - random.between(0.0, 5.0)) },
        offset: random.number(0.0, 5.0),
        speed: random.pick(&[1.0, 1.0, 2.0, 0.0, -1.0, 0.5]) as f32,
        seek: None,
    };
    for _ in 0..60 {
        record.frame();
        if random.chance(12) {
            source.offset = random.number(0.0, 5.0);
        }
        if random.chance(20) {
            source.speed = random.pick(&[1.0, 2.0, 0.0, -1.0, f64::INFINITY, f64::NAN]) as f32;
        }
        if random.chance(20) {
            source.begin = if random.chance(3) { None } else { Some(clock.now + random.between(-3.0, 1.0)) };
        }
        if random.chance(20) {
            source.seek = Some(random.below(4) as i64);
        }
        if random.chance(40) {
            run.reposition();
        }
        let width = if random.chance(20) { 100.0 } else { 200.0 };
        let scrubber = end.scrubber.unwrap_or(Rect::ZERO);
        match run.apply(&source, clock.now, width, scrubber, !random.chance(4)) {
            LinearStep::Keep => record.number(0.0),
            LinearStep::Finish => record.number(1.0),
            LinearStep::Start(run) => {
                record.numbers(&[2.0, run.duration]);
                record.maybe(run.begin);
                record.numbers(&[run.offset, f64::from(run.speed), run.seek.unwrap_or(-1) as f64]);
            }
        }
        let fraction = run.fraction(clock.now);
        record.number(fraction);
        record.maybe(run.wait(clock.now, 400.0));
        record.flag(run.is_running(clock.now));
        record.flag(run.is_playing());
        show_parts(&end.played(fraction), record);
        if random.chance(8) {
            clock.now += random.between(0.0, 4.0);
        }
        clock.tick(random);
    }
    if run.is_playing() && source.speed <= 0.0 {
        record.endless();
    }
    let late = clock.now + 1e8;
    record.rest((source.speed <= 0.0 || !run.is_running(late)) && run.wait(late, 400.0).is_none());
}

fn press(random: &mut Random, record: &mut Record) {
    let mut clock = Clock::new(random);
    let target = random.number(0.5, 1.0);
    let size = size(random, 300.0, 90.0);
    let anchor = Point { x: random.pick(&[0.0, 0.5, 1.0]), y: random.pick(&[0.0, 0.5, 1.0]) };
    let (mut shown, mut is_down) = (None, false);
    let mut wave = RippleWave { reach: random.number(1.0, 400.0), start: clock.now, end: None };
    for _ in 0..1 + random.below(6) {
        let pressed = if random.chance(6) { is_down } else { !is_down };
        let still = random.chance(8);
        let current = if random.chance(3) { None } else { shown };
        let scale = PressScale::new(target, pressed, is_down, current, still);
        record.flag(scale.is_some());
        let start = clock.now;
        let to = if pressed { random.number(0.2, 0.99) } else { 1.0 };
        let fade = PressFade { from: shown.unwrap_or(1.0), to, start };
        if random.chance(3) {
            wave = RippleWave { reach: random.number(1.0, 400.0), start, end: None };
        }
        if random.chance(3) {
            wave.end = Some(start);
        }
        if let Some(scale) = scale {
            is_down = pressed;
            for shown in scale.transforms(size, anchor, random.pick(&[1.0, 2.0, 3.0])) {
                record.numbers(&[shown.scale, shown.scale, shown.tx, shown.ty]);
            }
        }
        for _ in 0..random.below(50) {
            record.frame();
            let elapsed = clock.now - start;
            if let Some(scale) = scale {
                shown = Some(scale.value(elapsed));
                record.maybe(shown);
                record.flag(scale.is_moving(elapsed));
            }
            record.numbers(&[fade.opacity(clock.now, false), fade.opacity(clock.now, true)]);
            record.flag(fade.is_running(clock.now, false));
            record.numbers(&[fade.duration(), wave.radius(clock.now), wave.opacity(clock.now)]);
            record.flag(wave.is_moving(clock.now));
            record.number(press_remaining(elapsed));
            clock.tick(random);
        }
        let is_still = [1.0, 2.0, 1e6].into_iter().all(|late| {
            let time = start + late;
            !fade.is_running(time, false)
                && same(&[fade.opacity(time, false)], &[fade.to])
                && scale.is_none_or(|scale| {
                    !scale.is_moving(time - start) && same(&[scale.value(time - start)], &[scale.to])
                })
        });
        record.rest(is_still);
    }
}

fn fire(random: &mut Random, record: &mut Record) {
    let mut clock = Clock::new(random);
    let mut state = FireTimer::default();
    let size = size(random, 80.0, 80.0);
    let line = random.number(1.0, 4.0);
    let geometry = FireTimerGeometry::new(size, line);
    record.number(geometry.side);
    record.point(geometry.origin);
    record.number(geometry.radius);
    record.point(geometry.center());
    record.number(spark_diameter(line));
    let colors = (0..random.below(5))
        .map(|_| if random.chance(9) { None } else { Some([(); 4].map(|()| random.share())) })
        .collect();
    let blend = FireTimerBlend::new(colors);
    record.numbers(&[blend.per_second_step(), blend.redraw_step()]);
    let mut timeout = random.number(0.5, 12.0);
    let mut deadline = clock.now + random.number(0.0, 12.0);
    let (mut paused, mut sparks) = (false, Vec::new());
    for frame in 0..40 + random.below(160) {
        record.frame();
        if frame == 0 || random.chance(40) {
            if random.chance(3) {
                paused = !paused;
            }
            if random.chance(3) {
                deadline = clock.now + random.number(0.0, 12.0);
            }
            if random.chance(6) {
                timeout = random.number(0.5, 12.0);
            }
            record.flag(state.set(deadline, timeout, paused, random.chance(9), clock.now));
        }
        let (remaining, wall) = (state.remaining(clock.now), clock.now + 0.25);
        record.flag(state.is_timed());
        record.flag(state.is_counting());
        record.number(remaining);
        record.maybe(state.due(clock.now, true));
        let events = state.events(clock.now, !random.chance(6));
        for (_, number) in [(events.half, 1.0), (events.timeout, 2.0)].into_iter().filter(|(sent, _)| *sent) {
            record.number(number);
        }
        let pace = PaceInput {
            remaining,
            timeout,
            radius: geometry.radius,
            scale: 2.0,
            wall,
            color_count: blend.count(),
            per_second_step: blend.redraw_step(),
        };
        record.maybe(fire_delay(&pace));
        let share = fire_share(remaining, timeout);
        let angle = fire_angle(share);
        record.numbers(&[share, angle, fire_longitude(angle)]);
        record.point(geometry.head(angle));
        let progress = FireTimerBlend::progress(deadline, timeout, wall);
        record.maybe(progress);
        let place = if random.chance(2) { progress.unwrap_or(0.0) } else { random.number(-0.5, 1.5) };
        let (index, color) = blend.at(place);
        record.count(index);
        record.numbers(color.as_ref().map_or(&[], |color| &color[..]));
        loom_motion::sparks(&geometry, timeout, remaining, &mut sparks);
        record.count(sparks.len());
        for spark in &sparks {
            record.point(spark.position);
            record.number(spark.opacity);
        }
        clock.tick(random);
    }
    if !state.is_counting() || paused {
        record.endless();
        return;
    }
    let late = clock.now + 1e5;
    state.events(late, true);
    let is_still = [0.0, 1.0, 1e6].into_iter().all(|more| {
        let remaining = state.remaining(late + more);
        let pace = PaceInput {
            remaining,
            timeout,
            radius: geometry.radius,
            scale: 2.0,
            wall: late,
            color_count: blend.count(),
            per_second_step: 1.0,
        };
        loom_motion::sparks(&geometry, timeout, remaining, &mut sparks);
        state.due(late + more, true).is_none()
            && state.events(late + more, true) == FireTimerEvents::default()
            && fire_delay(&pace).is_none()
            && sparks.is_empty()
    });
    record.rest(is_still);
}
