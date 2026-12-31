use crate::support::Random;
use loom_motion::{Point, Rect, modal::*};

fn parts(r: Rect) -> [f64; 4] {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
}
pub fn answer(d: [f64; 21]) -> Vec<f64> {
    let i = d[1] as usize;
    if d[0] == 7. {
        use loom_motion::{CurveKind, Preset, Size, directional_slide::DirectionalSlide, element_transition::*};
        let names = [
            "slideRight",
            "slideLeft",
            "slideTop",
            "slideBottom",
            "slideRightFade",
            "slideLeftFade",
            "slideTopFade",
            "slideBottomFade",
            "slideFade",
            "slideBottomFadeFade",
        ];
        let name = names[i % names.len()];
        let Some(slide) = DirectionalSlide::named(name) else {
            return vec![];
        };
        let size = Size { width: d[2], height: d[3] };
        let flipped = i & 16 == 0;
        let offset = slide.offset((i & 32 != 0).then_some(d[4]), size, flipped);
        let whole = slide.offset(None, size, flipped);
        let text = format!("{name}/0.2/{}", if i & 64 != 0 { "spring" } else { "easeInOut" });
        let side = Side::read(&text, |number| number.parse().ok());
        let plan = hosted(side, None, 0., i & 1 == 0, f64::INFINITY).unwrap();
        let (_, pace) = plan.slide.unwrap();
        return vec![
            offset.x,
            offset.y,
            whole.x,
            whole.y,
            plan.duration,
            matches!(pace.kind, CurveKind::Spring { .. }) as u8 as f64,
            plan.fade.map_or(-1., |curve| curve.duration),
            plan.fade.is_some_and(|curve| curve.kind == CurveKind::Preset(Preset::EaseOut)) as u8 as f64,
        ];
    }
    if d[0] == 6. {
        let a = Rect::new(d[2], d[3], d[4], d[5]);
        let b = Rect::new(d[6], d[7], d[8], d[9]);
        let opening = i & 1 == 0;
        let live = i & 2 == 0;
        let style = ModalMorphStyle {
            corner_radius: d[11],
            control_corner_radius: d[12],
            control_corners: Corners::mask(i as u8),
            border_width: 1.,
            background_alpha: None,
            has_control: true,
            shadow_opacity: 0.26,
        };
        let landing = live.then(|| Landing::new(a, Rect::new(d[13], d[14], d[15], d[16])));
        let Some(mut player) = ModalMorphPlayer::new(PlayerConfig {
            opening,
            control: a,
            modal: b,
            starting: None,
            size: b.size,
            anchor: loom_motion::Point { x: 0.5, y: 0.5 },
            style,
            landing,
            reduced: i % 9 == 1,
            keyframes: false,
        }) else {
            return vec![];
        };
        let target = Rect::new(d[17], d[18], d[19], d[20]);
        let mut result = parts(player.presented_opening_frame().unwrap_or_default()).to_vec();
        let retarget =
            player.retarget(target, loom_motion::Size { width: d[10], height: target.height() }, 0., 1., 1).is_some();
        result.extend([retarget as u8 as f64, player.content_size().width, player.content_size().height]);
        for time in [1., 1. + d[10] / 3., 3.] {
            let running = player.advance(time).is_some_and(|t| !t.completed);
            result.extend([running as u8 as f64, player.presented_opening_frame().is_some() as u8 as f64]);
            result.extend(parts(player.presented_opening_frame().unwrap_or_default()));
            if !running {
                break;
            }
        }
        let mut run = ModalMorphRun::new(opening, live);
        let generation = run.play(ModalMotion::new(a, b, opening, None, springs(opening)));
        if i.is_multiple_of(3) {
            run.cancel();
        }
        result.push(match run.stopped(generation) {
            Stop::Outdated => 0.,
            Stop::Waits => 1.,
            Stop::Finishes => 2.,
        });
        if let Some(finish) = run.finish() {
            result.extend([finish.shows_modal as u8 as f64, finish.removes_bubble as u8 as f64])
        }
        return result;
    }
    if d[0] == 4. {
        let n = (d[2] as usize).min(2048);
        let stride = n * 4 + 8;
        let mut pixels = vec![0; n * stride];
        if n > 0 {
            pixels[(n - 1) * stride + 4 * n - 1] = i as u8
        }
        let blank = is_mostly_blank(&pixels, n, n, stride, BLANK_ALPHA_THRESHOLD);
        let nodes = std::array::from_fn::<_, 3, _>(|j| ShapeNode {
            size: loom_motion::Size { width: if j == 0 { 40. } else { n as f64 }, height: 40. },
            depth: j.min(1),
            provided: (j == 2).then_some((i as f64, 3)),
            override_radius: (j == 1 && i.is_multiple_of(2)).then_some(11.),
            layer_radius: (j + 4) as f64,
        });
        let (r, mask) = control_shape(&nodes, 15, 0.7);
        return vec![blank as u8 as f64, r, mask as f64, largest_corner_radius(&nodes, 28.)];
    }
    if d[0] == 5. {
        use loom_motion::{policy::*, scheduler::Scheduler};
        let raw = d[2].to_bits() as i64;
        let pointer = SlotPointer {
            field: i & 1 != 0,
            field_scrolls: i & 2 != 0,
            presses: i & 4 != 0,
            releases: i & 8 != 0,
            blocks_scroll: i & 16 != 0,
        };
        let code = |v| match v {
            Receiver::Field => 1.,
            Receiver::Slot => 2.,
            Receiver::Next => 3.,
            Receiver::Nobody => 4.,
        };
        let mut scheduler = Scheduler::default();
        scheduler.begin_frames();
        let delivery = scheduler.deliver(i & 1 != 0, ());
        let host = scheduler.enqueue_host(i & 2 != 0, ());
        scheduler.schedule(d[3], ());
        let due = scheduler.take_due(d[4]).len();
        let ended = scheduler.end_frames();
        return vec![
            code(pointer.press()),
            code(pointer.release()),
            code(pointer.scroll()),
            kind_code(raw) as f64,
            next_mark(raw as u32) as f64,
            delivery as u8 as f64,
            host as u8 as f64,
            due as f64,
            ended.timed.len() as f64,
            ended.schedule_drain as u8 as f64,
        ];
    }
    if d[0] == 3. {
        use loom_motion::{
            effects, follow, policy, scale,
            transforms::{Affine, Matrix},
        };
        let a = Rect::new(d[2], d[3], d[4], d[5]);
        let b = Rect::new(d[6], d[7], d[8], d[9]);
        let p = Point { x: d[10], y: d[11] };
        let t = Matrix::rotation(d[12], [d[13], d[14], d[15]]).translated(d[16], d[17], d[18]).anchored(p, d[19], a);
        let mut result = t.0.to_vec();
        result.extend(t.flattened(p).0);
        result.extend(Affine([d[2], d[3], d[4], d[5], d[6], d[7]]).inverted().0);
        let f = follow::FollowGeometry { scale: a.origin, pivot: p };
        result.extend(f.turned(d[10]).0);
        if let Some(zoom) = follow::ZoomMotion::new(a, b, p, a.origin, d[11], Some(d[12]))
            && let Some((x, y, v)) = zoom.radius
        {
            result.extend(zoom.transform.0);
            result.extend([x, y, v as u8 as f64])
        }
        let scale = scale::InterfaceScale::new((i % 230) as i64, d[10], b.size);
        result.extend([scale.factor, scale.density(), scale.stroke(d[11]), scale.points(d[12])]);
        let blur = effects::blur(b.size, d[11], d[12], i.is_multiple_of(3));
        result.extend(parts(blur.gradient));
        result.extend(parts(blur.solid));
        if let Some(strip) = effects::Bend::standard(a.size).strips().nth(i % 8) {
            result.extend(strip.transform.0)
        }
        result.extend(policy::mirror(d[2], d[3], a.size, p).0);
        let (w, h) = snapshot_pixel_size(a.size, d[10]).unwrap_or_default();
        result.extend([w as f64, h as f64]);
        result.extend(parts(cg_screen_rect(a, Some(b.height()))));
        return result;
    }
    if d[0] == 2. {
        use loom_motion::pages::*;
        let g = StageGeometry { exit_x: d[6], leading: d[2], trailing: d[3], ..StageGeometry::new(d[8].abs()) };
        let incoming = PageMetrics {
            keep_left: if i.is_multiple_of(2) { 0. } else { d[4] },
            inset_left: d[5],
            full_slide: i.is_multiple_of(3),
            ..Default::default()
        };
        let outgoing = PageMetrics {
            keep_left: if i % 4 == 1 { d[7] } else { 0. },
            inset_left: d[9],
            full_slide: i % 5 == 1,
            ..Default::default()
        };
        let shift = (i.is_multiple_of(7)).then_some(d[4].abs());
        let t = g.transition(i % 3 != 1, incoming, outgoing, d[11], (i.is_multiple_of(5)).then_some(d[12]), shift);
        let plan = SwipeBackPlan::new(g, incoming, outgoing, shift);
        let f = plan.frame(d[13]);
        let mut tracker = SwipeTracker::new(d[13], 0.);
        tracker.track(d[13], 0.01);
        tracker.track(d[14], 0.02);
        let commit = tracker.should_commit(g.width, d[10], i.is_multiple_of(6), i % 2 == 1);
        return vec![
            g.slot_width(),
            g.scaled(d[10]),
            t.incoming_from,
            t.incoming_to,
            t.outgoing_from,
            t.outgoing_to,
            plan.active_rest_x,
            plan.previous_rest_x(),
            f.active_x,
            f.previous_x,
            f.active_opacity as f64,
            f.travelled,
            tracker.distance,
            tracker.velocity,
            commit as u8 as f64,
        ];
    }
    if d[0] == 1. {
        let c =
            Channel { from: d[2], to: d[3], spring: Spring::new(d[4], d[5]), tolerance: d[6], initial_velocity: d[7] };
        return vec![
            c.value(d[8]),
            c.velocity(d[8]),
            c.settling_time(),
            elapsed(d[8], d[3], d[9]),
            smoothstep(d[2], d[3], d[4]),
        ];
    }
    let rect = |k: usize| Rect::new(d[k], d[k + 1], d[k + 2], d[k + 3]);
    let (a, b) = (rect(2), rect(6));
    let opening = i & 16 == 0;
    let style = ModalMorphStyle {
        corner_radius: d[11],
        control_corner_radius: d[12],
        control_corners: Corners::mask(i as u8),
        border_width: 2.,
        background_alpha: [Some(1.), Some(0.), Some(0.5), None][i % 4],
        has_control: !i.is_multiple_of(5),
        shadow_opacity: 0.26,
    };
    let morph = Morph {
        control: a,
        content_size: b.size,
        anchor: Point { x: 0.25, y: 0.5 },
        style,
        landing: (i & 32 != 0).then(|| Landing::new(a, rect(13))),
    };
    let mut m = ModalMotion::new(a, b, opening, (i % 3 == 1).then(|| rect(17)), springs(opening));
    if opening && i % 3 == 2 {
        m = m.retargeted(rect(17), d[10] * m.duration, springs(true))
    }
    let mut result = vec![m.duration, m.playback(1.).1 as f64];
    if i != 0 {
        for t in [0., 0.125, d[10], 0.75, 1.] {
            let f = morph.frame(&m, t);
            result.extend(parts(f.rect));
            result.extend([
                f.radius,
                f.radii.bottom_left,
                f.radii.bottom_right,
                f.radii.top_right,
                f.radii.top_left,
                f.shadow_opacity,
                f.border_width,
                f.background_opacity,
                f.dim_opacity,
            ]);
            let p = f.landing_offset.unwrap_or_default();
            result.extend([
                f.control_size.width,
                f.control_size.height,
                f.control_opacity,
                f.content_position.x,
                f.content_position.y,
                f.content_scale,
                f.content_opacity,
                p.x,
                p.y,
            ]);
            let c = f.control_corners;
            result.extend([
                f.control_corner_radius,
                c.bottom_left as u8 as f64,
                c.bottom_right as u8 as f64,
                c.top_right as u8 as f64,
                c.top_left as u8 as f64,
            ]);
        }
    }
    result
}

const LIMITS: [f64; 11] =
    [0., -0., 1., -1., 100_000., 100_001., f64::MAX, -f64::MAX, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];

fn row(kind: usize, number: usize, values: &[f64]) -> [f64; 21] {
    let mut row = [0.; 21];
    (row[0], row[1]) = (kind as f64, number as f64);
    row[2..2 + values.len()].copy_from_slice(values);
    row
}

pub fn cases() -> Vec<[f64; 21]> {
    let mut random = Random::new(4044);
    let mut rows = Vec::new();
    for number in 0..384 {
        let mut place = || {
            let (x, y) = (random.between(-500., 500.), random.between(-500., 500.));
            [x, y, random.between(1., 700.), random.between(1., 700.)]
        };
        let (mut control, mut modal, viewport, target) = (place(), place(), place(), place());
        if number < 64 {
            (control, modal) = ([10., 20., 40., 30.], [100., 50., 300., 400.]);
        }
        let share = [random.share(), random.between(0., 40.), random.between(0., 30.)];
        let values = [&control[..], &modal, &share, &viewport, &target].concat();
        rows.extend([0, 2, 3, 6].map(|kind| row(kind, number, &values)));
    }
    for number in 0..768 {
        let limit = |place: usize| LIMITS[(number + place * 3) % LIMITS.len()];
        let values = [0, 1, 2].map(|i| if number < 384 { limit(i) } else { random.between(-200_000., 200_000.) });
        rows.push(row(7, number, &values));
    }
    for alpha in [0, 1, 7, 8, 9, 255] {
        rows.extend([0, 1, 8, 27, 28, 40, 2048].map(|side| row(4, alpha, &[f64::from(side)])));
    }
    for number in 0..256 {
        let raw = [i64::MIN, i64::MAX, number as i64 - 2][number.min(2)];
        let values = [f64::from_bits(raw as u64), random.share(), random.share(), random.between(-7., 7.)];
        rows.push(row(5, number, &values));
    }
    let signed = [0xFFF8_0000_0000_0000, 0x7FF8_0000_0000_1234, 0xFFF8_0000_0000_1234].map(f64::from_bits);
    let whole = [2_f64.powi(63), -2_f64.powi(63), 5e-324];
    let values =
        [&[0., -0., -1., 1.], &whole[..], &[f64::MAX, -f64::MAX, f64::NAN, f64::INFINITY], &LIMITS[9..10], &signed];
    for (number, value) in values.concat().into_iter().enumerate() {
        for place in 0..8 {
            let mut channel = [10., 50., 20.5, 0.82, 0.2, -30., 0.1, 2.];
            channel[place] = value;
            rows.push(row(1, number, &channel));
        }
    }
    rows
}
