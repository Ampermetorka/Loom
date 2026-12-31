use crate::page::{compile, read};
use loom_motion::transforms::Matrix;
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    model::Trust,
    session::{Event, Session},
};
use std::f64::consts::FRAC_PI_2;

const SOURCE: [f64; 4] = [40.0, 330.0, 120.0, 36.0];
const CARD: [f64; 4] = [0.0, 0.0, 340.0, 200.0];
const HALF_WIDTH: f64 = CARD[2] / 2.0;
const HALF_HEIGHT: f64 = CARD[3] / 2.0;
const CORNERS: [[f64; 2]; 4] = [
    [-HALF_WIDTH, -HALF_HEIGHT],
    [HALF_WIDTH, -HALF_HEIGHT],
    [HALF_WIDTH, HALF_HEIGHT],
    [-HALF_WIDTH, HALF_HEIGHT],
];

fn smooth(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn project(matrix: Matrix, [x, y]: [f64; 2], minimum_w: f64) -> [f64; 2] {
    let m = matrix.0;
    let w = (x * m[3] + y * m[7] + m[15]).max(minimum_w);
    [
        (x * m[0] + y * m[4] + m[12]) / w,
        (x * m[1] + y * m[5] + m[13]) / w,
    ]
}

fn reference_frame(p: f64, dismissing: bool) -> (Matrix, f64, Option<f64>) {
    if p == 1.0 {
        return (Matrix::IDENTITY, 1.0, None);
    }

    let impact = if dismissing { 1.0 } else { 0.5 };
    let tail = 1.0 - smooth((p - 0.88) / 0.12);
    let flight = |time: f64, start: f64, arrival: f64, hold: f64| {
        let arrival = if dismissing { 0.0 } else { arrival };
        let hold = hold * impact;
        if time < impact {
            let t = (time - hold).max(0.0) / (impact - hold);
            (t * t * t - 2.0 * t * t + t) * start
                + (-2.0 * t * t * t + 3.0 * t * t)
                + (t * t * t - t * t) * arrival
        } else {
            let elapsed = time - impact;
            1.0 + arrival / ((impact - hold) * 14.0)
                * (-6.0 * elapsed).exp()
                * (14.0 * elapsed).sin()
                * tail
        }
    };

    let camera = (CARD[2] * 1.2).max(280.0);
    let pose = |pitch, yaw, roll, scale| {
        let mut matrix = Matrix::IDENTITY;
        matrix.0[11] = -tail / camera;
        matrix
            .rotated(pitch, [1.0, 0.0, 0.0])
            .rotated(yaw, [0.0, 1.0, 0.0])
            .rotated(roll, [0.0, 0.0, 1.0])
            .scaled(scale, scale, 1.0)
    };
    let projected = |matrix| CORNERS.map(|corner| project(matrix, corner, 0.001));
    let slot_pitch = 50.0_f64.to_radians();
    let slot_scale = (SOURCE[2] / CARD[3].max(1.0)).min(1.0);
    let slot_reach = projected(pose(slot_pitch, 0.0, -FRAC_PI_2, slot_scale))
        .into_iter()
        .map(|[x, _]| x.abs())
        .reduce(f64::max)
        .unwrap();
    let start_scale = slot_scale * (SOURCE[2] * 0.45 / slot_reach.max(1.0)).min(1.0);
    let slot_line = SOURCE[1] + SOURCE[3] / 2.0;
    let sideways_hold = if CARD[1] < slot_line && !dismissing { 0.6 } else { 0.45 };
    let travel = |time| flight(time, 1.2, 0.16, 0.1);
    let speed = |time| (travel(time + 0.004) - travel(time - 0.004)) / 0.008;
    let card_pose = |time| {
        let twist = smooth((time / impact - sideways_hold + 0.05) / 0.3);
        let velocity = speed(time) * impact / 1.5 * twist;
        (
            pose(
                slot_pitch * (1.0 - flight(time, 0.0, 0.16, 0.38)),
                velocity * 9.0_f64.to_radians(),
                -(1.0 - flight(time, 0.0, 0.18, 0.4)) * FRAC_PI_2,
                start_scale + (1.0 - start_scale) * flight(time, 0.0, 0.13, 0.4),
            ),
            flight(time, 0.0, 0.16, sideways_hold),
            velocity,
        )
    };

    let card_center_y = CARD[1] + HALF_HEIGHT;
    let base_center_y = |ys: [f64; 4], time| {
        let start = slot_line - ys.into_iter().reduce(f64::max).unwrap();
        start + (card_center_y - start) * travel(time)
    };
    let peak = if dismissing { 0.42 } else { 0.6 * impact };
    let peak_y = projected(card_pose(peak).0).map(|[_, y]| y);
    let peak_bottom = base_center_y(peak_y, peak) + peak_y.into_iter().reduce(f64::min).unwrap();
    let clearance = (slot_line + 4.0 - peak_bottom).max(0.0);
    let peak_travel = travel(peak).max(0.001);
    let dip = if p < peak {
        travel(p) / peak_travel
    } else {
        let span = if dismissing { 1.0 - peak } else { 0.8 * impact };
        let slope = speed(peak) / peak_travel;
        let t = ((p - peak) / span).min(1.0);
        (2.0 * t * t * t - 3.0 * t * t + 1.0)
            + (t * t * t - 2.0 * t * t + t) * slope * span
    };

    let (matrix, side, velocity) = card_pose(p);
    let card_center_x = CARD[0] + HALF_WIDTH;
    let source_center_x = SOURCE[0] + SOURCE[2] / 2.0;
    let x = source_center_x + (card_center_x - source_center_x) * side + CARD[2] * 0.055 * velocity;
    let y = base_center_y(projected(matrix).map(|[_, y]| y), p) + clearance * dip;
    let moved = matrix.concat(Matrix::IDENTITY.translated(x - card_center_x, y - card_center_y, 0.0));
    let clip_until = if clearance > 0.0 {
        peak
    } else if dismissing {
        0.75
    } else {
        impact
    };
    (moved, smooth(p / 0.045), (p < clip_until).then_some(slot_line - CARD[1]))
}

#[test]
fn the_wallet_peer_card_flight_matches_the_reference() {
    let fixture = include_str!("../../../../Tests/Fixtures/keyframe-card-flight.loom");
    let [x, y, width, height] = CARD;
    for dismissing in [false, true] {
        let start = u8::from(dismissing);
        let end = 1 - start;
        let source = format!(
            "{fixture}\nstate frames = []\non fly() {{ frames = wFlightFrames({start}, {end}, {dismissing}, {SOURCE:?}, [{x}, {y}, {width:?}, {height:?}]) }}\nRect().frame(width: 10, height: 10)"
        );
        let bytes = compile(&source).encoded().unwrap();
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let frames_slot = document.slots.iter().position(|slot| document.constants.string(slot.name) == Some("frames")).unwrap();
        let mut session = Session::open_with_environment(document, Trust::App, &[], &[], Environment::default()).unwrap();
        session.step(&[Event::Handler("fly", &[])]).unwrap();
        let frames = read(session.values(), session.state()[frames_slot]);
        let frames = frames.as_list().unwrap();
        assert_eq!(frames.len(), 121);
        for (index, frame) in frames.iter().enumerate() {
            let p = (if dismissing { 120 - index } else { index }) as f64 / 120.0;
            let frame = frame.as_record().unwrap();
            let matrix = frame.get("matrix").unwrap().as_list().unwrap();
            assert_eq!(matrix.len(), 16);
            let actual = Matrix(std::array::from_fn(|i| matrix[i].as_double().unwrap()));
            let (expected, alpha, mask_y) = reference_frame(p, dismissing);
            for corner in CORNERS {
                let actual = project(actual, corner, f64::NEG_INFINITY);
                let expected = project(expected, corner, f64::NEG_INFINITY);
                for (actual, expected) in actual.into_iter().zip(expected) {
                    assert!(
                        (actual - expected).abs() <= 0.2,
                        "dismissing {dismissing}, p {p}, corner {corner:?}: {actual} vs {expected}"
                    );
                }
            }
            let actual_alpha = frame.get("alpha").unwrap().as_double().unwrap();
            assert!(
                (actual_alpha - alpha).abs() <= 0.002,
                "dismissing {dismissing}, p {p}, alpha {actual_alpha} vs {alpha}"
            );
            let mask = frame.get("mask").unwrap().as_list().unwrap();
            let actual_y = mask[1].as_double().unwrap();
            if let Some(expected_y) = mask_y {
                assert!((actual_y - expected_y).abs() <= 0.2, "p {p}, mask y {actual_y} vs {expected_y}");
            } else {
                assert_eq!(actual_y, -10000.0);
            }
        }
    }
}
