use super::{queries::query, stage::{Reply, Stage, within}};
use loom_render::{Frame, step_fills::{Label, StepFills}};
use loom_runtime::session::Input::{self, Double, List, Record, Text};
use std::f64::consts::PI;

const SIZE: [f64; 2] = [300., 200.];
const CENTER: [f64; 2] = [150., 100.];
const NOT_KEY: i64 = 64;
const APP_ACTIVE: i64 = 512;

#[derive(Debug)]
struct Pie {
    counts: Vec<f64>,
    radii: Vec<f64>,
    angles: Vec<f64>,
    total: f64,
    drift: f64,
    rolls: bool,
    leaving: bool,
    hovered: Option<String>,
    badge: Option<(String, f64)>,
}

fn pie(stage: &Stage) -> Pie {
    let answer = query(stage.id, &[Text("pie"), Input::Int(0)]).unwrap();
    let mut reply = Reply(&answer);
    let sectors: Vec<[f64; 3]> = (0..reply.count()).map(|_| reply.numbers()).collect();
    let [total, drift] = reply.numbers();
    let (rolls, leaving) = (reply.byte() != 0, reply.byte() != 0);
    let hovered = Some(reply.text()).filter(|id| !id.is_empty());
    let badge = (!reply.0.is_empty()).then(|| (reply.text(), reply.number()));
    let part = |index: usize| sectors.iter().map(|sector| sector[index]).collect();
    Pie { counts: part(0), radii: part(1), angles: part(2), total, drift, rolls, leaving, hovered, badge }
}

fn badge(stage: &Stage) -> Option<String> {
    pie(stage).badge.map(|(text, _)| text)
}

fn source(extra: &str) -> String {
    format!(r##"state items = [["id": "a", "count": 50, "color": "#FF3B30", "badge": "Photos"], ["id": "b", "count": 30, "color": "#34C759"], ["id": "c", "count": 20, "color": "#007AFF"]]
state total = "1.2 GB"
ZStack {{ PieChart(items, text: total).frame(width: 300, height: 200).onChange {{ emit("picked", newValue) }}{extra} }}"##)
}

fn opened(source: &str) -> Stage {
    let mut stage = Stage::open(source);
    stage.size = SIZE;
    stage.draw(0., &[]);
    stage
}

fn settle(stage: &mut Stage, from: f64, to: f64) {
    for step in 1..=((to - from) * 60.) as u32 {
        stage.draw(from + f64::from(step) / 60., &[]);
    }
}

fn settled(extra: &str) -> Stage {
    let mut stage = opened(&source(extra));
    settle(&mut stage, 0., 4.);
    stage
}

fn at(angle: f64) -> [f64; 2] {
    [CENTER[0] + angle.cos() * 65., CENTER[1] + angle.sin() * 65.]
}

fn point(stage: &Stage, index: usize) -> [f64; 2] {
    at(pie(stage).angles[index])
}

fn change(stage: &mut Stage, time: f64) {
    let first = [("id", Text("a")), ("count", Double(10.)), ("color", Text("#FF3B30"))];
    let second = [("id", Text("b")), ("count", Double(30.)), ("color", Text("#34C759")), ("badge", Text("Music"))];
    stage.draw(time, &[("items", List(&[Record(&first), Record(&second)])), ("total", Text("1.3 GB"))]);
}

#[test]
fn slices_count_up_from_their_mean() {
    let mut stage = opened(&source(""));
    assert_eq!(pie(&stage).counts.len(), 3);
    assert!(pie(&stage).counts.iter().all(|count| (count - 33.).abs() <= 1.));
    assert!(stage.wake().is_some());
    settle(&mut stage, 0., 4.);
    assert_eq!(pie(&stage).counts, [50., 30., 20.]);
    assert_eq!(pie(&stage).total, 100.);
    assert_eq!(stage.wake(), None);
    change(&mut stage, 4.);
    let counts = pie(&stage).counts;
    assert_eq!(counts[1], 30.);
    assert!((11. ..50.).contains(&counts[0]), "{counts:?}");
    assert!(pie(&stage).rolls);
    settle(&mut stage, 4., 8.);
    assert_eq!(pie(&stage).counts, [10., 30.]);
    assert!(!pie(&stage).rolls);
}

#[test]
fn hover_shrinks_the_other_slices_and_shows_the_badge() {
    let mut stage = settled("");
    stage.hover(point(&stage, 0));
    settle(&mut stage, 4., 5.);
    assert_eq!(pie(&stage).hovered.as_deref(), Some("a"));
    assert_eq!(pie(&stage).radii, [91., 86., 86.]);
    assert_eq!(pie(&stage).badge, Some(("Photos".to_owned(), 1.)));
    stage.hover(point(&stage, 1));
    settle(&mut stage, 5., 6.);
    assert_eq!(pie(&stage).radii, [86., 91., 86.]);
    assert_eq!(badge(&stage), None);
    stage.hover(CENTER);
    settle(&mut stage, 6., 7.);
    assert_eq!(pie(&stage).hovered, None);
    assert_eq!(pie(&stage).radii, [91., 91., 91.]);
}

#[test]
fn slices_that_grow_under_a_still_pointer_take_over_the_hover() {
    let mut stage = opened(&source(""));
    stage.hover(at(PI / 3. + 2. * PI * 0.4));
    stage.draw(0., &[]);
    assert_eq!(pie(&stage).hovered.as_deref(), Some("b"));
    settle(&mut stage, 0., 4.);
    assert_eq!(pie(&stage).hovered.as_deref(), Some("a"));
    assert_eq!(pie(&stage).radii, [91., 86., 86.]);
    assert_eq!(stage.wake(), None);
}

fn draw_inactive(stage: &mut Stage, time: f64) {
    stage.time = time;
    let mut surface = stage.surface();
    let Input::Int(flags) = surface[5] else { panic!("no flags") };
    surface[5] = Input::Int((flags | NOT_KEY) & !APP_ACTIVE);
    stage.ask(&[Text("render"), List(&surface), List(&[])]);
}

#[test]
fn particles_stand_still_in_an_inactive_window() {
    let mut stage = opened(r#"PieChart([["id": "a", "count": 3, "color": "red", "particle": "star"], ["id": "b", "count": 1, "color": "blue"]], text: "4").frame(width: 300, height: 200)"#);
    settle(&mut stage, 0., 4.);
    assert_eq!(stage.wake(), Some(1. / 60.));
    let moving = pie(&stage).drift;
    stage.draw(4.5, &[]);
    assert_ne!(pie(&stage).drift, moving);
    draw_inactive(&mut stage, 5.);
    assert_eq!(stage.wake(), None);
    stage.draw(65., &[]);
    assert_eq!(stage.wake(), Some(1. / 60.));
    within(pie(&stage).drift, 4.5, 0.001);
}

#[test]
fn a_click_picks_the_slice_and_hides_its_badge() {
    let mut stage = settled("");
    let [x, y] = point(&stage, 0);
    stage.hover([x, y]);
    settle(&mut stage, 4., 5.);
    let mut events = stage.click([x, y]);
    stage.draw(5.1, &[]);
    assert!(pie(&stage).leaving);
    assert_eq!(stage.wake(), Some(1. / 60.));
    settle(&mut stage, 5.1, 6.);
    assert_eq!(stage.wake(), None);
    assert_eq!(events, ["picked a"]);
    assert_eq!(badge(&stage), None);
    stage.hover([x + 1., y]);
    settle(&mut stage, 6., 7.);
    assert!(badge(&stage).is_some());
    events.extend(stage.click(CENTER));
    assert_eq!(events, ["picked a"]);
}

#[test]
fn a_clicked_slice_stays_the_large_one_until_the_pointer_moves() {
    let mut stage = settled("");
    let [x, y] = at(PI / 0.9);
    stage.hover([x, y]);
    settle(&mut stage, 4., 5.);
    assert_eq!(stage.click([x, y]), ["picked a"]);
    change(&mut stage, 5.);
    settle(&mut stage, 5., 9.);
    assert_eq!(pie(&stage).hovered.as_deref(), Some("a"));
    assert_eq!(pie(&stage).radii, [91., 86.]);
    assert_eq!(badge(&stage), None);
    stage.hover([x + 1., y]);
    settle(&mut stage, 9., 10.);
    assert_eq!(pie(&stage).hovered.as_deref(), Some("b"));
    assert_eq!(pie(&stage).radii, [86., 91.]);
    assert_eq!(badge(&stage).as_deref(), Some("Music"));
}

#[test]
fn a_badge_that_comes_under_a_still_pointer_is_there_at_once() {
    let mut stage = settled("");
    stage.hover(point(&stage, 1));
    settle(&mut stage, 4., 5.);
    assert_eq!(badge(&stage), None);
    change(&mut stage, 5.);
    assert_eq!(pie(&stage).badge, Some(("Music".to_owned(), 1.)));
}

/// The plates that the painter puts behind the badges: their middle and how much of them shows.
fn plates(stage: &Stage) -> Vec<([f64; 2], f64)> {
    stage.page(|live| {
        let snapshot = live.page.snapshot().unwrap();
        let scene = snapshot.display.drawing().unwrap();
        let labels = scene.commands.iter().find_map(|command| command.pie_labels(snapshot.layout, scene)).unwrap();
        let frame = Frame { width: SIZE[0], height: SIZE[1], ..Frame::default() };
        let line = |_: &str, _, _, _, _: &[_]| Ok(Label { block: 1, width: 40., height: 16., ascent: 12. });
        let drawing = StepFills::rolling_pie(labels, frame, line, |_| Ok(None)).unwrap();
        drawing.list().quads.iter().map(|quad| {
            let plate = quad.shape.frame;
            ([plate.x + plate.width / 2., plate.y + plate.height / 2.], f64::from(quad.color & 0xff) / 255.)
        }).collect()
    })
}

#[test]
fn a_badge_fades_out_in_its_place_while_the_next_one_fades_in() {
    let mut stage = Stage::open(r##"ZStack { PieChart([["id": "a", "count": 1, "color": "#FF3B30", "badge": "Photos"], ["id": "b", "count": 1, "color": "#34C759", "badge": "Photos"]], text: "").frame(width: 300, height: 200) }"##);
    stage.size = SIZE;
    stage.draw(0., &[]);
    let mut draw = |time: f64| {
        stage.time = time;
        stage.hover(if time < 5. { [94., 132.] } else if time < 5.05 { CENTER } else { [206., 68.] });
        stage.draw(time, &[]);
        plates(&stage)
    };
    draw(0.);
    draw(4.);
    let first = draw(4.9);
    draw(5.);
    draw(5.05);
    let both = draw(5.1);
    let last = draw(5.4);
    let [(start, shown)] = first[..] else { panic!("{first:?}") };
    let [(end, arrived)] = last[..] else { panic!("{last:?}") };
    assert!(start[0] < CENTER[0] && end[0] > CENTER[0], "{start:?} {end:?}");
    let [(old, leaving), (new, coming)] = both[..] else { panic!("{both:?}") };
    assert_eq!((old, new), (start, end));
    assert!((shown / 5. ..shown * 4. / 5.).contains(&leaving), "{leaving}");
    assert!((arrived / 5. ..arrived * 4. / 5.).contains(&coming), "{coming}");
}

#[test]
fn a_disabled_chart_runs_only_its_tap() {
    let stage = opened(&source(r#".disabled(true).onTap { emit("explain", "why") }"#));
    assert_eq!(stage.click(at(-PI / 2. + 1.)), ["explain why"]);
}

#[test]
fn fixture_mode_settles_the_total_without_rolling() {
    let mut stage = Stage::open(&source(""));
    stage.size = SIZE;
    stage.is_fixture = true;
    stage.draw(0., &[]);
    settle(&mut stage, 0., 4.);
    change(&mut stage, 4.05);
    assert!(!pie(&stage).rolls);
    assert_eq!(stage.wake(), None);
}
