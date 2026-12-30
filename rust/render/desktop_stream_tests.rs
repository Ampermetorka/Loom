use super::{Label, Stream, TextStreamPlan, advance, shared_prefix};
use super::super::super::content_tests::{Stage, run};
use loom_render::{drawing::SwapMove, runtime::StateInput::{Int, Text}};

impl Stage<'_> {
    fn label(&self) -> &Label {
        self.native.labels.entries.values().next().unwrap()
    }

    fn stream(&self) -> &Stream {
        self.label().stream.as_deref().unwrap()
    }
}

#[test]
fn a_stream_keeps_the_shared_words_and_reveals_the_rest() {
    let source = r#"state text = "Reading a very long file"
VStack(align: .start) { Text(text).contentTransition("stream") }.fillWidth()"#;
    run(source, false, |stage| {
        assert!(stage.paint(1., &[(0, Text("Reading the web"))]));
        assert!(stage.swaps().iter().all(|swap| swap.motion.is_none()));
        let stream = stage.stream();
        let (old, from) = stream.source.as_ref().unwrap();
        assert_eq!(old.value, "Reading a very long file");
        let target = &stage.label().target;
        assert_eq!(*from, old.edge(8));
        assert_eq!(stream.plan.visible_prefix(0.1), target.edge(8));
        let left = old.start(0)[0];
        let caret = shared_prefix(&old.value, &target.value) as f64 * 10.;
        let prefix = advance(left, caret, old.local.width);
        assert_eq!(prefix, left + 80.);
        let measured = TextStreamPlan::new(target.local.width, 2., prefix, None);
        for (plan, edge) in [(measured, left + 80.), (stream.plan, target.edge(8))] {
            assert_eq!(plan.visible_prefix(0.1), edge);
            let placed = |time| plan.strips(time).map(|mut strip| {
                strip.left = strip.left.max(-2.).round();
                strip.right = strip.right.min(plan.right()).round();
                strip
            }).collect::<Vec<_>>();
            let before = placed(0.1);
            assert_eq!(before.len(), 1);
            assert_eq!(before[0].right, edge.round());
            let during = placed(0.3);
            assert_eq!(during[0].opacity, 1.);
            assert!(during[0].right > edge);
            assert!(during.windows(2).all(|pair| pair[0].opacity > pair[1].opacity && pair[0].right == pair[1].left));
        }
        assert!(!stage.paint(2., &[]));
        assert!(stage.label().stream.is_none());
    });
}

#[test]
fn a_text_with_a_background_streams_too() {
    let source = r##"state text = "Reading a very long file"
VStack { Text(spans: [["text": text, "background": "#2060c0"]]).contentTransition("stream").animation(0.8) }.fillWidth()"##;
    run(source, false, |stage| {
        assert!(stage.paint(1., &[(0, Text("Reading the web"))]));
        let stream = stage.stream();
        let (old, _) = stream.source.as_ref().unwrap();
        let target = &stage.label().target;
        assert!(stream.plan.visible_prefix(0.1) > old.start(0)[0]);
        assert_eq!(stream.origin, [target.local.x, target.local.y]);
        assert!(old.local.width + 2. > target.local.width);
        assert!(stream.plan.visible_prefix(0.3) > stream.plan.visible_prefix(0.1));
        assert!(!stage.paint(2., &[]));
        assert!(stage.label().stream.is_none());
    });
}

#[test]
fn an_interrupted_stream_goes_on_from_what_is_shown() {
    let source = r#"state text = "one"
VStack(align: .start) { Text(text).contentTransition("stream") }.fillWidth()"#;
    run(source, false, |stage| {
        assert!(stage.paint(1., &[(0, Text("two words that are long"))]));
        assert!(stage.paint(1.25, &[]));
        let shown = stage.stream().plan.visible_prefix(0.25);
        assert!(stage.paint(1.25, &[(0, Text("two words that are longer"))]));
        let stream = stage.stream();
        assert!(stream.source.is_none());
        assert_eq!(stream.plan.wait, 0.);
        assert_eq!(stream.plan.visible_prefix(0.), shown);
    });
}

#[test]
fn a_streamed_number_fades_and_right_to_left_text_starts_over() {
    run(r#"state n = 5
VStack { Text("\(n) files").contentTransition("stream") }"#, false, |stage| {
        assert!(stage.paint(1., &[(0, Int(6))]));
        assert!(stage.label().stream.is_none());
        assert_eq!(stage.swaps()[0].motion.unwrap().movement, SwapMove::Fade);
        assert!(!stage.paint(1.15, &[]));
    });
    run("state text = \"a א b\"\nVStack { Text(text).contentTransition(\"stream\") }", false, |stage| {
        assert!(stage.paint(1., &[(0, Text("a א c"))]));
        assert_eq!(stage.stream().plan.visible_prefix(0.), -2.);
        stage.surface.reduces_motion = true;
        assert!(!stage.paint(1.1, &[(0, Text("a א d"))]));
    });
}

#[test]
fn a_plain_screen_follows_nothing() {
    run(r#"state n = 1
VStack { Text("\(n)") Image("icon.a") }"#, false, |stage| {
        assert!(!stage.paint(1., &[(0, Int(2))]));
        assert!(stage.swaps().is_empty());
        assert!(stage.native.labels.entries.is_empty());
        assert!(!stage.tracks_counters());
    });
}
