#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::session::{Event, Input};
use model_page::played;

#[test]
fn an_action_plays_stops_and_seeks_the_clip_of_a_model() {
    let walk = played(r#".play("walk")"#, 13, &[]).0;
    let still = played("", 1, &[]).0.remove(0);
    let events = [
        (2, Event::Handler("walk", &[])),
        (5, Event::Handler("stop", &[])),
        (7, Event::Handler("seek", &[Input::Double(0.5)])),
        (8, Event::Handler("walk", &[])),
        (8, Event::Handler("speed", &[Input::Int(4)])),
    ];
    let shown = played(r#".id("hero")"#, 11, &events).0;
    let poses = [
        None,
        None,
        Some(1),
        Some(2),
        Some(3),
        Some(3),
        Some(3),
        Some(8),
        Some(4),
        Some(8),
        Some(12),
    ];
    for (frame, pose) in poses.into_iter().enumerate() {
        assert!(
            shown[frame] == *pose.map_or(&still, |pose| &walk[pose]),
            "frame {frame} is not pose {pose:?} of the walk"
        );
    }
}
