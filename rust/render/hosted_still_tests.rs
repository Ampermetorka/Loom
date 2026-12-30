use super::{
    lists::{Act, known},
    *,
};

const SIZE: [f64; 2] = [400., 240.];

pub(super) fn later(acts: Vec<Act>, pause: f64) -> Step {
    Box::new(move |page| {
        page.now = page.next;
        acts.iter().for_each(|&act| page.act(act));
        page.next += pause;
    })
}

fn click(x: f64, y: f64) -> [Step; 4] {
    let at = [x, y];
    [vec![Act::Over(at)], vec![Act::PressAt(at)], vec![Act::ReleaseAt(at)], vec![]].map(|acts| {
        let pause = f64::from(u8::from(acts.is_empty()));
        later(acts, pause)
    })
}

pub(super) fn still(source: &str, size: [f64; 2], values: &[(&str, Vec<u8>)]) -> Page {
    let mut page = Page::start(source, size, values);
    (page.scale, page.next) = (2., 0.);
    page
}

pub(super) fn alike(name: &str, picture: &[u8], known: &[u8], most: u8) {
    if cfg!(target_os = "linux") {
        let apart = apart(picture, known).into_iter().max();
        assert!(apart <= Some(most), "{name}: {apart:?}");
    }
}

fn counter(width: u32) -> String {
    format!(
        r#"
        state count = 0
        VStack {{
            Text("Pressed \(count) times")
            Button("Press me").frame(width: {width}, height: 60).onTap {{ count += 1 }}
            if count == 0 {{ Text("Leaves").transition("fade/3/linear|fade/3/linear") }}
        }}
        "#
    )
}

#[test]
fn a_page_is_drawn_after_presses_that_change_its_state() {
    let source = r#"
        state count = 0
        VStack(spacing: 16) {
            Text("Pressed \(count) times")
            Button("Press me").frame(width: 400, height: 100).onTap { count += 1 }
        }
    "#;
    let _guard = exclusive();
    let steps = click(200., 150.).into_iter().chain(click(200., 150.));
    let (page, _, picture) = film(still(source, SIZE, &[]), steps.collect());
    assert_eq!(page.value("count"), int(2));
    alike("presses", &picture, &known("testTheRustPageDrawsAsSwiftAfterPressesThatChangeItsState")[0].picture, 0);
}

#[test]
fn a_field_with_padding_is_as_tall_as_recorded() {
    let _guard = exclusive();
    let known = known("testAFieldWithPaddingIsAsTallAsInSwift");
    let looks = [".padding(leading: 30)", ".padding(h: 16)", ".padding(leading: 4, trailing: 30)"];
    assert_eq!(known.len(), looks.len());
    for (look, known) in looks.iter().zip(&known) {
        let fields = [120, 128, 140, 200].map(|width| {
            format!(r##"TextField("Note", text: $note).lineLimit(4){look}.background("#C0D8F0").frame(width: {width})"##)
        });
        let source = format!("state count = 0\nstate note = \"hello wonderful world of things\"\nHStack {{ {} }}", fields.join("; "));
        alike(look, &play(still(&source, [640., 100.], &[]), vec![]).1, &known.picture, 0);
    }
}

#[test]
fn a_page_in_a_part_of_another_page_is_drawn_and_takes_presses() {
    let _guard = exclusive();
    let mut page = still(&counter(200), [240., 160.], &[]);
    let whole = r#"VStack { Text("Above"); Media("screen:child").frame(width: 240, height: 160) }"#;
    page.around = Some((still(whole, SIZE, &[]).into(), "screen:child"));
    let (page, _, picture) = film(page, click(120., 108.).into());
    assert_eq!(page.value("count"), int(1));
    alike("part", &picture, &known("testARustPageInAPartOfAnotherPageDrawsAsSwiftAndTakesPresses")[0].picture, 0);
}

#[test]
fn a_change_with_a_time_moves_on_the_page() {
    let source = r##"
        import app
        state count = 0
        state on = false
        state far = 0
        on timed() { withAnimation(0.4) { on = !on } }
        on plain() { on = !on }
        on slide() { withAnimation(0.4) { far = far == 0 ? 60 : 0 } }
        on two() { withAnimation(0.2) { on = !on }; withAnimation(0.6) { far = 60 } }
        ZStack(alignment: .topLeading) {
            Rect().fill("#ff0000").frame(width: 60, height: 40).offset(x: on ? 200 : 20, y: 20).opacity(on ? 1 : 0.3)
            Rect().fill("#0000ff").frame(width: 60, height: 40).offset(x: 20 + far + app.room(), y: 90)
            if on { Rect().fill("#00ff00").frame(width: 60, height: 40).offset(x: 20, y: 160).transition("|fade") }
        }.frame(width: 400, height: 240)
    "##;
    const SPRING: &str = "spring";
    const REFRESH: &str = "refresh";
    let act = |page: &mut Page, act: &str| match act {
        REFRESH => {
            ROOM.set(60);
            page.send(&[int(10), int(11), num(0.4), num(0.), text("easeOut"), list(&[])]);
        }
        SPRING => {
            let spring = [1., 157.91367041742973, 17.59291886010284, 0.].map(num);
            page.send(&[int(9), int(1), list(&[]), text(""), int(11), num(0.5), num(0.), text("spring"), list(&spring)]);
        }
        name => page.send(&[int(1), text(name), list(&[])]),
    };
    let runs: [&[(usize, &str)]; 8] = [
        &[(0, "timed")], &[(0, "plain")], &[(0, SPRING)], &[(0, "two")], &[(0, "slide"), (3, "slide")], &[(0, "plain"), (3, "timed")], &[(0, REFRESH)],
        &[(0, "timed"), (0, REFRESH)],
    ];
    let _guard = exclusive();
    let mut known = known("testAChangeWithATimeMovesOnTheRustPageAsInSwift").into_iter();
    for run in runs {
        for last in 0..13 {
            ROOM.set(0);
            let mut page = Page::open(source, SIZE);
            (page.flags, page.next) = (SHARP, 1.);
            let steps = (0..last).map(|step| {
                Box::new(move |page: &mut Page| {
                    run.iter().filter(|(at, _)| *at == step).for_each(|(_, name)| act(page, name));
                    page.next = 1. + (step + 1) as f64 * 0.06;
                }) as Step
            });
            let (page, _, picture) = film(page, steps.collect());
            let known = known.next().unwrap();
            assert!(pixels(&picture) == pixels(&known.picture), "{run:?} {last}");
            assert_eq!(page.value("count"), int(0));
        }
    }
    assert!(known.next().is_none());
}
