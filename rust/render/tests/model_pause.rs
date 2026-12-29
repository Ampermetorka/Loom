#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::{
    model::SlotId,
    session::{Event, Input},
};
use model_page::played;

fn pause(frame: usize, is_paused: bool) -> (usize, Event<'static>) {
    (frame, Event::Set(SlotId(0), Input::Bool(is_paused)))
}

#[test]
fn a_paused_clip_goes_on_from_the_pose_it_stopped_in() {
    let walk = played(r#".play("walk")"#, 8, &[]).0;
    assert!(walk[1..].iter().all(|pose| *pose != walk[0]));
    let still = played(r#".play("walk").stop(true)"#, 2, &[]).0;
    assert!(still[0] == played("", 1, &[]).0[0] && still[1] == still[0]);
    for play in [r#".play("walk")"#, r#".play("walk", blend: 0.2)"#] {
        let shown = played(
            &format!("{play}.stop(paused)"),
            11,
            &[pause(4, true), pause(7, false)],
        )
        .0;
        for (frame, pose) in [0, 1, 2, 3, 4, 4, 4, 4, 5, 6, 7].into_iter().enumerate() {
            assert!(
                shown[frame] == walk[pose],
                "frame {frame} of {play} is not pose {pose} of the walk"
            );
        }
    }
}

#[test]
fn a_clip_that_ended_starts_again_and_a_new_speed_leaves_its_time() {
    let jump = played(r#".play("jump", loop: false)"#, 24, &[]).0;
    let again = played(
        r#".play("jump", loop: false).stop(paused)"#,
        26,
        &[pause(21, true), pause(22, false)],
    )
    .0;
    assert!(jump[1] != jump[0] && again[22..26] == jump[..4]);
    let walk = played(r#".play("walk", time: 0.25)"#, 9, &[]).0;
    let faster = played(
        r#".play("walk", time: 0.25).speed(rate + 1)"#,
        6,
        &[(3, Event::Set(SlotId(1), Input::Int(1)))],
    )
    .0;
    assert!(faster[..4] == walk[..4] && faster[4] == walk[5] && faster[5] == walk[7]);
}
