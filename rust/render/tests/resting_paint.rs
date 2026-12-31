#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_render::planes::{COUNT, Runs};
use loom_runtime::{
    access::AccessHost,
    display::{Command, Effect, RowSlide, Sign, Step},
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::Trust,
    page::{Page, Surface},
};

const SOURCE: &str = r#"
ZStack(alignment: .topLeading) {
    VStack { Rect().fill(.surface).frame(width: 40, height: 30) }.background(.text).id("first")
    VStack { Rect().fill(.accent).frame(width: 60, height: 40).id("box") }.padding(20).background(.surface).id("holder")
    Text("Resting view").id("text")
}
"#;

struct Lines;
impl AccessHost for Lines {}
impl TextHost for Lines {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: item.text.len() as f64 * 7.25, height: 16. }, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn surface(now: f64) -> Surface {
    Surface { viewport: Size { width: 200., height: 160. }, now, renders_frames: true, ..Surface::default() }
}

fn open(source: &str) -> Page<'static> {
    let options = Options {
        trust: loom_compiler::Trust::App, prelude: None, libraries: &Libraries::standard(),
        resolver: None, source_id: None, lints: false, pixels: false,
    };
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    Page::open_scene_only_with_environment(&bytes, Trust::App, &[], &[], Default::default(), surface(0.), &mut Lines).unwrap()
}

#[derive(Debug, Clone, Copy)]
enum Change {
    Shake,
    Hidden,
    Glass,
    MovedRow,
    Presented,
    Stretch,
    Raised,
    Sunk,
}

fn change(page: &mut Page<'_>, change: Change, active: bool) {
    let index = page.named_instance("box").unwrap();
    let id = page.snapshot().unwrap().session.instances()[index as usize].identity;
    match change {
        Change::Shake if active => page.point_out("box", Sign::Shake { whole: true, start: Some(0.95) }).unwrap(),
        Change::Shake => {}
        Change::Hidden => {
            page.conceal(active.then_some(id));
        }
        Change::Glass | Change::Stretch => {
            let pose = if matches!(change, Change::Glass) { [1.2, 1.1, 3., 0.] } else { [1.3, 0.8, 0., 0.] };
            page.forward_glass_presses(active.then_some((id, pose, None)));
        }
        Change::MovedRow if active => page.slide_rows([(id, RowSlide {
            offset: Some([0., 24.]), fades: true, height: None, start: 0.8, curve: loom_motion::Curve::named("linear", 1., 0.),
        })]),
        Change::MovedRow => {}
        Change::Presented => { page.raise_in_scrolls(active.then_some((id, 0)).into_iter().collect()); }
        Change::Raised | Change::Sunk => {}
    }
}

fn draw(page: &mut Page<'_>, time: f64, held: Option<Change>) -> (Vec<Command>, usize) {
    let previous = page.snapshot().unwrap().display.drawing().unwrap().turn();
    let box_id = page.named_instance("box").unwrap();
    let snapshot = page.step(&[], &[], surface(time), &mut Lines).unwrap();
    let scene = snapshot.display.drawing().unwrap();
    assert!(scene.is_complete());
    let retained = if previous == scene.turn() { scene.commands.len() } else { scene.kept_commands() };
    let mut runs = Runs::default();
    let mut parts = Vec::new();
    let hides = match held {
        Some(Change::Presented) => {
            parts.push((snapshot.session.instances()[box_id as usize].identity, 0));
            1 << COUNT
        }
        Some(Change::Raised) => 4,
        Some(Change::Sunk) => 1,
        _ => return (scene.commands.clone(), retained),
    };
    runs.read(snapshot.session, Some(scene), &parts);
    let part = runs.part(hides).unwrap();
    let mut kept = Vec::new();
    let mut at = 0;
    while let Some(&command) = scene.commands.get(at) {
        if let Some(end) = part.passes(at, command.step) {
            at = end;
        } else {
            kept.push(command);
            at += 1;
        }
    }
    (kept, retained)
}

#[test]
fn views_without_motion_are_drawn_at_rest() {
    let mut page = open(SOURCE);
    let (commands, retained) = draw(&mut page, 0., None);
    assert!(retained >= 5);
    assert_eq!(commands.len(), retained);
    assert_eq!(draw(&mut page, 1., None), (commands, retained));
}

#[test]
fn a_change_after_a_frame_at_rest_is_drawn_and_views_rest_again() {
    for state in [Change::Shake, Change::Hidden, Change::Glass, Change::MovedRow] {
        let mut page = open(SOURCE);
        let (rest, first) = draw(&mut page, 0., None);
        change(&mut page, state, true);
        let (later, during) = draw(&mut page, 1., Some(state));
        assert_ne!(later, rest, "{state:?}");
        let mut fresh = open(SOURCE);
        change(&mut fresh, state, true);
        assert_eq!(draw(&mut fresh, 1., Some(state)).0, later, "{state:?}");
        change(&mut page, state, false);
        assert_eq!(draw(&mut page, 3., None).0, rest, "{state:?}");
        let (last, again) = draw(&mut page, 4., None);
        assert_eq!(last, rest, "{state:?}");
        assert!(first >= 5 && during < first, "{state:?}: {first} then {during}");
        assert_eq!(again, first, "{state:?}");
    }
}

#[test]
fn the_same_time_update_reaches_views_after_the_first_subtree() {
    for state in [Change::Shake, Change::Hidden, Change::Glass, Change::MovedRow] {
        let mut page = open(SOURCE);
        let holder = page.named_instance("holder").unwrap();
        let rest = draw(&mut page, 1., None).0;
        let start = rest.iter().position(|command| command.instance == holder).unwrap();
        assert!(start > 0);
        change(&mut page, state, true);
        let changed = draw(&mut page, 1., Some(state)).0;
        assert_eq!(changed[..start], rest[..start], "{state:?}");
        assert_ne!(changed, rest, "{state:?}");
        let mut fresh = open(SOURCE);
        change(&mut fresh, state, true);
        assert_eq!(changed, draw(&mut fresh, 1., Some(state)).0, "{state:?}");
    }
}

#[test]
fn the_moved_row_uses_the_original_offset_and_fade() {
    let mut page = open(SOURCE);
    let id = page.named_instance("box").unwrap();
    change(&mut page, Change::MovedRow, true);
    let frame = draw(&mut page, 1., None).0;
    let mut y = 0.;
    let mut opacity = 1.;
    for command in frame.iter().filter(|command| command.instance == id) {
        match command.step {
            Step::Group { effect: Effect::Transform(t), .. } => y += t.ty,
            Step::Group { effect: Effect::Opacity(a), .. } => opacity *= a,
            _ => {}
        }
    }
    let elapsed = 1. - 0.8;
    let offset = 24. * (1. - loom_motion::Curve::named("linear", 1., 0.).progress(elapsed));
    let fade = loom_motion::Curve::named("easeOut", 1., 0.).progress(elapsed);
    assert!((y - offset).abs() < 0.01, "{y} instead of {offset}");
    assert!((opacity - fade).abs() < 0.01, "{opacity} instead of {fade}");
    assert_eq!(page.snapshot().unwrap().display.drawing().unwrap().wake, Some(1. / 60.));
    assert_eq!(draw(&mut page, 3., None).0, draw(&mut open(SOURCE), 3., None).0);
    assert_eq!(page.snapshot().unwrap().display.drawing().unwrap().wake, None);
}

#[test]
fn a_view_shown_in_another_host_is_not_drawn_in_its_document() {
    let mut hidden = open(SOURCE);
    let rest = draw(&mut hidden, 1., None).0;
    change(&mut hidden, Change::Hidden, true);
    let hidden = draw(&mut hidden, 1., None).0;
    assert_ne!(hidden, rest);
    for times in [&[1.][..], &[0., 1.]] {
        let mut page = open(SOURCE);
        for &time in times {
            change(&mut page, Change::Presented, time == 1.);
            let expected = if time == 1. { &hidden } else { &rest };
            assert_eq!(&draw(&mut page, time, (time == 1.).then_some(Change::Presented)).0, expected);
        }
    }
    let mut page = open(SOURCE);
    change(&mut page, Change::Presented, true);
    assert_eq!(draw(&mut page, 0., Some(Change::Presented)).0, hidden);
    change(&mut page, Change::Presented, false);
    assert_eq!(draw(&mut page, 1., None).0, rest);
}

#[test]
fn the_short_way_draws_what_the_full_way_draws() {
    let source = SOURCE.replace("Text(\"Resting view\").id(\"text\")", r#"
        Text("Resting view").id("text")
        VStack { Text("Between").background(.accent) }.padding(3.3).background(.surface).pixelSnap(false).offset(x: 90.4, y: 60.3)
        VStack { VStack { Text("Raised").background(.accent) }.background(.surface).aboveNatives() }.offset(y: 110)
    "#);
    let mut rest = open(&source);
    let (expected, retained) = draw(&mut rest, 1., None);
    assert!(retained > 5);
    for state in [Change::Shake, Change::Hidden, Change::Glass, Change::MovedRow, Change::Presented, Change::Stretch, Change::Raised, Change::Sunk] {
        let mut short = open(&source);
        let mut full = open(&source);
        let _ = draw(&mut short, 0., None);
        change(&mut short, state, true);
        change(&mut full, state, true);
        let (kept, _) = draw(&mut short, 1., Some(state));
        let (drawn, _) = draw(&mut full, 1., Some(state));
        assert_eq!(kept, drawn, "{state:?}");
        assert_eq!(draw(&mut short, 1., Some(state)).0, drawn, "{state:?}");
        assert_ne!(kept, expected, "{state:?}");
    }
}
