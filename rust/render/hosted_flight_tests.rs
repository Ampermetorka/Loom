use super::*;

const NULL: &[u8] = &[0];
const TARGET: &str = r##"Rect().fill("#2020c0").frame(width: 50, height: 40).flightTarget("send", hold: 0.5)"##;

thread_local! {
    static DECK: Cell<u64> = const { Cell::new(0) };
    static LANDING: Cell<usize> = const { Cell::new(0) };
}

fn tell(id: u64, command: &[Vec<u8>]) -> loom_bridge::LoomBridgeAnswer {
    let packet = [b"LPS1LPI1".to_vec(), list(command)].concat();
    loom_bridge::loom_page_advance(id, packet.as_ptr(), packet.len())
}

fn open_deck(flies: bool) {
    let deck = if flies { tell(0, &[text("flightDeck")]).id } else { 0 };
    loom_bridge::loom_bridge_free(DECK.replace(deck));
}

impl Page {
    fn launch(&mut self) {
        self.launch_from(NULL.to_vec());
    }

    fn launch_hiding(&mut self) {
        let field = Reader(&self.observe(&[text("namedLayer"), text("field")])).whole();
        self.launch_from(list(&[int(self.id as i64), int(field)]));
        self.fly();
    }

    fn launch_from(&mut self, hides: Vec<u8>) {
        let deck = DECK.get();
        if deck == 0 {
            return;
        }
        let drop = list(&[num(1.), num(0.15), num(0.15), flag(false)]);
        read(tell(deck, &[
            text("launch"), num(self.next), text("send"), list(&[20., 10., 100., 30.].map(num)), num(0.), NULL.to_vec(), list(&[]),
            flag(false), num(1.), drop, NULL.to_vec(), hides, list(&[int(self.id as i64)]),
        ]));
    }

    fn fly(&mut self) {
        self.frame(self.next);
        let deck = DECK.get();
        if deck == 0 {
            return self.tick();
        }
        let (now, way) = (num(self.next), list(&[1., 0., 0., 1., 0., 0.].map(num)));
        let visible = list(&[0., 0., self.size[0], self.size[1]].map(num));
        self.request(&[text("catch"), int(deck as i64), now.clone(), now.clone(), way, visible]);
        read(tell(deck, &[text("step"), now.clone(), list(&[int(self.id as i64)])]));
        let reply = self.observe(&[text("conceal"), list(&[]), int(deck as i64), num(0.), num(0.), now]);
        LANDING.set(Reader(&reply[1..]).count());
        self.tick();
    }

    fn land(&mut self) {
        self.launch();
        self.call("turn");
        self.fly();
    }

    fn toggle(&mut self) {
        self.call("turn");
        self.fly();
    }
}

#[test]
fn a_target_is_drawn_whole_while_the_views_around_it_hide_it() {
    let place = ".frame(width: 50, height: 40, alignment: .topLeading).margin(leading: 30, top: 20)";
    let (whole, under) = (shape(BLUE, 30., 20., 50., 40.), shape(GREEN, 0., 0., 100., 100.));
    let swap = |transition: &str| {
        format!(r##"ZStack(alignment: .topLeading) {{ ZStack {{ if on {{ {TARGET} }} else {{ Rect().frame(width: 50, height: 40).opacity(0) }} }}{place}.contentTransition("{transition}") }}"##)
    };
    for (view, rest) in [
        (format!("ZStack {{ {TARGET} }}{place}.opacity(0)"), vec![under]),
        (format!("ZStack {{ {TARGET} }}{place}.clip().offset(x: -600)"), vec![under]),
        (
            format!("ZStack(alignment: .topLeading) {{ {TARGET}.margin(leading: 40) }}.frame(width: 50, height: 40, alignment: .topLeading).clip().margin(leading: -10, top: 20)"),
            vec![under, shape(BLUE, 30., 20., 10., 40.)],
        ),
        (swap("fade"), vec![under, whole]),
        (swap("pushFromRight"), vec![under, whole]),
    ] {
        let views = format!(r##"Rect().fill("#20a020").frame(width: 100, height: 100); if on {{ {view} }}; Rect().fill("#20a020").frame(width: 10, height: 10)"##);
        let opened = || {
            open_deck(true);
            open(&views)
        };
        let seen = watch(&views, opened, &[
            after(0.1, Page::launch, [under]),
            after(0.1, Page::land, [under, whole]),
            after(0.3, Page::fly, [under, whole]),
            after(0.3, Page::fly, rest),
        ]);
        assert!(seen > 1, "{views}");
    }
}

type Turn = (f64, fn(&mut Page), bool);

fn looks_as_at_rest(name: &str, open: impl Fn() -> Page, turns: &[Turn], apart_by: u8) {
    let _guard = exclusive();
    let mut seen = std::collections::HashSet::from([play(open(), Vec::new()).1]);
    for count in 1..=turns.len() {
        let [flying, resting] = [true, false].map(|flies| {
            open_deck(flies);
            LANDING.set(0);
            let steps = turns[..count].iter().map(|&(wait, act, _)| {
                Box::new(move |page: &mut Page| {
                    page.next = page.now + wait;
                    act(page);
                }) as Step
            });
            let (page, _, picture) = film(open(), steps.collect());
            assert_eq!(LANDING.get() > 0, flies && turns[count - 1].2, "{name}, step {count}");
            (picture, page.heard.clone(), page.wake)
        });
        assert_eq!((flying.1, flying.2), (resting.1, resting.2), "{name}, step {count}");
        let most = apart(&flying.0, &resting.0).into_iter().max().unwrap();
        assert!(most <= apart_by, "{name}, step {count}: {most}");
        seen.insert(resting.0);
    }
    assert!(seen.len() > 1, "{name}");
}

#[test]
fn a_view_in_the_air_looks_and_moves_as_it_does_at_rest() {
    let place = ".margin(leading: 30, top: 20)";
    let fades = r#".transition("fade/1/linear|fade/1/linear")"#;
    let hover = |page: &mut Page| {
        page.hover([50., 40.]);
        page.fly();
    };
    let (land, wait, turn): (fn(&mut Page), fn(&mut Page), fn(&mut Page)) = (Page::land, Page::fly, Page::toggle);
    let once: &[Turn] = &[(0.1, land, true), (0.3, wait, true), (0.4, wait, false)];
    for (name, views, turns) in [
        ("a neighbour that fades out", format!(r##"if !on {{ Rect().fill("#20a020").frame(width: 60, height: 60).margin(leading: 120, top: 20){fades} }}; if on {{ {TARGET}{place} }}"##), once),
        ("a view that enters", format!("if on {{ {TARGET}{place}{fades} }}"), once),
        ("a view that leaves", format!("if on {{ {TARGET}{place}{fades} }}"), &[(0.1, land, true), (0.2, wait, true), (0.1, turn, false), (0.2, wait, false)]),
        ("a view under the pointer", format!(r##"if on {{ {}{place} }}"##, TARGET.replace(".frame", r##".hoverColor("#20a020").frame"##)), &[(0.1, land, true), (0.1, hover, true), (0.4, wait, false)]),
    ] {
        looks_as_at_rest(name, || open(&views), turns, 0);
    }
    for matrix in ["[2, 0, 0, 1, 20, 10]", "[1, 0, 0.5, 1, 20, 10]", "[0.8, 0.6, -0.6, 0.8, 30, 10]"] {
        let turned = format!(".transform(matrix: {matrix})");
        for (name, own, around) in [("target", format!(".cornerRadius(12){turned}"), ""), ("container", String::new(), turned.as_str())] {
            let look = TARGET.replace(".flightTarget", &format!("{own}.flightTarget"));
            let views = format!("if on {{ ZStack(alignment: .topLeading) {{ {look} }}.frame(width: 60, height: 40, alignment: .topLeading){around}.margin(leading: 60, top: 30) }}");
            looks_as_at_rest(&format!("{name} {matrix}"), || open(&views), once, 4);
        }
    }
}

#[test]
fn a_hidden_source_stays_hidden_while_it_leaves() {
    let views = r##"Rect().fill("#20a020").frame(width: 100, height: 100);
        if !on { Rect().fill("#2020c0").frame(width: 50, height: 40).offset(x: 30, y: 20).flightSource("send").id("field").transition("fade/1/linear|fade/1/linear") }"##;
    let (whole, under) = (shape(BLUE, 30., 20., 50., 40.), shape(GREEN, 0., 0., 100., 100.));
    let opened = || {
        open_deck(true);
        open(views)
    };
    let seen = watch("a hidden source", opened, &[
        after(0.1, Page::fly, [under, whole]),
        after(0.1, Page::launch_hiding, [under]),
        after(0.1, Page::toggle, [under]),
        after(0.3, Page::fly, [under]),
    ]);
    assert_eq!(seen, 2);
}

#[test]
fn a_target_flies_above_every_document() {
    let inner = format!("if on {{ {}.offset(x: 30, y: 20) }}", TARGET.replace(".flightTarget", ".opacity(0.6).flightTarget"));
    let inner = format!("ZStack(alignment: .topLeading) {{ {inner} }}.fillWidth().fillHeight().opacity(0.5)");
    let outer = r##"ZStack(alignment: .topLeading) { Media("screen:part").fillWidth().fillHeight(); Rect().fill("#20a020").frame(width: 60, height: 100) }.fillWidth().fillHeight()"##;
    let opened = || {
        open_deck(true);
        let mut page = open(&inner);
        let mut around = Page::open(outer, SMALL.map(f64::from));
        (around.flags, around.next) = (SHARP, 1.);
        page.around = Some((around.into(), "screen:part"));
        page
    };
    let (under, flying) = (shape(GREEN, 0., 0., 60., 100.), Shape { opacity: 0.6, ..shape(BLUE, 30., 20., 50., 40.) });
    let seen = watch("a target of a nested page", opened, &[
        after(0.1, Page::fly, [under]),
        after(0.1, Page::land, [under, flying]),
        after(0.6, Page::fly, [Shape { opacity: 0.3, ..flying }, under]),
    ]);
    assert_eq!(seen, 3);
}

fn play_ground(rules: &str, views: &str) -> Page {
    let source = format!(
        r##"
import g3d
pixels squareArt(palette: ["b": "#2020c0"], size: [1, 1], data: "b")
spritesheet square(image: "squareArt", frame: 1, clips: ["idle": ["frames": [0], "fps": 0]])
state on = false
state top = 0
state from = null
on turn() {{ on = !on }}
on move() {{ withAnimation(0.2) {{ top = 40 }} }}
{rules}
ZStack(alignment: .topLeading) {{ {views} }}.fillWidth().fillHeight().background("#ffffff")
"##
    );
    let mut page = Page::open(&source, SMALL.map(f64::from));
    (page.flags, page.next) = (SHARP, 1.);
    page
}

#[test]
fn a_world_and_its_timers_go_on_in_the_air() {
    let burn = |page: &mut Page| {
        page.observe(&[text("timerWall"), num(1000. + page.next)]);
        page.fly();
    };
    let light = |page: &mut Page| {
        page.observe(&[text("timerWall"), num(1000. + page.next)]);
        page.land();
    };
    let body = TARGET.replace(".flightTarget", r#".offset(x: 30, y: 20).body(.dynamic).id("box").flightTarget"#);
    let game = TARGET.replace(".flightTarget", ".offset(x: 10, y: 5).flightTarget");
    let camera = "Physics(gravity: [0, 0], bounds: false, camera: .fixed(at: [60, 30], zoom: 2))";
    let (land, wait): (fn(&mut Page), fn(&mut Page)) = (Page::land, Page::fly);
    let on = |views: &str| format!("{{ if on {{ {views} }} }}.frame(width: 240, height: 120)");
    for (name, rules, views, turns) in [
        ("a body", "", format!("Physics(gravity: [100, 200]) {}", on(&body)), &[(0.1, land, true), (0.2, wait, true), (0.4, wait, false)] as &[Turn]),
        ("a view under a camera", "", format!("{camera} {}", on(&game)), &[(0.1, land, true), (0.1, wait, true), (0.5, wait, false)]),
        ("a sprite under a camera", "", format!("{camera} {}", on(r#"Sprite("square", scale: 20).offset(x: 10, y: 5).flightTarget("send", hold: 0.5)"#)), &[(0.1, land, true), (0.1, wait, true), (0.5, wait, false)]),
        (
            "a ball in a scene",
            r#"on fixedTick(dt) { emit("step", dt) }"#,
            r#"if on { Scene3D(shadows: false) { Mesh(.sphere).position([0, 4, 0]).body3d(.dynamic) }.frame(width: 50, height: 40).flightTarget("send", hold: 0.5) }"#.into(),
            &[(0.05, land, true), (0.05, wait, true), (0.05, wait, true)],
        ),
        (
            "a timer",
            "",
            r#"if on { ZStack { FireTimer(deadline: 1001.4, timeout: 0.6).onChange { emit("fire", newValue) }.frame(width: 50, height: 40) }.flightTarget("send", hold: 0.5) }"#.into(),
            &[(0.1, light, true), (0.1, burn, true), (0.3, burn, true), (0.3, burn, false)],
        ),
    ] {
        looks_as_at_rest(name, || play_ground(rules, &views), turns, 0);
    }
}

#[test]
fn a_target_in_the_air_goes_on_moving() {
    let target = |look: &str| TARGET.replace(".flightTarget", &format!("{look}.flightTarget"));
    let (land, wait): (fn(&mut Page), fn(&mut Page)) = (Page::land, Page::fly);
    let shift = |page: &mut Page| {
        page.send(&[int(1), text("move"), list(&[])]);
        page.fly();
    };
    let shrink = |page: &mut Page| {
        page.size = [200., 100.];
        page.fly();
    };
    for (name, views, turns) in [
        ("an animated update", format!("if on {{ {} }}", target(".margin(top: top)")), &[(0.1, land, true), (0.1, shift, true), (0.1, wait, true), (0.4, wait, false)] as &[Turn]),
        ("a window that changes its size", format!("ZStack(alignment: .bottomTrailing) {{ if on {{ {} }} }}.fillWidth().fillHeight()", target("")), &[(0.1, land, true), (0.1, shrink, true), (0.5, wait, false)]),
    ] {
        looks_as_at_rest(name, || play_ground("", &views), turns, 0);
    }
    let views = format!(
        r#"if on {{ {TARGET}.onFlight {{ from = landing }}.keyframes(x: from ? [from.x, 0] : [], y: from ? [from.y, 0] : [], duration: 0.4, curve: "linear", since: from ? from.since : 0).margin(leading: 120, top: 70) }}"#
    );
    let opened = || {
        open_deck(true);
        play_ground("", &views)
    };
    let moving = |page: &mut Page| {
        assert!(!page.observe(&[text("frameWake"), num(page.now)]).is_empty(), "a view that moves asks for the next frame");
        page.fly();
    };
    let settled = |page: &mut Page| {
        assert!(page.observe(&[text("frameWake"), num(page.now)]).is_empty(), "a view that stands asks for nothing");
        page.fly();
    };
    watch("a target that comes from its source", opened, &[
        after(0.1, Page::launch, []),
        after(0.1, Page::land, [shape(BLUE, 20., 10., 50., 40.)]),
        after(0.2, moving, [shape(BLUE, 70., 40., 50., 40.)]),
        after(0.21, moving, [shape(BLUE, 120., 70., 50., 40.)]),
        after(0.02, settled, [shape(BLUE, 120., 70., 50., 40.)]),
        after(0.2, settled, [shape(BLUE, 120., 70., 50., 40.)]),
    ]);
}
