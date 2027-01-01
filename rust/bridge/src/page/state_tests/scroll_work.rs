use super::{PointerPage, ask, int, list, num, text};
use crate::{border::loom_ca_present, mac_display::{open_with_controls, slide_tests::{keep_layers, layers_on_page}}, page::queries};
use loom_runtime::{layout::tree::Kind, session::Input};

const ROWS: &str = r##"
state tall = 300
state mark = "a"
state gone = -1
VStack(spacing: 0) {
    Text(mark).frame(height: 40).fillWidth()
    ScrollView { List(spacing: 0) {
        for i in range(60) key i {
            ZStack(alignment: .topLeading) {
                Rect().fill("#3388cc").frame(width: 260, height: 200)
                VStack { Media("film\\(i)").frame(width: 120, height: 90) }.frame(width: 100, height: 80).cornerRadius(12).clip()
                Media("art\\(i)").frame(width: 12, height: 12).transition("fade|fade")
                if gone != i { Rect().fill("#20c040").frame(width: 50, height: 30).offset(x: 130, y: 90).transition("fade|fade") }
                Text("row \\(i)").offset(x: 20, y: 120)
            }.frame(height: i == 2 ? tall : 300).fillWidth()
        }
    } }.fillWidth().fillHeight().id("list")
}
"##;
const SIZE: [usize; 2] = [300, 640];
const FLAGS: usize = 16 | 16777216 | 1 << 25;

struct View {
    page: PointerPage,
    display: u64,
    context: usize,
    now: f64,
    cursor: i64,
}

impl View {
    fn open(source: &str, context: usize) -> Self {
        let page = PointerPage::at_size(source, 0, SIZE, 1000., FLAGS);
        let mut view = Self { page, display: open_with_controls(true).id, context, now: 1000., cursor: 0 };
        view.render();
        view
    }

    fn render(&mut self) {
        let bar = list(&[num(6.), vec![0], num(2.), num(3.), vec![0], vec![0], num(1.), num(0.3), vec![0]]);
        let surface = list(&[int(SIZE[0]), int(SIZE[1]), num(self.now), int(1), int(2), int(FLAGS), vec![0], int(0), vec![0], vec![0], list(&[]), list(&[num(8.), vec![1]]), vec![0], vec![0], bar]);
        ask(self.page.0, &[text("render"), surface, list(&[])]).unwrap();
        self.slots();
        assert_ne!(loom_ca_present(self.display, self.page.0, 2., self.context, Some(keep_layers), 0.), crate::FAILED);
    }

    fn slots(&mut self) {
        let kinds = [Input::Int(Kind::Media as i64)];
        let sent = queries::query(self.page.0, &[Input::Text("mediaSlots"), Input::List(&kinds), Input::Int(self.cursor), Input::Bool(false), Input::List(&[]), Input::Bool(false), Input::List(&[])]).unwrap();
        self.cursor = i64::from_le_bytes(sent[..8].try_into().unwrap());
    }

    fn step(&mut self, dy: f64, momentum: usize) {
        self.now += 1. / 120.;
        self.page.send_at(3, [100., 300.], &[num(0.), num(dy), int(0), int(momentum), vec![2], int(0), vec![2], num(0.), num(dy), int(1), num(self.now)], self.now);
    }

    fn wheel(&mut self, dy: f64, momentum: usize) {
        self.step(dy, momentum);
        self.now += 0.001;
        self.render();
    }

    fn composed(&self) -> u64 {
        crate::with_page_snapshot(self.page.0, |s| s.display.drawing().unwrap().turn()).unwrap()
    }

    fn offset(&self) -> f64 {
        crate::with_page_snapshot(self.page.0, |s| {
            let scroll = s.session.instances().iter().position(|i| i.kind == Kind::Scroll as u8).unwrap();
            s.layout.layout.offset(s.layout.element(scroll).unwrap()).y
        }).unwrap()
    }

    fn agrees(&self, when: &str) {
        let fresh = open_with_controls(true).id;
        assert_ne!(loom_ca_present(fresh, self.page.0, 2., self.context + 1, Some(keep_layers), 0.), crate::FAILED);
        let (shown, wanted) = (layers_on_page(self.display, self.context), layers_on_page(fresh, self.context + 1));
        let seen = |f: &[f64; 4]| f[1] < SIZE[1] as f64 && f[1] + f[3] > 40.;
        for (key, place) in wanted.iter().filter(|(_, place)| seen(place)) {
            let at = shown.get(key).unwrap_or_else(|| panic!("{when}: {key:?} at {place:?} is not shown"));
            assert!(at.iter().zip(place).all(|(a, b)| (a - b).abs() < 1e-6), "{when}: {key:?} stands at {at:?}, not {place:?}");
        }
        assert!(crate::free(fresh));
    }
}

impl Drop for View {
    fn drop(&mut self) { assert!(crate::free(self.display)); }
}

#[test]
fn wheel_steps_between_two_frames_compose_one_scene_also_when_the_document_hears_them() {
    let source = format!("on liveScroll(phase, y, id, t) {{ if phase != \"changed\" {{ emit(\"live\", phase) }} }}\n{ROWS}");
    let mut view = View::open(&source, 800);
    view.wheel(-20., 1);
    for frame in 0..30 {
        let (before, offset) = (view.composed(), view.offset());
        for _ in 0..3 { view.step(-10., 4); }
        view.now += 0.001;
        view.render();
        assert_eq!(view.offset(), offset + 30.);
        assert_eq!(view.composed() - before, 1, "frame {frame}");
        view.agrees(&format!("frame {frame}"));
    }
}
