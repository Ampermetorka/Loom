#![forbid(unsafe_code)]
use loom_runtime::binary::DecodeProfile;
use loom_runtime::display::{Display, Grid, Op, Stage, Step};
use loom_runtime::document::decode;
use loom_runtime::layout::box_model::Size;
use loom_runtime::layout::engine::TextAnswer;
use loom_runtime::layout::page::{PageLayout, TextHost, TextItem};
use loom_runtime::model::{SlotId, Trust};
use loom_runtime::session::{Event, Input, Session};

const VIEWPORT: Size = Size { width: 320., height: 150. };
const TITLES: &str = "4c4f4f4d04000b00016905776f72647306466f6c6c6f770f5469746c65206f662061206368617404626f647909746578744d6f72706801740a746f704c656164696e670463617264046e657874000201030002060505000503050005040500000203010101000401020001010000010203000400010018000505950005063000050700020005030003180a000380050b0003ac020200050811000509010001010a0100000700";

struct Cells;

impl TextHost for Cells {
    fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
        let lines = f64::from(u8::from(!item.text.is_empty()));
        TextAnswer { size: Size { width: 7. * item.text.len() as f64, height: 20. * lines }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[test]
fn a_text_that_becomes_empty_stays_on_the_page_until_its_letters_have_left() {
    let bytes: Vec<_> = (0..TITLES.len()).step_by(2).map(|i| u8::from_str_radix(&TITLES[i..i + 2], 16).unwrap()).collect();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let (mut page, mut display) = (PageLayout::default(), Display::default());
    let mut show = |title: i64, time: f64| {
        session.step(&[Event::Set(SlotId(0), Input::Int(title))]).unwrap();
        page.show(&mut session, &mut Cells, VIEWPORT).unwrap();
        page.display_at(Stage::at(time), VIEWPORT, Grid::default(), &mut display);
        let is_text = |op: &Op| matches!(op, Op::Text { .. });
        display.drawing().map_or_else(
            || display.ops.iter().filter(|op| is_text(op)).count(),
            |scene| scene.commands.iter().filter(|command| matches!(&command.step, Step::Content(op) if is_text(op))).count(),
        )
    };
    assert_eq!([(0, 0.), (1, 1.), (1, 2.)].map(|(title, time)| show(title, time)), [0, 1, 1]);
    assert_eq!([3., 3.1, 3.2, 4.].map(|time| show(2, time)), [1, 1, 1, 0]);
}
