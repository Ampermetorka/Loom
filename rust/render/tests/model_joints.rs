#![forbid(unsafe_code)]

mod model_page;

use loom_runtime::session::{Event, Input};
use model_page::played;

#[test]
fn a_page_asks_where_a_joint_of_a_model_is() {
    let joint = |model: &str, name| {
        let ask = Event::Handler("joint", &[Input::Text(name)]);
        played(&format!("{model}.id(\"hero\")"), 2, &[(1, ask)]).1
    };
    assert_eq!(joint("", "hips"), "[0, 0.85, 0]");
    assert_eq!(joint("", "rightHand"), "[0.28, 0.86, 0]");
    assert_eq!(joint("", "tail"), "");
    let place = ".position([1, 2, 3]).rotation([0, 90, 0]).scale(2)";
    assert_eq!(joint(place, "rightHand"), "[1, 3.72, 2.44]");
    let jump = format!(r#".play("jump", loop: false, speed: 0, time: 0.375){place}"#);
    assert_eq!(joint(&jump, "rightHand"), "[1.639, 7.497, 2.44]");
    assert_eq!(joint(&jump, "head"), "[0.883, 6.932, 3]");
    let sized = ".position([1, 2, 3]).size([1, 2, 3])";
    assert_eq!(joint(sized, "rightHand"), "[1.28, 3.72, 3]");
    let hidden = ".position([1, 2, 3]).visible(false)";
    assert_eq!(joint(hidden, "rightHand"), "[1.28, 2.86, 3]");
}
