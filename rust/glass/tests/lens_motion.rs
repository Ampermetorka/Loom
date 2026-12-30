use loom_glass::frame_grid::FrameGrid;
use loom_glass::lens_motion::{LensFlex, LensSprings, soft, spring, start_time};
use loom_glass::press::{CLOCK_STEP, Press};
use loom_glass::spring::{Spring, SpringValue};
use loom_glass::{Rect, Size};

const BIG: Size = Size::new(94.6667, 70.0);

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}

fn near(actual: f64, expected: f64, accuracy: f64) {
    assert!((actual - expected).abs() <= accuracy, "{actual} is not {expected}");
}

fn shape(flex: &LensFlex, time: f64) -> (f64, f64, f64) {
    let frame = flex.apply(rect(-50.0, -50.0, 100.0, 100.0), time);
    near(frame.mid_y(), 0.0, 1e-9);
    (frame.width / 100.0, frame.height / 100.0, frame.mid_x())
}

#[test]
fn live_motion_waits_for_its_frame_even_with_a_timer_tick() {
    let mut grid = FrameGrid::new(0.0, 0.01);
    grid.note_frame(0.01, 0.0, None, 512);
    let receipt = 0.012;
    let target = grid.target(receipt, 0);
    assert_eq!(start_time(receipt, false, Some(&grid), || Some(9.0)), None);
    grid.note_frame(target, target - grid.period, None, 512);
    assert_eq!(start_time(receipt, false, Some(&grid), || Some(9.0)), Some(target));
}

#[test]
fn replay_uses_the_receipt_and_timer_waits_for_its_first_tick() {
    let grid = FrameGrid::new(0.0, 0.01);
    assert_eq!(start_time(1.0, true, Some(&grid), || Some(3.0)), Some(1.0));
    assert_eq!(start_time(1.0, false, None, || None), None);
    assert_eq!(start_time(1.0, false, None, || Some(3.0)), Some(3.0));
}

#[test]
fn moving_by_more_than_a_point_overrides_lift_and_drop() {
    assert_eq!(spring(1.0, 0.0, 1.0), Spring::LIFT);
    assert_eq!(spring(-1.0, 1.0, 0.0), Spring::DROP);
    assert_eq!(spring(1.01, 0.0, 1.0), Spring::MOVE);
    assert_eq!(spring(-1.01, 1.0, 0.0), Spring::MOVE);
    assert_eq!(spring(0.0, 0.5, 0.5), Spring::MOVE);
}

#[test]
fn a_lens_follows_the_shapes_recorded_from_apple() {
    let centers = [248.33, 237.33, 224.85, 210.64, 196.08, 182.11, 169.29];
    let widths = [1.0, 1.0055, 1.0194, 1.0385, 1.0605, 1.0838, 1.1061];
    let heights = [1.0, 0.9926, 0.9738, 0.9479, 0.9181, 0.8867, 0.8556];
    let shifts = [0.0, -0.26, -0.93, -1.89, -3.04, -4.3, -5.55];
    let mut flex = LensFlex::default();
    for (index, center) in centers.into_iter().enumerate() {
        let time = index as f64 / 60.0;
        let (width, height, shift) = shape(&flex, time);
        near(width, widths[index], 0.0005);
        near(height, heights[index], 0.0005);
        near(shift, shifts[index], 0.02);
        flex.follow(center + shift, 111.67, BIG, true, time, 1.0 / 60.0);
    }
}

#[test]
fn the_push_past_a_limit_grows_slower_and_stops_a_third_of_the_range_beyond_it() {
    let range = (0.75, 1.15);
    assert_eq!(soft(1.1, range), 1.1);
    near(soft(100.0, range), 1.15 + 0.4 / 3.0, 1e-9);
    near(soft(-100.0, range), 0.75 - 0.4 / 3.0, 1e-9);
    assert!(soft(1.2, range) < 1.18);
}

#[test]
fn a_lens_moved_by_code_keeps_its_shape() {
    let mut flex = LensFlex::default();
    for frame in 0..30 {
        flex.follow(f64::from(frame * frame), 0.0, BIG, false, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert_eq!(shape(&flex, 0.5), (1.0, 1.0, 0.0));
    assert!(flex.is_settled(0.5));
}

#[test]
fn the_squash_dies_out_once_the_lens_stops() {
    let mut flex = LensFlex::default();
    for frame in 0..12 {
        flex.follow(f64::from(frame * 12), 140.0, BIG, true, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert!(!flex.is_settled(0.2));
    for frame in 12..150 {
        flex.follow(140.0, 140.0, BIG, frame < 30, f64::from(frame) / 60.0, 1.0 / 60.0);
    }
    assert!(flex.is_settled(2.5));
    let rest = rect(10.0, 4.0, 66.4, 40.0);
    assert_eq!(flex.apply(rest, 2.5), rest);
}

#[test]
fn a_tab_lens_takes_its_surroundings_inside_the_root() {
    let source = |lens, stretch| Press::tab_lens_source_size(lens, stretch, Size::new(402.0, 250.0), 3.0);
    let moved = Some(Size::new(97.0 / 93.0, 72.7 / 70.0));
    for (x, width) in [(224.0, 896.0), (188.0, 960.0), (302.0, 640.0), (0.5, 640.0)] {
        assert_eq!(source(rect(x, 161.6, 97.0, 72.7), moved), Size::new(width, 640.0), "{x}");
    }
    let outside = rect(900.0, 0.0, 97.0, 72.7);
    assert_eq!(source(outside, None), Press::lens_source_size(outside, 3.0));
    let wide = source(rect(152.8, 168.9, 109.1, 58.1), Some(Size::new(1.178, 0.835)));
    assert_eq!(wide, Size::new(1088.0, 512.0));
    let tall = source(rect(71.0, 156.4, 85.6, 83.3), Some(Size::new(0.921, 1.19)));
    assert_eq!(tall, Size::new(768.0, 640.0));
}

fn parts(r: Rect, progress: f64) -> [f64; 5] {
    [r.x, r.y, r.width, r.height, progress]
}

fn follows(springs: &LensSprings, expected: &[SpringValue], start: f64) {
    for step in 0..=76 {
        let time = start + f64::from(step) * 0.013;
        let shown = parts(springs.frame(time, None), springs.progress(time, None));
        let mut values: Vec<f64> = expected.iter().map(|e| e.value(time)).collect();
        values[2] = values[2].max(0.0);
        values[3] = values[3].max(0.0);
        values[4] = values[4].clamp(0.0, 1.0);
        for (a, b) in shown.iter().zip(&values) {
            near(*a, *b, 1e-9);
        }
        assert_eq!(
            springs.is_settled(time),
            expected.iter().all(|e| e.is_settled(time, 1e-3))
        );
    }
}

#[test]
fn every_part_follows_the_spring_of_the_move() {
    let still = rect(10.0, 4.0, 40.0, 20.0);
    let lifted = rect(2.0, -4.0, 56.0, 36.0);
    let moved = rect(62.0, -4.0, 56.0, 36.0);
    for (goal, progress, spring) in [(lifted, 1.0, Spring::LIFT), (moved, 1.0, Spring::MOVE)] {
        let mut springs = LensSprings::new(false);
        springs.place(still, 0.0);
        let mut expected: Vec<SpringValue> = parts(still, 0.0)
            .iter()
            .map(|&v| SpringValue::new(v, Spring::DROP))
            .collect();
        springs.move_to(goal, progress, 5.0);
        springs.start_queued(true, None, || None);
        for (e, v) in expected.iter_mut().zip(parts(goal, progress)) {
            e.retarget(v, spring, 5.0, CLOCK_STEP);
        }
        follows(&springs, &expected, 5.0);
        let next_goal = rect(goal.x + 8.0, goal.y + 8.0, goal.width - 16.0, goal.height - 16.0);
        springs.move_to(next_goal, 0.0, 5.1);
        springs.start_queued(true, None, || None);
        let center = expected[0].value(5.1) + expected[2].value(5.1) / 2.0;
        let next = if (center - (goal.x + goal.width / 2.0)).abs() > 1.0 {
            Spring::MOVE
        } else {
            Spring::DROP
        };
        for (e, v) in expected.iter_mut().zip(parts(next_goal, 0.0)) {
            e.retarget(v, next, 5.1, CLOCK_STEP);
        }
        follows(&springs, &expected, 5.1);
    }
}
