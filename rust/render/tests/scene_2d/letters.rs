use super::{stage::*, *};
use loom_runtime::{
    layout::page::{ShownLetter, ShownText, TextSpot},
    model::Frame,
    session::Session,
};

struct Spelled;
impl AccessHost for Spelled {}
impl TextHost for Spelled {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        Words.text(item, width)
    }
    fn image(&mut self, _: &str) -> Size {
        panic!()
    }
    fn shown_text(&mut self, spot: TextSpot, _: &Session<'_>) -> Option<ShownText> {
        let letter = |(i, _)| ShownLetter {
            units: i..i + 1,
            line: 0,
            frame: Frame { x: i as f64 * 10., y: 0., width: 9., height: 16. },
        };
        Some(ShownText { letters: spot.text.chars().enumerate().map(letter).collect(), text: spot.text.as_str().into() })
    }
}

fn opened(source: &str, trust: Trust) -> Stage<Spelled> {
    Stage::open(source, trust, [360., 300.], None, Spelled)
}

fn bubble(text: &str) -> String {
    format!(
        r##"
import p2d
state settled = 0
on settle() {{ settled += 1 }}
Physics(gravity: [0, 1500]) {{
    VStack(alignment: .leading) {{
        Text("{text}").font(size: 15).color("#000000").padding(h: 12, v: 8).letters().id("msg")
            .background("#e8f0fe").cornerRadius(16)
    }}.padding(20)
}}.frame(width: 360, height: 300).background("#ffffff")
"##
    )
}

fn letters(page: &Stage<Spelled>) -> (usize, usize) {
    page.scene(|scene| scene.letter_stats().unwrap())
}

#[test]
fn a_jump_settles_back_and_stops_the_clock() {
    let mut page = opened(&bubble("Hover me and watch the letters jump"), Trust::App);
    assert_eq!((letters(&page), page.usage().bodies, page.running()), ((0, 0), 0, false));
    let rest = page.bodies();
    assert_eq!(rest, 1, "only the walls");
    page.act("p2d.jump", &[Input::Text("msg")]);
    let (sets, bodies) = letters(&page);
    assert!(sets == 1 && bodies > 20 && page.running());
    let mut frames = 0;
    while page.running() && frames < 1200 {
        page.tick(1. / 120.);
        frames += 1;
    }
    assert!(frames < 12 + 120 * 7, "{frames}");
    assert_eq!(letters(&page), (0, 0));
    assert_eq!(page.bodies(), rest + 1, "only the ground that the springs used stays");
    assert_eq!(page.state("settled"), Is::Int(1));
}

#[test]
fn a_push_a_spin_and_a_toss_move_letters_that_come_back() {
    let mut page = opened(&bubble("Push"), Trust::App);
    page.act("p2d.push", &[Input::Text("msg"), Input::Double(0.), Input::Double(-300.)]);
    assert_eq!(letters(&page), (1, 4));
    page.run(6, 120.);
    page.act("p2d.spin", &[Input::Text("msg"), Input::Double(200.)]);
    page.act("p2d.toss", &[Input::Text("msg")]);
    for _ in 0..120 * 8 {
        if page.running() {
            page.tick(1. / 120.);
        }
    }
    assert_eq!(letters(&page), (0, 0));
}

#[test]
fn a_new_text_ends_its_letters_at_once() {
    let mut page = opened(
        r#"
import p2d
state t = "One"
Physics { Text(t).letters().id("msg") }.frame(width: 300, height: 200)
"#,
        Trust::App,
    );
    let rest = page.bodies();
    page.act("p2d.jump", &[Input::Text("msg")]);
    assert_eq!(letters(&page), (1, 3));
    page.tick(1. / 120.);
    page.set("t", Input::Text("Two words"));
    page.tick(1. / 120.);
    assert_eq!(letters(&page), (0, 0));
    assert!(page.bodies() <= rest + 1, "the bodies of the letters are gone");
}

#[test]
fn an_untrusted_page_gets_no_more_letters_than_bodies() {
    for (trust, letters, sets) in [
        (Trust::Untrusted, 250, 0),
        (Trust::Untrusted, 201, 0),
        (Trust::Untrusted, 200, 1),
        (Trust::App, 250, 1),
    ] {
        let text: String = "abcdefghij".chars().cycle().take(letters).collect();
        let mut page = opened(&bubble(&text), trust);
        page.act("p2d.jump", &[Input::Text("msg")]);
        assert_eq!(self::letters(&page).0, sets, "{letters} letters for {trust:?}");
    }
}
