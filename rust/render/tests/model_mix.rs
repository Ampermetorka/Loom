#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::{
    model::SlotId,
    session::{Event, Input},
};
use model_page::played;

#[test]
fn a_second_clip_is_mixed_over_the_one_that_plays() {
    let film = |model: &str| played(model, 6, &[]).0;
    let (walk, run) = (film(r#".play("walk")"#), film(r#".play("run")"#));
    assert!(film(r#".play("walk").mix("run", weight: 1, sync: false)"#) == run);
    assert!(film(r#".play("walk").mix("run", weight: 1, joint: "no such joint")"#) == walk);
    let arms = film(r#".play("walk").mix("run", weight: 1, joint: "torso")"#);
    assert!((1..6).all(|frame| arms[frame] != walk[frame] && arms[frame] != run[frame]));
    let weight = [(2, Event::Set(SlotId(1), Input::Int(1)))];
    let grown = played(r#".play("walk").mix("jump", weight: rate)"#, 6, &weight).0;
    assert!(grown[..2] == walk[..2] && (3..6).all(|frame| grown[frame] != walk[frame]));
}

#[test]
fn a_layer_moves_a_model_that_plays_no_clip() {
    let film = |model: &str| played(model, 24, &[]).0;
    let once = film(r#".play("jump", loop: false)"#);
    assert!(film(r#".mix("jump", sync: false, loop: false)"#) == once);
    let (still, run) = (film("").remove(0), film(r#".play("run")"#));
    let added = film(r#".mix("run", additive: true)"#);
    assert!(added[0] == still && run[0] != still);
    assert!((1..6).all(|frame| added[frame] != still && added[frame] != run[frame]));
}
