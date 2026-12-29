use super::*;

const PROGRESS: &str = r#"
    Slider(0, min: 0, max: 100, lineWidth: 3).linear(["live": false, "scrubUsesControlWidth": true])
        .padding(h: 20).frame(width: 200, height: 40)
        .onScrub { emit("progress", phase, value) }
        .onChange { emit("seek", newValue) }
"#;

impl Page {
    fn hold(&mut self, at: [f64; 2]) {
        self.point(at, &[int(6), num(at[0]), num(at[1]), num(4.)]);
    }

    fn exit(&mut self) {
        self.input(&[num(0.), num(0.), int(0), flag(true)], &[list(&[int(2)]), list(&[int(2), vec![0]])]);
    }

    fn cancel(&mut self) {
        self.point([0., 0.], &[int(7), flag(true)]);
    }

    fn cursor(&mut self, at: [f64; 2]) -> Option<u32> {
        let look = self.observe(&[text("pointer"), num(at[0]), num(at[1]), flag(false)]);
        let kind = u32::from_le_bytes(look[1..5].try_into().unwrap());
        (kind != u32::MAX).then_some(kind)
    }

    fn looks(&mut self, at: [f64; 2], event: &[Vec<u8>]) -> Vec<Option<u32>> {
        let place = list(&[num(at[0]), num(at[1]), int(0), flag(true)]);
        let packet = [b"LPI1".to_vec(), list(&[self.surface(), list(&[]), place, list(&[list(event)])])].concat();
        let reply = read(loom_bridge::loom_page_input(self.id, packet.as_ptr(), packet.len()));
        let mut looks = Reader(&reply[5..]);
        (0..looks.count())
            .map(|_| {
                assert_eq!(looks.take(1), [1]);
                Some(looks.count() as u32).filter(|&look| look != u32::MAX)
            })
            .collect()
    }
}

fn heard(rows: &str, act: impl Fn(&mut Page)) -> Vec<String> {
    let mut page = Page::open(&format!("VStack(spacing: 0) {{ {rows} }}"), [200., 80.]);
    page.frame(0.);
    act(&mut page);
    page.frame(1.);
    std::mem::take(&mut page.calls)
}

#[test]
fn a_playback_preview_follows_the_pointer_and_leaves_once() {
    for tip in ["", r#".tooltip("Play")"#] {
        let volume = r#"Slider(0, min: 0, max: 100, lineWidth: 3).linear(["live": true]).frame(width: 200, height: 40).onScrub { emit("volume", phase, value) }"#;
        let heard = heard(&format!("{PROGRESS}{volume}.onChange {{}}{tip}"), |page| {
            for at in [[50., 20.], [50., 30.], [100., 20.]] {
                page.hover(at);
            }
            page.point([150., 20.], &[int(2), num(150.), num(20.), vec![0], flag(true)]);
            page.hover([150., 60.]);
            page.exit();
            page.exit();
        });
        let known = ["progress hover 25", "progress hover 50", "progress hover 75", "progress hover null", "volume hover 75", "volume hover null"];
        assert_eq!(heard, known, "{tip}");
    }
}

#[test]
fn a_press_with_or_without_a_prior_move_keeps_the_preview_through_an_outside_drag() {
    for moved in [false, true] {
        let heard = heard(&format!(r#"{PROGRESS} Rect().frame(width: 200, height: 40).tooltip("Play")"#), |page| {
            if moved {
                page.hover([50., 20.]);
            }
            page.down([50., 20.]);
            page.hold([100., 20.]);
            page.hold([140., 120.]);
            page.up([140., 120.]);
            page.exit();
        });
        let known = [
            "progress hover 25", "progress start null", "progress move null", "progress hover 50", "progress move 50", "progress hover 70", "progress move 70",
            "progress end null", "seek 75", "progress move null", "progress hover null",
        ];
        assert_eq!(heard, known, "{moved}");
    }
}

#[test]
fn cancelling_a_drag_still_lets_the_pointer_leave_without_seeking() {
    let heard = heard(&format!("{PROGRESS} Rect().frame(width: 200, height: 40)"), |page| {
        page.down([50., 20.]);
        page.hold([100., 20.]);
        page.cancel();
        page.exit();
    });
    let known =
        ["progress hover 25", "progress start null", "progress move null", "progress hover 50", "progress move 50", "progress end null", "progress hover null"];
    assert_eq!(heard, known);
}

#[test]
fn the_pointer_has_the_shape_of_what_is_under_it() {
    let button = r#"Rect().frame(width: 100, height: 40).cursor("pointingHand").onTap {}"#;
    let cases = [
        (
            r#"VStack(alignment: .leading, spacing: 0) { Text("Readable text").selectable().frame(height: 20); BUTTON }.cursor("crosshair")"#,
            "+++ +++ +++ +++ +++ +++ +++ II+ II+ HH+ HH+ HH+ HH+ +++ +++ +++ +++ +++ +++ +++ ++++",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { Text { Span("Go "); Span("somewhere").link("https://telegram.org") }.font(size: 16).frame(height: 40); BUTTON }"#,
            "... ... ... ... ... ... ... ... ... ... HH. HH. HH. HH. ... ... ... ... ... ... ....",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { Text { Span("Hidden words").spoiler() }.font(size: 16).frame(height: 40); BUTTON }"#,
            "... ... ... ... ... ... ... ... ... ... HH. HH. HH. HH. ... ... ... ... ... ... ....",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { BUTTON.tooltip("Open"); Rect().frame(width: 100, height: 40).cursor("crosshair").onHover {} }"#,
            "... ... ... ... ... ... HH. HH. HH. HH. ++. ++. ++. ++. ... ... ... ... ... ... ....",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { Rect().frame(width: 100, height: changed ? 20 : 40).cursor("crosshair"); BUTTON.busy(changed) }"#,
            "... ... ... ... ... ... ++. ++. ++. ++. HH. HH. HH. HH. ... ... ... ... ... ... ....",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { if !changed { BUTTON }; Slider(0.5, min: 0, max: 1).frame(width: 200, height: 40).onChange {}; Rect().frame(width: 100, height: 40).cursor("iBeam") }"#,
            "... ... ... ... HH. HH. HH. HH. ... ... ... ... II. II. II. II. ... ... ... ... ....",
        ),
        (
            r#"VStack(alignment: .leading, spacing: 0) { StepSlider(value: 1, steps: ["S", "M", "L"]).frame(width: 200, height: 60).disabled(changed).onChange {}; BUTTON }"#,
            "... ... ... ... ... ... ... ... ... H.. H.. HH. HH. HH. HH. ... ... ... ... ... ....",
        ),
    ];
    for (source, known) in cases {
        let source = source.replace("BUTTON", button);
        let mut page = Page::open(&format!("state changed = false\n{source}"), SIZE);
        page.frame(0.);
        let shape = |page: &mut Page, at| {
            page.frame(page.now + 1.);
            match page.cursor(at) {
                None => '.',
                Some(1) => 'H',
                Some(2) => 'I',
                Some(7) => '+',
                Some(kind) => panic!("{kind}"),
            }
        };
        let mut line = String::new();
        for y in 0..20 {
            for x in [10., 60., 150.] {
                let at = [x, 5. + 10. * f64::from(y)];
                page.hover(at);
                line.push(shape(&mut page, at));
            }
            line.push(' ');
        }
        for y in [10., 30.] {
            page.set("changed", flag(false));
            page.hover([20., y]);
            line.push(shape(&mut page, [20., y]));
            page.set("changed", flag(true));
            line.push(shape(&mut page, [20., y]));
        }
        assert_eq!(line, known, "{source}");
    }
}

#[test]
fn rust_owns_immediate_and_retired_presses() {
    for (behavior, known) in [("", vec!["chosen"]), (".tapOnPress()", vec!["chosen", "chosen"])] {
        let source = format!(
            r#"
                state live = true
                on retire() {{ live = false }}
                if live {{ Rect().fill(.gray).frame(width: 100, height: 60){behavior}.onTap {{ emit("chosen") }} }}
                else {{ Rect().fill(.red).frame(width: 100, height: 60).onTap {{ emit("other") }} }}
            "#
        );
        let mut page = Page::open(&source, [100., 60.]);
        page.frame(0.);
        page.frame(1.);
        page.click([50., 30.]);
        assert_eq!(page.calls, ["chosen"]);
        page.down([50., 30.]);
        page.send(&[int(1), text("retire"), list(&[])]);
        assert_eq!(page.changed, [0]);
        page.frame(2.);
        page.up([50., 30.]);
        assert_eq!(page.calls, known);
        page.click([50., 30.]);
        assert_eq!(page.calls.last().unwrap(), "other");
    }
}

#[test]
fn a_press_colors_the_view_it_takes_and_a_disabled_view_takes_none() {
    let source = r#"
        state count = 0
        state other = 0
        VStack(spacing: 0) {
            Text("\(count) \(other)").frame(width: 400, height: 60)
            Text("Press").frame(width: 400, height: 60).background(.gray).pressColor(.red).onTap { count += 1 }
            Text("Off").frame(width: 400, height: 60).pressColor(.red).disabled(true)
            Text("Row").frame(width: 400, height: 60).cursor("pointingHand").onTap { other += 1; emit("check") }
        }.frame(width: 400, height: 300, alignment: .top)
    "#;
    let mut page = Page::open(source, [400., 300.]);
    let shapes = [30., 90., 150., 210., 270.].map(|y| {
        page.hover([200., y]);
        page.frame(page.now + 1.);
        page.cursor([200., y])
    });
    assert_eq!(shapes, [None, None, None, Some(1), None]);
    let press = |y| [int(0), num(200.), num(y), int(1)];
    assert!(matches!(page.looks([200., 90.], &press(90.))[..], [Some(_)]));
    assert_eq!(page.looks([0., 0.], &[int(7)]), [None]);
    assert_eq!(page.looks([200., 150.], &press(150.)), []);
}
