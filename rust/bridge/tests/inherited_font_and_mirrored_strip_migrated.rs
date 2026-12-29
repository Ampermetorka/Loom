#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::Kind,
    },
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

fn compile_doc(source: &str) -> Vec<u8> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: CompileTrust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

struct SegmentFontHost {
    scale: f64,
    segment_calls: usize,
}

impl TextHost for SegmentFontHost {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }

    fn segment_width(&mut self, _: &str, _: f32) -> Option<f64> {
        self.segment_calls += 1;
        Some(self.scale * 10.0)
    }
}

#[test]
fn segments_are_measured_again_when_the_font_around_them_changes() {
    let bytes = compile_doc(
        r#"state large = false
VStack { HStack { Segments(titles: ["One", "Two"], selected: 0) } }.font(size: large ? 20 : 12)"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    let viewport = Size { width: 400.0, height: 100.0 };
    let mut host = SegmentFontHost { scale: 12.0, segment_calls: 0 };

    session.show(&mut layout, &mut host, viewport).unwrap();
    let segments = (0..session.instances().len())
        .find(|&i| session.instances()[i].kind == Kind::Segments as u8)
        .unwrap();
    let initial_width = layout.layout.n(layout.element(segments).unwrap()).frame.width;
    let initial_calls = host.segment_calls;
    assert!(initial_calls > 0);
    assert!(initial_width > 0.0);

    host.scale = 20.0;
    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    session.show(&mut layout, &mut host, viewport).unwrap();
    let grown_width = layout.layout.n(layout.element(segments).unwrap()).frame.width;
    assert!(host.segment_calls > initial_calls);
    assert!(grown_width > initial_width);
}

struct StripTextHost;

impl TextHost for StripTextHost {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: max_width.min(item.text.chars().count() as f64 * 10.0),
                height: 20.0,
            },
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[test]
fn a_right_to_left_strip_starts_at_its_first_item_beside_a_list() {
    let bytes = compile_doc(
        r#"HStack {
    List { for name in ["Ann", "Alexandra"] key name { Text(name) } }
    ScrollView(.horizontal) { List(.horizontal) { for i in range(9) key i { Rect().frame(width: 60, height: 40) } } }
}"#,
    );
    let viewport = Size { width: 300.0, height: 100.0 };
    for right_to_left in [false, true] {
        let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut layout = PageLayout::default();
        layout.layout.right_to_left = right_to_left;
        session.show(&mut layout, &mut StripTextHost, viewport).unwrap();
        let strip = (0..session.instances().len())
            .find(|&i| session.instances()[i].kind == Kind::HScroll as u8)
            .unwrap();
        let element = layout.element(strip).unwrap();
        let frame = layout.layout.n(element).frame;
        let content = layout.layout.tree.content(element);
        let offset = layout.layout.tree.scroll(element).unwrap().offset.x;
        let expected = if right_to_left { content.width - frame.width } else { 0.0 };
        assert_eq!(offset, expected, "rtl={right_to_left}");
    }
}
