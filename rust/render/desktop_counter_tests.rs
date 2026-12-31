use super::super::content_tests::{Stage, run};
use loom_render::{motion::{ContentPose, CounterRoll}, runtime::StateInput::{Int, Text}};

impl Stage<'_> {
    fn roll(&self) -> Option<&CounterRoll> {
        self.native.counters.current.values().next().unwrap().roll.as_ref()
    }

    fn first_digit(&self, now: f64) -> f64 {
        self.roll().unwrap().glyphs(now).find(|glyph| glyph.text == "1").unwrap().x
    }

    pub(in super::super) fn tracks_counters(&self) -> bool {
        !self.native.counters.current.is_empty()
    }
}

#[test]
fn a_counter_rolls_only_its_changed_digit_and_then_rests() {
    run(r#"state n = 128
VStack { Text("\(n)").counter() }"#, false, |stage| {
        let initial = stage.native.resources.text.revision().unwrap();
        assert!(!stage.paint(1., &[]));
        assert_eq!(stage.native.resources.text.revision(), Some(initial));
        assert!(stage.roll().is_none());
        assert!(stage.paint(2., &[(0, Int(129))]));
        assert_eq!(stage.page.motion_schedule(), (true, f64::INFINITY));
        assert!(stage.paint(2.2, &[]));
        let glyphs: Vec<_> = stage.roll().unwrap().glyphs(2.2).collect();
        let moving: Vec<_> = glyphs.iter().filter(|glyph| glyph.pose != ContentPose::REST).map(|glyph| glyph.text).collect();
        assert_eq!(moving, ["8", "9"]);
        assert!(glyphs.last().unwrap().pose.offset > 0.);
        assert!(!stage.paint(2.5, &[]));
        assert!(stage.roll().is_none());
        let settled = stage.native.resources.text.revision().unwrap();
        for frame in 0..100 {
            assert!(!stage.paint(3. + f64::from(frame) / 60., &[]));
            assert_eq!(stage.native.resources.text.revision(), Some(settled));
            assert!(stage.roll().is_none());
        }
    });
}

#[test]
fn a_counter_rolls_beside_letters_of_any_language() {
    for rest in [" ab", " комментария", " ük", "\u{a0}000", " टिप्पणियाँ", "条评论", "\u{2212}"] {
        run(&format!("state n = 3\nVStack {{ Text(\"\\(n){rest}\").counter() }}"), false, |stage| {
            stage.paint(1., &[]);
            stage.paint(4., &[(0, Int(4))]);
            let moving: Vec<_> = stage.roll().unwrap().glyphs(4.1).filter(|glyph| glyph.pose.offset != 0.).map(|glyph| glyph.text.to_owned()).collect();
            assert_eq!(moving, ["3", "4"], "{rest}");
        });
    }
}

#[test]
fn a_counter_keeps_its_place_when_its_view_moves_again() {
    let source = r#"state n = 128
VStack { Text("\(n)").counter().frame(width: n == 129 ? 40 : 20).animation(duration: 1, curve: "linear") }.fillWidth()"#;
    run(source, false, |stage| {
        assert!(stage.paint(1., &[(0, Int(129))]));
        assert!(stage.paint(1.1, &[]));
        assert!(stage.paint(1.1, &[(0, Int(127))]));
        assert_eq!(stage.first_digit(1.1), 0.);
    });
}

#[test]
fn a_counter_that_moved_rolls_in_its_new_place() {
    let source = r#"state n = 128
state lead = 0
HStack(spacing: 0) { Rect().frame(width: lead, height: 10) Text("\(n)").counter() }"#;
    run(source, false, |stage| {
        assert!(!stage.paint(1., &[(1, Int(30))]));
        assert!(stage.paint(2., &[(0, Int(129))]));
        assert_eq!(stage.first_digit(2.), 0.);
    });
}

fn fitted_total(stage: &Stage<'_>) -> (bool, Vec<[f64; 2]>, Option<Vec<(String, f64)>>) {
    let snapshot = stage.page.snapshot().unwrap();
    let scene = snapshot.display.drawing().unwrap();
    let pie = scene.commands.iter().find_map(|command| command.pie_labels(snapshot.layout, scene)).unwrap();
    let line = pie.fitted.get().unwrap();
    (pie.rolls, line.cells.clone(), line.rolling.clone())
}

fn shown_total(stage: &Stage<'_>) -> String {
    let snapshot = stage.page.snapshot().unwrap();
    let scene = snapshot.display.drawing().unwrap();
    scene.commands.iter().find_map(|command| command.pie_labels(snapshot.layout, scene)).unwrap().text.to_owned()
}

#[test]
fn the_total_of_a_pie_rolls_from_the_digits_that_were_shown() {
    let source = r##"state total = "1.2 GB"
ZStack { PieChart([["id": "a", "count": 1, "color": "#FF3B30"]], text: total).frame(width: 300, height: 200) }"##;
    run(source, false, |stage| {
        stage.paint(4., &[]);
        let (rolls, before, rolling) = fitted_total(stage);
        assert!(!rolls && rolling.is_none());
        assert!(stage.paint(4.05, &[(0, Text("1.3 GB"))]));
        let (_, after, rolling) = fitted_total(stage);
        assert_eq!(shown_total(stage), "1.3 GB");
        assert_eq!(after.len(), 6);
        let glyphs = rolling.unwrap();
        let one = glyphs.iter().find(|(text, _)| text == "1").unwrap().1;
        assert!((one - after[0][0]).abs() < 0.01, "{one}");
        assert_eq!(before[0][0], after[0][0]);
        for step in 1..=117 {
            stage.paint(4.05 + f64::from(step) / 60., &[]);
        }
        assert!(!fitted_total(stage).0);
    });
}
