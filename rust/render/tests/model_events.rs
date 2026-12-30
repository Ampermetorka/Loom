#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::{
    model::SlotId,
    session::{Event, Input},
};
use model_page::played;

#[test]
fn a_page_hears_the_markers_that_a_clip_passes() {
    let heard = |model: &str, frames, events: &[_]| played(model, frames, events).1;
    let walk = r#".play("walk").id("hero")"#;
    assert_eq!(
        heard(walk, 18, &[]),
        "footstep_left hero walk, footstep_right hero walk, "
    );
    let led = r#".move([0, 0, 1]).locomotion(walk: "walk").id("hero")"#;
    assert_eq!(
        heard(led, 19, &[]),
        "footstep_left hero walk, footstep_right hero walk, "
    );
    let marked = r#".play("walk").events(["walk": [[0.3, "late"], [0.28, "early"], ["time": 0, "name": "start"]], "run": [[0, "other"]]])"#;
    assert_eq!(heard(marked, 5, &[]), "start  walk, footstep_left  walk, ");
    assert_eq!(
        heard(marked, 6, &[]),
        "start  walk, footstep_left  walk, early  walk, late  walk, "
    );
    assert_eq!(heard(&format!("{marked}.stop(true)"), 6, &[]), "");
    let later = r#".play("walk", time: 0.1).events([[0, "start"]])"#;
    assert_eq!(heard(later, 2, &[]), "");
    let changed = [(3, Event::Set(SlotId(1), Input::Int(1)))];
    let run = r#".play(rate == 1 ? "run" : "walk").events([[0, "start"]])"#;
    assert_eq!(heard(run, 5, &changed), "start  walk, start  run, ");
    let pause = |frame, is_paused| (frame, Event::Set(SlotId(0), Input::Bool(is_paused)));
    let standing = r#".play("walk", speed: 0).stop(paused).events([[0, "start"]])"#;
    assert_eq!(
        heard(standing, 6, &[pause(2, true), pause(4, false)]),
        "start  walk, "
    );
    let asked = r#".id("hero").events([[0, "start"]])"#;
    assert_eq!(
        heard(
            asked,
            4,
            &[(2, Event::Handler("play", &[Input::Text("walk")]))]
        ),
        "start hero walk, "
    );
}

#[test]
fn a_marker_is_heard_in_every_round_of_a_loop() {
    let marked = r#".play("idle", loop: true).events([[0.125, "marker"]])"#;
    for (frames, rounds) in [(2, 0), (4, 1), (25, 1), (28, 2), (49, 2), (52, 3)] {
        assert_eq!(
            played(marked, frames, &[]).1,
            "marker  idle, ".repeat(rounds),
            "{frames}"
        );
    }
}
