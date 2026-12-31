use super::*;
use crate::binary::DecodeProfile;
use crate::document::decode;
use crate::layout::engine::TextAnswer;
use crate::layout::page::TextItem;
use crate::layout::rows::Cells;
use crate::model::{SlotId, Trust};
use crate::session::Input;

struct Blank;

impl TextHost for Blank {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn built(count: i64, step: i64) -> (Range<u32>, u64) {
    let hex = include_str!("../../../tests/fixtures/rare-rows.txt").trim();
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Set(SlotId(0), Input::Int(count)), Event::Set(SlotId(1), Input::Int(step))]).unwrap();
    let mut page = PageLayout::default();
    page.show(&mut session, &mut Blank, Size { width: 200., height: 400. }).unwrap();
    let list = page.identity(page.lists[0]);
    (session.lazy_rows(list).unwrap().1, page.row_generation)
}

#[test]
fn hidden_rows_are_passed_in_few_rounds() {
    assert_eq!(built(4000, 1).0, 0..31);
    let (rows, rounds) = built(4000, 0);
    assert_eq!(rows, 0..4000);
    assert!(rounds < 50, "{rounds} rounds for hidden rows");
    let (rows, rounds) = built(8000, 100);
    assert!((3000..3400).contains(&rows.end), "{rows:?}");
    assert!(rounds < 50, "{rounds} rounds for one shown row in a hundred");
}

#[test]
fn rows_without_height_widen_the_side_that_lacks_rows() {
    let high = |height: f64| Rows {
        elements: vec![NIL; 1000],
        offsets: (0..1000).map(|row| f64::from(row) * height).collect(),
        total: 1000. * height,
        ..Rows::default()
    };
    for height in [0., 5.] {
        let rows = high(height);
        assert_eq!(widened(&rows, &(400..480), 398..482), 390..490);
        assert_eq!(widened(&rows, &(400..480), 400..520), 400..520);
        assert_eq!(widened(&rows, &(400..480), 410..470), 410..470);
        assert_eq!(widened(&rows, &(4..995), 3..996), 0..1000);
        assert_eq!(widened(&rows, &(0..0), 0..9), 0..9);
    }
    for height in [6., 44., 200.] {
        assert_eq!(widened(&high(height), &(400..480), 398..482), 398..482);
        assert_eq!(widened(&high(height), &(4..1000), 3..1000), 3..1000);
    }
    let grid = |height| Rows { cells: Some(Cells { columns: 4, ..Cells::default() }), ..high(height) };
    assert_eq!(widened(&grid(0.), &(400..480), 396..484), 388..488);
    assert_eq!(widened(&grid(0.), &(400..480), 400..480), 400..480);
    assert_eq!(widened(&grid(5.), &(400..480), 396..484), 396..484);
}
