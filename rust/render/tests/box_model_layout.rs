#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Tree,
    },
    model::{Frame, Trust},
    page::{HostPlacement, Page, Surface},
};

struct Fixed;
impl AccessHost for Fixed {}
impl TextHost for Fixed {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let w = item.text.chars().count() as f64 * 7.;
        let size = if width.is_finite() && w > width && width > 0. {
            Size { width, height: 16. * (w / width).ceil() }
        } else {
            Size { width: w, height: 16. }
        };
        TextAnswer { size, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

struct Layout(Box<Page<'static>>);

impl Layout {
    fn new(source: &str, width: f64, height: f64) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let page = Page::prepare_hosted(
            &bytes,
            Trust::Untrusted,
            &[],
            None,
            &[],
            Default::default(),
            Surface::default(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            Default::default(),
            &mut Fixed,
        )
        .unwrap();
        let mut layout = Self(page);
        layout.place(width, height, None);
        layout
    }

    fn place(&mut self, width: f64, height: f64, elastic: Option<(u32, f64)>) {
        let surface = Surface {
            viewport: Size { width, height },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let previous = elastic.map(|(scroll, y)| {
            let layout = self.0.snapshot().unwrap().layout;
            let item = &self.0.session().instances()[layout.instance(scroll).unwrap() as usize];
            (item.node.0, Some(item.identity.0), [0., y, -1., -1., 0., f64::NAN], true, false)
        });
        let options = HostPlacement {
            heights: vec![],
            curve: None,
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            fractional: false,
            margin: 250.,
            least_pass_limit: 16_384,
            measures_per_view: 64,
        };
        self.0
            .place_host_frames(&mut Fixed, surface, options, previous.as_slice(), vec![], (false, 0, None))
            .unwrap();
    }

    fn tree(&self) -> &Tree {
        &self.0.snapshot().unwrap().layout.layout.tree
    }

    fn find(&self, id: &str) -> u32 {
        let layout = self.0.snapshot().unwrap().layout;
        let session = self.0.session();
        let at = (0..session.instances().len())
            .find(|&i| layout.instance_has_id(session, i as u32, id).unwrap())
            .unwrap();
        layout.element(at).unwrap()
    }

    fn frame(&self, id: &str) -> Frame {
        self.tree().n(self.find(id)).frame
    }

    fn root(&self) -> u32 {
        self.0.snapshot().unwrap().layout.root()
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

#[test]
fn circle_uses_its_height_in_a_horizontal_scroll_view() {
    let root = Layout::new(
        r#"
ScrollView(.horizontal) {
    Circle().frame(height: 24).id("dot")
    Circle().frame(width: 16, height: 28).id("next")
}.frame(width: 30, height: 28)
"#,
        30.,
        28.,
    );
    let dot = root.frame("dot");
    assert_eq!((dot.width, dot.height), (24., 24.));
    assert_eq!(root.frame("next"), rect(24., 0., 16., 28.));
    assert_eq!(root.tree().content(root.root()).width, 40.);
}

#[test]
fn taller_scroll_view_that_once_rubber_banded_stays_within_its_content() {
    let mut root = Layout::new(
        r#"
ScrollView {
    Rect().frame(height: 500)
}.id("scroll")
"#,
        100.,
        200.,
    );
    let scroll = root.find("scroll");
    root.place(100., 300., Some((scroll, 300.)));
    assert_eq!(root.tree().offset(scroll).y, 200.);
    root.place(100., 350., Some((scroll, 220.)));
    assert_eq!(root.tree().offset(scroll).y, 170.);
}

#[test]
fn natural_scroll_height_includes_both_content_insets() {
    let root = Layout::new(
        r#"
VStack(spacing: 0) {
    ScrollView {
        Rect().frame(height: 30).id("row")
    }.contentInsets(top: 4, bottom: 6).padding(v: 5).id("scroll")
    Rect().frame(height: 10).id("footer")
}
"#,
        200.,
        f64::INFINITY,
    );
    let scroll = root.find("scroll");
    assert_eq!(root.frame("row").y, 9.);
    assert_eq!(root.tree().n(scroll).frame.height, 50.);
    assert_eq!(root.tree().content(scroll).height, 50.);
    assert_eq!(root.tree().max_offset(scroll), 0.);
    assert_eq!(root.frame("footer").y, 50.);
}

#[test]
fn grid_cells_with_a_frame_keep_their_size() {
    let root = Layout::new(
        r#"
Grid(columns: 2, spacing: 10) {
    Circle().frame(width: 28, height: 28).id("dot")
    Text("Short").frame(height: 20).id("short")
    Rect().frame(width: "50%", height: 40).id("half")
    Rect().frame(height: 60).margin(h: 5).id("tall")
    Text("Free").id("free")
    Rect().frame(width: 150, height: 30).id("wide")
    Rect().frame(width: "100%", height: "infinity").id("filling")
    Rect().frame(width: 20, height: 24).id("small")
}.frame(width: 210)
"#,
        210.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("dot"), rect(0., 0., 28., 28.));
    assert_eq!(root.frame("short"), rect(110., 0., 100., 20.));
    assert_eq!(root.frame("half"), rect(0., 38., 50., 40.));
    assert_eq!(root.frame("tall"), rect(115., 38., 90., 60.));
    assert_eq!(root.frame("free"), rect(0., 108., 100., 30.));
    assert_eq!(root.frame("wide"), rect(110., 108., 100., 30.));
    assert_eq!(root.frame("filling"), rect(0., 148., 100., 24.));
    assert_eq!(root.frame("small"), rect(110., 148., 20., 24.));
    assert_eq!(root.tree().n(root.root()).frame.height, 172.);
}

#[test]
fn wrap_remeasures_fill_child_when_margins_force_a_new_row() {
    let root = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 120, height: 20)
    Rect().frame(height: 30).frame(minWidth: 70).fillWidth().margin(h: 8).id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("field"), rect(8., 24., 184., 30.));
}

#[test]
fn wrap_fill_child_takes_the_rest_of_its_row() {
    let root = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(width: 60, height: 20).id("b")
    Rect().frame(height: 30).frame(minWidth: 50).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(root.frame("field"), rect(128., 0., 72., 30.));
    let wrapped = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(width: 60, height: 20).id("b")
    Rect().frame(height: 30).frame(minWidth: 80).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(wrapped.frame("field"), rect(0., 24., 200., 30.));
    let plain = Layout::new(
        r#"
Wrap(spacing: 4) {
    Rect().frame(width: 60, height: 20).id("a")
    Rect().frame(height: 30).fillWidth().id("field")
}.frame(width: 200)
"#,
        200.,
        f64::INFINITY,
    );
    assert_eq!(plain.frame("field"), rect(0., 24., 200., 30.));
}

#[test]
fn wrap_keeps_its_row_with_a_fractional_spacing() {
    let root = Layout::new(
        r#"
VStack(spacing: 0, alignment: .leading) {
    Wrap(spacing: 4.4) {
        Rect().frame(width: 40, height: 20)
        Rect().frame(width: 40, height: 20).id("last")
    }
    Rect().frame(width: 10, height: 10).id("next")
}.fillWidth()
"#,
        300.,
        f64::INFINITY,
    );
    assert!((root.frame("last").x - 44.4).abs() <= 0.001);
    assert_eq!(root.frame("last").y, 0.);
    assert_eq!(root.frame("next").y, 20.);
}

#[test]
fn eager_grid_honors_row_spacing_cell_height_and_min_cell_width() {
    let spaced = Layout::new(
        r#"
Grid(columns: 2, spacing: 10, rowSpacing: 24, cellHeight: 30) {
    Rect().id("a")
    Rect().id("b")
    Rect().id("c")
}.id("grid")
"#,
        110.,
        f64::INFINITY,
    );
    assert_eq!(spaced.frame("a"), rect(0., 0., 50., 30.));
    assert_eq!(spaced.frame("b"), rect(60., 0., 50., 30.));
    assert_eq!(spaced.frame("c"), rect(0., 54., 50., 30.));
    assert_eq!(spaced.frame("grid").height, 84.);
    let adaptive = Layout::new(
        r#"
Grid(minCellWidth: 80, spacing: 10) {
    Rect().frame(height: 20).id("first")
    Rect().frame(height: 20).id("second")
    Rect().frame(height: 20).id("third")
}
"#,
        260.,
        f64::INFINITY,
    );
    assert_eq!(adaptive.frame("first").y, 0.);
    assert_eq!(adaptive.frame("second").y, 0.);
    assert_eq!(adaptive.frame("third").y, 0.);
    assert!((adaptive.frame("third").width - 80.).abs() <= 0.01);
}
