#![forbid(unsafe_code)]

mod scene_page;

use loom_runtime::session::Event;

#[test]
fn a_command_and_a_query_reach_the_scene_that_has_the_node() {
    let mut page = scene_page::ScenePage::open(
        r#"
import g3d
state places = []
state others = false
on tick(dt) {
    places = [g3d.position("one"), g3d.position("two")]
    others = g3d.position("three") == nil && g3d.pick(32, 32) == "one"
}
on move() { g3d.place("two", 1, 0, 0) }
VStack {
    Scene3D(gravity: [0, 0, 0], shadows: false) {
        Mesh(.box).size(2).body3d(.dynamic).id("one")
    }.frame(width: 64, height: 64)
    Scene3D(gravity: [0, 0, 0], shadows: false) {
        Mesh(.box).position([0, 3, 0]).body3d(.dynamic).id("two")
    }.frame(width: 64, height: 64)
}
"#,
    );
    assert_eq!(page.state_after(5, &[]), ["[[0, 0, 0], [0, 3, 0]]", "true"]);
    assert_eq!(page.state_after(5, &[Event::Handler("move", &[])]), ["[[0, 0, 0], [1, 0, 0]]", "true"]);
}
