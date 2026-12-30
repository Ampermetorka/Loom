use super::super::content_tests::{Stage, run};
use loom_render::{motion::{ContentPose, CounterRoll}, runtime::StateInput::Int};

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
