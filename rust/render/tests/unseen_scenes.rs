#![forbid(unsafe_code)]

mod scene_page;

use loom_runtime::session::Event;

fn answers(page: &str, before: &[&str]) -> Vec<String> {
    let source = format!(
        r#"
import g3d
state place = "unset"
state touching = "unset"
state time = "unset"
state near = "unset"
state weight = "unset"
state hit = "unset"
state shown = true
on ask() {{
    place = g3d.position("box")
    touching = g3d.contacts("box")
    time = g3d.fixedTime() == nil
    near = g3d.overlap([1, 2, 3], 2)
    weight = g3d.body("box").mass
    hit = g3d.raycast(1, 20, 3, 1, -20, 3).id
}}
on turn() {{ shown = !shown }}
{page}
"#
    );
    let mut page = scene_page::ScenePage::open(&source);
    page.state_after(2, &[]);
    for name in before {
        page.state_after(2, &[Event::Handler(name, &[])]);
    }
    let mut state = page.state_after(1, &[Event::Handler("ask", &[])]);
    state.truncate(6);
    state
}

const BOX: &str = r#"Mesh(.box).position([1, 2, 3]).body3d(.custom, mass: 2).id("box")"#;
const FOUND: [&str; 6] = ["[1, 2, 3]", "[]", "false", "[box]", "2", "box"];
const NOTHING: [&str; 6] = ["nil", "[]", "false", "[]", "nil", "nil"];

fn scene(size: &str) -> String {
    format!("Scene3D(gravity: [0, 0, 0]) {{ {BOX} }}.frame({size})")
}

#[test]
fn a_scene_that_is_not_drawn_answers_questions_like_a_drawn_one() {
    let scene = scene("width: 60, height: 40");
    for page in [
        scene.clone(),
        format!(
            "ScrollView {{ VStack(spacing: 0) {{ Rect().frame(width: 60, height: 3000)\n{scene} }} }}"
        ),
        format!("{scene}.opacity(0)"),
        format!("{scene}.hidden(true)"),
    ] {
        assert_eq!(answers(&page, &[]), FOUND, "{page}");
    }
}

#[test]
fn a_scene_that_left_the_page_has_empty_answers() {
    let page = format!(
        "VStack {{ if shown {{ {} }} }}",
        scene("width: 60, height: 40")
    );
    assert_eq!(answers(&page, &[]), FOUND);
    assert_eq!(answers(&page, &["turn"]), NOTHING);
    assert_eq!(answers(&page, &["turn", "turn"]), FOUND);
}

#[test]
fn a_scene_that_is_not_drawn_holds_still_and_goes_on_when_it_is_drawn_again() {
    let mut page = scene_page::ScenePage::open(
        r#"
import g3d
state height = 0
state shown = true
on ask() { height = g3d.position("ball")[1] }
on turn() { shown = !shown }
Scene3D(gravity: [0, -10, 0]) {
    Mesh(.sphere).position([0, 50, 0]).body3d(.dynamic).id("ball")
}.frame(width: 60, height: 40).opacity(shown ? 1 : 0)
"#,
    );
    let mut height = |frames: usize, name: &str| -> f64 {
        page.state_after(frames, &[Event::Handler(name, &[])]);
        page.state_after(1, &[Event::Handler("ask", &[])])[0]
            .parse()
            .unwrap()
    };
    let falling = height(30, "ask");
    assert!((40. ..50.).contains(&falling), "{falling}");
    let hidden = height(2, "turn");
    assert_eq!(height(60, "ask"), hidden);
    let again = height(4, "turn");
    assert!(again < hidden && again > hidden - 2., "{hidden} {again}");
}
