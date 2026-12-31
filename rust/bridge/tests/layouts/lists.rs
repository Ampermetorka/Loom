use crate::{
    language::{list, record},
    view::*,
};
use loom_compiler::Value;
use loom_runtime::{
    layout::tree::Kind,
    session::{Input, ListOp},
};

const MESSAGES: &str = "state messages = []
ScrollView { List(spacing: 2) { for m in messages key m.id { Text(m.text).id(str(m.id)) } } }.id(\"chat\")";

fn message(id: i64) -> Value {
    record([("id", id.into()), ("text", "word ".repeat(1 + (id * 7 % 23) as usize).as_str().into())])
}

fn messages(ids: impl IntoIterator<Item = i64>) -> Value {
    list(ids.into_iter().map(message))
}

fn boxes(sizes: impl IntoIterator<Item = i64>) -> Value {
    list(sizes.into_iter().enumerate().map(|(id, height)| record([("id", (id as i64).into()), ("height", height.into())])))
}

fn every_row(opening: Opening) -> Opening {
    Opening { every_row: true, ..opening }
}

#[test]
fn a_list_holds_its_rows_in_place() {
    let source = "state rows = range(60)
ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(height: 20).fillWidth() } } }.fillWidth().fillHeight()";
    let mut view = View::new(source, &[], Opening { size: [100., 100.], ..CHAT });
    for _ in 0..2 {
        view.change("rows", list(0..60));
        view.scroll_to(210.);
        for (rows, offset) in [
            ((0..60).collect::<Vec<i64>>(), 210.),
            ((1..60).collect(), 190.),
            ([70, 71].into_iter().chain(1..60).collect(), 230.),
            ([70, 71].into_iter().chain(1..50).collect(), 230.),
        ] {
            view.change("rows", list(rows));
            assert_eq!(view.offset(view.first(Kind::Scroll)), [0., offset]);
        }
        view.scroll_to(90.);
        assert_eq!(view.offset(view.first(Kind::Scroll)), [0., 90.]);
    }
}

#[test]
fn rows_built_for_the_screen_stand_where_a_full_layout_has_them() {
    let state = [("messages", messages(0..2_000))];
    let mut lazy = View::new(MESSAGES, &state, CHAT);
    let mut full = View::new(MESSAGES, &state, every_row(CHAT));
    for step in (0..120).step_by(3) {
        for view in [&mut lazy, &mut full] {
            view.scroll_to(f64::from(step) * 90.);
        }
        let expected = full.visible(full.first(Kind::Scroll));
        assert!(!expected.is_empty());
        assert_eq!(lazy.visible(lazy.first(Kind::Scroll)), expected, "{step}");
        let rows = lazy.rows(0);
        assert!(rows.len() < 120 && rows.is_sorted(), "{step}");
    }
}

#[test]
fn cells_built_for_the_screen_stand_where_a_full_layout_has_them() {
    let source = "state photos = []
ScrollView { LazyGrid(columns: 4, spacing: 3) { for p in photos key p.id { Rect().id(str(p.id)).frame(width: \"100%\").aspect(1) } } }";
    let opening = Opening { size: [409., 500.], ..CHAT };
    let state = [("photos", list((0..4_000).map(|id| record([("id", id.into())]))))];
    let mut lazy = View::new(source, &state, opening);
    let mut full = View::new(source, &state, every_row(opening));
    for offset in [0., 700., 20_000., 19_500., 90_000.] {
        for view in [&mut lazy, &mut full] {
            view.scroll_to(offset);
        }
        let [a, b] = [&lazy, &full].map(|view| view.first(Kind::Scroll));
        assert_eq!(lazy.tree().content(a), full.tree().content(b));
        let expected = full.visible(b);
        assert!(!expected.is_empty());
        assert_eq!(lazy.visible(a), expected, "{offset}");
        assert!(lazy.rows(0).len() < 120);
    }
}

#[test]
fn a_hidden_list_builds_no_rows_while_its_scroll_moves() {
    let source = "state shut = false
state messages = []
ScrollView { VStack(spacing: 0) {
    List(spacing: 0) { for m in messages key m.id { Text(m.text) } }.hidden(shut)
    Rect().frame(width: 10, height: 9000)
} }";
    let mut view = View::new(source, &[("messages", messages(0..1_000))], CHAT);
    view.change("shut", true);
    let revision = view.session().revision();
    let rows = view.rows(0);
    view.scroll_to(6_000.);
    assert_eq!((view.session().revision(), view.rows(0)), (revision, rows));
}

#[test]
fn a_scrolled_strip_keeps_its_place_out_of_view() {
    let source = "ScrollView { List(spacing: 0) { for r in range(400) key r {
    ScrollView(.horizontal) { List(.horizontal, spacing: 0) { for i in range(100) key i { Text(\"item\") } } }.frame(height: 20)
} } }";
    let mut view = View::new(source, &[], CHAT);
    let strip = view.first(Kind::HScroll);
    view.scroll(strip, [700., 0.], false);
    let identity = view.identity(strip);
    for offset in [5_000., 5_000., 0.] {
        view.scroll_to(offset);
        let others = view.all(Kind::HScroll).into_iter().filter(|&other| view.identity(other) != identity);
        assert!(others.map(|other| view.offset(other)).all(|offset| offset == [0., 0.]));
    }
    let strip = view.first(Kind::HScroll);
    assert_eq!((view.identity(strip), view.offset(strip)), (identity, [700., 0.]));
    assert!(view.rows(0).len() < 90);
}

#[test]
fn strips_from_right_to_left_are_released_and_keep_the_start_they_were_scrolled_to() {
    let opening = Opening { right_to_left: true, ..CHAT };
    let source = "ScrollView { List(spacing: 0) { for r in range(600) key r {
    ScrollView(.horizontal) { List(.horizontal, spacing: 0) { for i in range(60) key i { Text(\"item\") } } }.frame(height: 20)
} } }";
    let mut view = View::new(source, &[], opening);
    for step in 1..40 {
        view.scroll_to(f64::from(step) * 200.);
    }
    assert!(view.rows(0).len() < 120);
    let source = "ScrollView { List(spacing: 0) { for r in range(600) key r {
    ScrollView(.horizontal, reveal: \"item 40\") { List(.horizontal, spacing: 0) { for i in range(60) key i { Text(\"item\").id(\"item \\(i)\") } } }.frame(height: 20)
} } }";
    let mut view = View::new(source, &[], opening);
    let strip = view.first(Kind::HScroll);
    let start = view.tree().content(strip).width - view.frame(strip)[2];
    view.scroll(strip, [start, 0.], false);
    for y in [6_000., 0.] {
        view.scroll_to(y);
    }
    assert!((view.offset(view.first(Kind::HScroll))[0] - start).abs() < 0.01);
}

const STRIP: Opening = Opening { size: [200., 40.], ..CHAT };

fn strip(row: &str, is_centred: bool, tab: i64, tabs: &Value) -> View {
    let justify = if is_centred { ", justify: .center" } else { "" };
    let source = format!(
        "state tabs = []
state tab = 0
ScrollView(.horizontal, reveal: \"tab \\(tab)\"{justify}) {{
    {row} {{ for t in tabs key t.id {{ Text(\"tab\").frame(width: t.height, height: 20).id(\"tab \\(t.id)\") }} }}.padding(8)
}}.frame(height: 40).fillWidth()"
    );
    View::new(&source, &[("tabs", tabs.clone()), ("tab", tab.into())], STRIP)
}

const CELLS: &str = "List(.horizontal, spacing: 0)";

fn uneven() -> Value {
    boxes((0..40).map(|at| [60, 180, 40, 100, 40, 120, 60, 40][at % 8]))
}

#[test]
fn a_strip_shows_its_tab_after_its_cells_are_measured() {
    for is_centred in [false, true] {
        for (widths, offset) in [([96, 110, 44], 66.), ([76, 130, 52], 74.), ([130, 84, 60], 90.)] {
            let mut view = strip(CELLS, is_centred, 2, &boxes(widths));
            let scroll = view.first(Kind::HScroll);
            assert_eq!(view.offset(scroll)[0], offset, "{widths:?}");
            view.layout();
            assert_eq!(view.offset(scroll)[0], offset, "{widths:?}");
        }
    }
    let mut view = strip(CELLS, true, 40, &boxes([100; 60]));
    for _ in 0..2 {
        let scroll = view.first(Kind::HScroll);
        assert!(view.visible(scroll).contains_key("tab 40"));
        assert_eq!(view.tree().content(scroll).width, 6_016.);
        for row in view.rows(0) {
            assert_eq!(view.frame(view.named(&format!("tab {row}")))[0], f64::from(8 + row * 100));
        }
        view.layout();
    }
}

#[test]
fn a_strip_scrolled_away_from_its_tab_is_not_pulled_back_by_new_cells() {
    for is_centred in [false, true] {
        for tab in [12, 21, 39] {
            let mut view = strip(CELLS, is_centred, tab, &uneven());
            let scroll = view.first(Kind::HScroll);
            assert!(view.offset(scroll)[0] > 0., "{tab}");
            while view.offset(scroll)[0] > 0. {
                let (before, at) = (view.visible(scroll), view.offset(scroll)[0]);
                let step = at.min(50.);
                view.scroll(scroll, [at - step, 0.], false);
                let after = view.visible(scroll);
                for (id, frame) in &before {
                    assert!(after.get(id).is_none_or(|now| now[0] == frame[0] + step), "{tab} {id}");
                }
                view.layout();
                assert_eq!(view.visible(scroll), after, "{tab}");
            }
            assert_eq!(view.visible(scroll)["tab 0"][0], 8.);
        }
        let mut view = strip(CELLS, is_centred, 6, &uneven());
        let scroll = view.first(Kind::HScroll);
        assert!(view.offset(scroll)[0] > 0.);
        view.scroll(scroll, [0., 0.], false);
        assert_eq!(view.visible(scroll)["tab 0"][0], 8.);
    }
}

#[test]
fn a_strip_reveals_its_tab_again_when_the_tab_returns() {
    let tabs = boxes([36; 40]);
    for row in ["HStack(spacing: 0)", CELLS] {
        let mut view = strip(row, true, 20, &tabs);
        let scroll = view.first(Kind::HScroll);
        assert_eq!(view.offset(scroll)[0], 646., "{row}");
        view.change("tabs", Value::list(vec![]));
        assert_eq!(view.offset(scroll)[0], 0., "{row}");
        view.change("tabs", tabs.clone());
        assert_eq!(view.offset(scroll)[0], 646., "{row} loaded again");
        view.change("tab", -1);
        view.scroll(scroll, [0., 0.], false);
        view.change("tab", 20);
        assert_eq!(view.offset(scroll)[0], 646., "{row} chosen again");
    }
}

#[test]
fn a_scroll_up_from_the_bottom_is_kept_over_rows_shorter_than_expected() {
    let source = "ScrollView(anchor: .bottom) { List(spacing: 0) { for i in range(600) key i { Rect().frame(width: 10, height: i > 597 || i == 0 ? 300 : i % 3 == 0 ? 12 : 90) } } }";
    let mut lazy = View::new(source, &[], CHAT);
    let mut full = View::new(source, &[], every_row(CHAT));
    for _ in 0..12 {
        let left = [&mut lazy, &mut full].map(|view| {
            let scroll = view.first(Kind::Scroll);
            view.scroll(scroll, [0., view.offset(scroll)[1] - 37.5], false);
            assert!(!view.tree().sticks_to_bottom(scroll));
            view.furthest(scroll) - view.offset(scroll)[1]
        });
        assert!((left[0] - left[1]).abs() <= 0.5, "{left:?}");
    }
}

#[test]
fn new_rows_far_below_keep_the_distance_to_the_bottom() {
    let items = |count: i64, title: &str| {
        list((0..count).map(|id| {
            let height = if (200..285).contains(&id) { 90 } else { 30 };
            record([("id", id.into()), ("title", title.into()), ("height", height.into())])
        }))
    };
    for container in ["ScrollView(anchor: .bottom)", "ScrollView"] {
        for appended in [0, 1] {
            let source = format!(
                "state items = []\n{container} {{ List(spacing: 0) {{ for item in items key item.id {{ VStack {{ Text(item.title).frame(width: 10, height: item.height) }} }} }} }}"
            );
            let mut view = View::new(&source, &[("items", items(300, "a"))], CHAT);
            let scroll = view.first(Kind::Scroll);
            for distance in [0., 0., 0., 250., 500., 750., 1_000., 750., 500., 250., 37.5, 37.5] {
                view.scroll(scroll, [0., view.furthest(scroll) - distance], false);
            }
            assert!(!view.rows(0).contains(&274));
            let extent = view.furthest(scroll);
            if appended == 0 {
                let changes: Vec<_> = (260..300).rev().map(|id| ListOp::Patch { key: Input::Int(id), fields: &[("title", Input::Text("b"))], at: Some(id as usize) }).collect();
                view.edit("items", &changes);
                view.layout();
            } else {
                view.change("items", items(300 + appended, "b"));
            }
            assert!(view.furthest(scroll) < extent - 100.);
            assert!(!view.tree().sticks_to_bottom(scroll));
            let left = view.furthest(scroll) - view.offset(scroll)[1];
            assert!((left - 37.5 - appended as f64 * 30.).abs() <= 0.5, "{container} {appended}: {left}");
        }
    }
}

#[test]
fn rows_stay_in_place_when_an_earlier_list_of_the_scroll_grows() {
    let source = "state pinned = []
state messages = []
ScrollView { VStack(spacing: 0) {
    List(spacing: 0) { for m in pinned key m.id { Rect().frame(width: 10, height: 20) } }
    List(spacing: 2) { for m in messages key m.id { Text(m.text).id(str(m.id)) } }
} }";
    let mut view = View::new(source, &[("pinned", messages(0..3)), ("messages", messages(0..500))], CHAT);
    view.scroll_to(5_000.);
    let before = view.tops();
    assert!(before.len() > 2);
    view.change("pinned", messages(0..8));
    assert_eq!(view.tops(), before);
}

#[test]
fn cells_stay_in_place_when_the_content_above_changes_its_height() {
    let source = "state header = 100
state banner = false
state pinned = []
state stickers = []
state far = 50
state photos = []
CONTAINER { VStack(spacing: 0) {
    Rect().frame(width: 10, height: header)
    if banner { Rect().frame(width: 10, height: 60) }
    List(spacing: 0) { for m in pinned key m.id { Rect().frame(width: 10, height: 40) } }
    LazyGrid(columns: 3, spacing: 0, rowSpacing: 0) { for m in stickers key m.id { Rect().frame(width: 10, height: 40) } }
    LazyGrid(columns: 3, spacing: 0, rowSpacing: 0) { for m in photos key m.id { Text(m.text).frame(width: 10, height: m.id == 2 ? far : 50).id(str(m.id)) } }
} }";
    for container in ["ScrollView", "ScrollView(anchor: .bottom)"] {
        for (name, value, offset) in [
            ("header", 180.into(), 1_010.),
            ("header", 20.into(), 1_010.),
            ("banner", true.into(), 1_010.),
            ("pinned", messages(0..6), 1_010.),
            ("stickers", messages(0..9), 1_010.),
            ("far", 110.into(), 360.),
        ] {
            let state = [("pinned", messages(0..3)), ("stickers", messages(0..3)), ("photos", messages(0..900))];
            let mut view = View::new(&source.replace("CONTAINER", container), &state, CHAT);
            view.scroll_to(offset);
            let before = view.tops();
            assert!(before.len() > 20);
            view.change(name, value);
            view.layout();
            assert_ne!(view.offset(view.first(Kind::Scroll))[1], offset, "{container} {name}");
            assert_eq!(view.tops(), before, "{container} {name}");
        }
    }
}

#[test]
fn rows_that_arrive_while_a_list_is_pulled_past_its_edge_do_not_move_the_others() {
    for (name, anchor, is_above, rows) in [
        ("older messages above a chat", "(anchor: .bottom)", true, 0..400),
        ("the next page below a list", "", false, 100..400),
        ("a new row above a list at its end", "", false, 99..200),
    ] {
        let source = MESSAGES.replace("ScrollView {", &format!("ScrollView{anchor} {{"));
        let mut view = View::new(&source, &[("messages", messages(100..200))], CHAT);
        let scroll = view.first(Kind::Scroll);
        for _ in 0..4 {
            view.scroll(scroll, [0., if is_above { 0. } else { view.furthest(scroll) }], false);
        }
        view.scroll(scroll, [0., if is_above { -30. } else { view.furthest(scroll) + 30. }], true);
        let before = view.tops();
        assert!(!before.is_empty(), "{name}");
        view.change("messages", messages(rows));
        let after = view.tops();
        for (id, top) in before {
            assert_eq!(after.get(&id), Some(&top), "{name} {id}");
        }
    }
}

#[test]
fn a_list_keeps_its_items_along_either_axis_when_others_come_or_go() {
    for (scroll, rows, kind) in [("ScrollView", "List(", Kind::Scroll), ("ScrollView(.horizontal)", "List(.horizontal, ", Kind::HScroll)] {
        let axis = usize::from(kind == Kind::Scroll);
        for right_to_left in [false, true] {
            for (name, start, pull, items, moves) in [
                ("ten arrive before", 410., 0., 90..=199, 0.),
                ("one leaves before", 410., 0., 101..=199, 0.),
                ("two arrive at the start of a list that stands there", 0., 0., 98..=199, 82.),
                ("ten arrive after a list pulled past its end", f64::INFINITY, 30., 100..=209, 0.),
                ("ten arrive before it", f64::INFINITY, 30., 90..=199, 0.),
                ("one leaves before it", f64::INFINITY, 30., 101..=199, 0.),
            ] {
                let source = format!(
                    "state first = 100\nstate last = 199\n{scroll} {{ {rows}spacing: 0) {{ for i in range(first, last + 1) key i {{ Rect().frame(width: 40 + i % 3, height: 40 + i % 3).id(str(i)) }} }} }}"
                );
                let mut view = View::new(&source, &[], Opening { size: [200., 200.], right_to_left, ..CHAT });
                let scroll = view.first(kind);
                let is_turned = right_to_left && axis == 0;
                let way = if is_turned { -1. } else { 1. };
                let end = |view: &View| {
                    let content = view.tree().content(scroll);
                    (if axis == 0 { content.width } else { content.height }) - 200.
                };
                let at = |along: f64| if axis == 0 { [along, 0.] } else { [0., along] };
                for _ in 0..6 {
                    let furthest = end(&view);
                    let along = if is_turned { furthest - start } else { start };
                    view.scroll(scroll, at(along.clamp(0., furthest)), false);
                }
                view.scroll(scroll, at(view.offset(scroll)[axis] + pull * way), pull != 0.);
                let shown = |view: &View| -> Vec<(i64, f64)> {
                    let places = view.visible(scroll).into_iter().map(|(id, frame)| (id.parse().unwrap(), frame[axis]));
                    places.filter(|(_, along)| *along >= -39.).collect()
                };
                let kept = |(id, along): &(i64, f64)| (items.contains(id) && (-39.0..200.).contains(&(along + moves * way))).then_some((*id, along + moves * way));
                let before: Vec<_> = shown(&view).iter().filter_map(kept).collect();
                view.set("first", *items.start());
                view.change("last", *items.end());
                assert!(before.len() > 2, "{name}");
                let after = shown(&view);
                for place in &before {
                    assert!(after.contains(place), "{kind:?} {right_to_left} {name}: {place:?} {after:?}");
                }
            }
        }
    }
}

#[test]
fn a_grid_keeps_its_place_when_the_first_cells_in_sight_leave() {
    let source = "state photos = []
ScrollView { VStack(spacing: 0) {
    Rect().frame(width: 10, height: 100)
    LazyGrid(columns: 3, spacing: 0, rowSpacing: 0) { for m in photos key m.id { Text(m.text).frame(width: 10, height: 50).id(str(m.id)) } }
} }";
    for (start, cells, end) in [(1_010., 54..=54, 1_010.), (1_010., 54..=55, 1_010.), (1_010., 54..=56, 960.), (60., 0..=0, 60.)] {
        let mut view = View::new(source, &[("photos", messages(0..900))], CHAT);
        view.scroll_to(start);
        let before = view.tops();
        let next = (cells.end() + 1).to_string();
        assert!(before.contains_key(&cells.start().to_string()));
        view.change("photos", messages((0..900).filter(|id| !cells.contains(id))));
        assert_eq!(view.offset(view.first(Kind::Scroll))[1], end, "{cells:?}");
        assert_eq!(view.tops()[&next], before[&next], "{cells:?}");
    }
}

#[test]
fn the_header_of_a_section_does_not_hold_the_place_of_its_cells() {
    let source = "state header = 100
state title = 30
state photos = []
ScrollView { VStack(spacing: 0) {
    Rect().frame(width: 10, height: header)
    LazyGrid(columns: 3, spacing: 0, rowSpacing: 0) {
        for m in photos key m.id { Text(m.text).frame(width: 10, height: m.id % 61 == 0 ? title : 50).id(str(m.id)).section(m.id % 61 == 0) }
    }
} }";
    let mut view = View::new(source, &[("photos", messages(0..900))], CHAT);
    view.scroll_to(1_140.);
    let mut before = view.tops();
    assert!(before.len() > 20);
    assert_eq!(before.remove("61"), Some(-10.));
    view.change("title", 70);
    let mut after = view.tops();
    after.remove("61");
    assert_eq!(after, before);
}

#[test]
fn a_grid_holds_the_first_column_on_both_sides_of_a_section() {
    let source = "state above = 100
state title = 30
state photos = []
ScrollView { VStack(spacing: 0) {
    Rect().frame(height: above)
    LazyGrid(columns: 3, spacing: 0, rowSpacing: 0, cellHeight: 50) {
        for m in photos key m.id {
            Text(m.text).frame(width: 10, height: m.id == 60 ? title : m.id % 60 == 0 ? 30 : 50)
                .id(str(m.id)).section(m.id % 60 == 0)
        }
    }
} }";
    let mut view = View::new(source, &[("photos", messages(0..240))], CHAT);
    view.scroll_to(1_085.);
    let scroll = view.first(Kind::Scroll);
    let before = view.visible(scroll);
    assert_eq!([before["58"][1], before["59"][1]], [-5.; 2]);
    view.change("above", 120);
    assert_eq!(view.offset(scroll)[1], 1_105.);
    assert_eq!(view.visible(scroll), before);
    view.scroll_to(1_160.);
    let mut before = view.visible(scroll);
    assert!(!before.contains_key("58"));
    assert_eq!([before["60"][1], before["61"][1]], [-10., 20.]);
    view.set("above", 150);
    view.change("title", 70);
    assert_eq!(view.offset(scroll)[1], 1_230.);
    let mut after = view.visible(scroll);
    assert_eq!(after.remove("60").unwrap()[1], -50.);
    before.remove("60");
    assert_eq!(after, before);
}

#[test]
fn the_heights_of_rows_follow_the_entries_of_a_record() {
    let source = "state messages = [\"b\": [\"height\": 30]]
ScrollView { List { for entry in messages { Text(entry.key) }.rowHeight(entry.value.height) } }";
    let mut view = View::new(source, &[], CHAT);
    assert_eq!(view.facts().heights, [30.]);
    let entry = |height: i64| record([("height", height.into())]);
    view.change("messages", record([("a", entry(50)), ("b", entry(30))]));
    assert_eq!(view.facts().heights, [50., 30.]);
}
