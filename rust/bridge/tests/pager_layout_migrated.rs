#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust as CompileTrust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::Tree,
    },
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

const VIEWPORT: Size = Size { width: 200.0, height: 120.0 };

struct ZeroHost;

impl TextHost for ZeroHost {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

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

fn take_reveal(tree: &mut Tree, pager: u32) -> Option<f64> {
    let value = std::mem::replace(&mut tree.own_scroll(pager).reveal_from, f64::NAN);
    (!value.is_nan()).then_some(value)
}

fn take_shift(tree: &mut Tree, pager: u32) -> f64 {
    std::mem::replace(&mut tree.own_scroll(pager).pager_shift, 0.0)
}

fn laid_children(tree: &mut Tree, element: u32) -> Vec<u32> {
    let laid = tree.laid(element);
    (0..laid.len()).map(|i| tree.id(laid, i)).collect()
}

#[test]
fn empty_pager_drops_previous_placement_and_pending_transition() {
    let bytes = compile_doc(
        r#"state count = 4
state page = 3
Pager(selection: $page) {
    for i in range(count) key i { Rect() }
}.padding(h: 10)"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    let update = |session: &mut Session<'_>, layout: &mut PageLayout, count: i64, page: i64| {
        session
            .step(&[Event::Set(SlotId(0), Input::Int(count)), Event::Set(SlotId(1), Input::Int(page))])
            .unwrap();
        session.show(layout, &mut ZeroHost, VIEWPORT).unwrap();
    };
    session.show(&mut layout, &mut ZeroHost, VIEWPORT).unwrap();
    let pager = layout.root();
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, 540.0);

    update(&mut session, &mut layout, 4, 1);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, 3);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, 180.0);

    layout.layout.tree.own_scroll(pager).pager_offset = 20.0;
    update(&mut session, &mut layout, 0, 1);
    assert_eq!(laid_children(&mut layout.layout.tree, pager).len(), 0);
    assert_eq!(layout.layout.tree.content(pager), Size::default());
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, 0.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.y, 0.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_offset, 0.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, -1);
    assert_eq!(take_reveal(&mut layout.layout.tree, pager), None);
    assert_eq!(take_shift(&mut layout.layout.tree, pager), 0.0);

    update(&mut session, &mut layout, 4, 2);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, 360.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, -1);
    assert_eq!(take_reveal(&mut layout.layout.tree, pager), None);
    let pages = laid_children(&mut layout.layout.tree, pager);
    let attached: Vec<bool> = pages
        .iter()
        .map(|&page| layout.layout.tree.page_attached(pager, page))
        .collect();
    assert_eq!(attached, [false, false, true, false]);

    update(&mut session, &mut layout, 4, 3);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, 2);
    assert_eq!(take_reveal(&mut layout.layout.tree, pager), Some(360.0));
}

#[test]
fn losing_the_selected_page_cancels_its_drag() {
    let bytes = compile_doc(
        r#"state count = 4
state page = 3
Pager(selection: page) {
    for i in range(count) key i { Rect() }
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    session.show(&mut layout, &mut ZeroHost, VIEWPORT).unwrap();
    let pager = layout.root();
    {
        let scroll = layout.layout.tree.own_scroll(pager);
        scroll.pager_offset = 50.0;
        scroll.pager_keep = 2;
        scroll.offset.x = 550.0;
    }
    session.step(&[Event::Set(SlotId(0), Input::Int(2))]).unwrap();
    session.show(&mut layout, &mut ZeroHost, VIEWPORT).unwrap();
    assert_eq!(layout.layout.tree.selected_page(pager), 1);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, 200.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_offset, 0.0);
    assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, -1);
    assert_eq!(take_reveal(&mut layout.layout.tree, pager), None);
}

#[test]
fn selection_during_resize_starts_on_the_outgoing_page() {
    let bytes = compile_doc(
        "state page = 3\nPager(selection: page) { Rect(); Rect(); Rect(); Rect() }.padding(h: 10)",
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    session.show(&mut layout, &mut ZeroHost, VIEWPORT).unwrap();
    let pager = layout.root();
    for (selection, width) in [(1, 120.0), (2, 301.5), (0, 240.0), (3, 160.0)] {
        let from = layout.layout.tree.scroll(pager).unwrap().offset.x;
        let shown = layout.layout.tree.selected_page(pager);
        session.step(&[Event::Set(SlotId(0), Input::Int(selection))]).unwrap();
        session
            .show(&mut layout, &mut ZeroHost, Size { width: width + 20.0, height: 120.0 })
            .unwrap();
        let pages = laid_children(&mut layout.layout.tree, pager);
        let outgoing = layout.layout.tree.n(pages[shown]).frame.x - 10.0;
        assert_eq!(layout.layout.tree.scroll(pager).unwrap().pager_keep, shown as i32);
        assert_eq!(take_reveal(&mut layout.layout.tree, pager), Some(outgoing));
        assert_eq!(take_shift(&mut layout.layout.tree, pager), outgoing - from);
        assert_eq!((outgoing - layout.layout.tree.scroll(pager).unwrap().offset.x).abs(), width);
        layout.layout.tree.own_scroll(pager).pager_keep = -1;
    }
    {
        let scroll = layout.layout.tree.own_scroll(pager);
        scroll.offset.x = 440.0;
        scroll.reveal_from = 440.0;
    }
    session.step(&[Event::Set(SlotId(0), Input::Int(2))]).unwrap();
    session
        .show(&mut layout, &mut ZeroHost, Size { width: 180.0, height: 120.0 })
        .unwrap();
    assert_eq!(take_reveal(&mut layout.layout.tree, pager), Some(440.0));
    assert_eq!(take_shift(&mut layout.layout.tree, pager), 0.0);
}

#[test]
fn selection_clamps_before_integer_conversion() {
    for selection in ["page", "$page"] {
        let bytes = compile_doc(&format!(
            "state page = 0\nPager(selection: {selection}) {{ Rect(); Rect(); Rect() }}"
        ));
        let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
        let mut layout = PageLayout::default();
        let cases: [(Input<'_>, usize); 9] = [
            (Input::Double(1.75), 1),
            (Input::Int(i64::MAX), 2),
            (Input::Int(i64::MIN), 0),
            (Input::Double(f64::MAX), 2),
            (Input::Double(-f64::MAX), 0),
            (Input::Text("NaN"), 0),
            (Input::Text("Infinity"), 2),
            (Input::Text("-Infinity"), 0),
            (Input::Text("1"), 1),
        ];
        for (value, index) in cases {
            session.step(&[Event::Set(SlotId(0), value)]).unwrap();
            session.show(&mut layout, &mut ZeroHost, VIEWPORT).unwrap();
            let pager = layout.root();
            assert_eq!(layout.layout.tree.selected_page(pager), index);
            assert_eq!(layout.layout.tree.scroll(pager).unwrap().offset.x, index as f64 * VIEWPORT.width);
            let pages = laid_children(&mut layout.layout.tree, pager);
            assert!(layout.layout.tree.page_attached(pager, pages[index]));
        }
    }
}

#[test]
fn scrolled_rows_keep_positions_when_keys_swap_before_host_placement() {
    let bytes = compile_doc(
        r#"state items = [1, 2]
VStack {
    for i in items key i {
        ScrollView { Rect().frame(height: 400) }.frame(height: 40).id("panel\(i)")
    }
}"#,
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut layout = PageLayout::default();
    let viewport = Size { width: 200.0, height: 160.0 };
    let find_panel = |session: &Session<'_>, layout: &PageLayout, key: i64| -> u32 {
        let name = format!("panel{key}");
        let values = session.values();
        let instance = (0..session.instances().len())
            .find(|&at| {
                session.instances()[at]
                    .properties
                    .slice(session.properties())
                    .unwrap_or_default()
                    .iter()
                    .any(|p| p.key == 48 && values.text(p.value).ok().as_deref() == Some(name.as_str()))
            })
            .unwrap();
        layout.element(instance).unwrap()
    };

    session.show(&mut layout, &mut ZeroHost, viewport).unwrap();
    let p1 = find_panel(&session, &layout, 1);
    let p2 = find_panel(&session, &layout, 2);
    layout.layout.tree.own_scroll(p1).offset.y = 15.0;
    layout.layout.tree.own_scroll(p2).offset.y = 75.0;
    session.show(&mut layout, &mut ZeroHost, viewport).unwrap();
    assert_eq!(layout.layout.tree.scroll(find_panel(&session, &layout, 1)).unwrap().offset.y, 15.0);
    assert_eq!(layout.layout.tree.scroll(find_panel(&session, &layout, 2)).unwrap().offset.y, 75.0);

    let swapped = [Input::Int(2), Input::Int(1)];
    session.step(&[Event::Set(SlotId(0), Input::List(&swapped))]).unwrap();
    session.show(&mut layout, &mut ZeroHost, viewport).unwrap();
    assert_eq!(layout.layout.tree.scroll(find_panel(&session, &layout, 1)).unwrap().offset.y, 15.0);
    assert_eq!(layout.layout.tree.scroll(find_panel(&session, &layout, 2)).unwrap().offset.y, 75.0);
}
