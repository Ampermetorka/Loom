use crate::{desktop_input::Screen, pointer::surface};
use loom_runtime::{
    controls::{Point, batch::Input as Touch},
    model::Value,
    page::Surface,
    session::Input,
};

const LIST: &str = r#"
    state rows = ["a", "b", "c", "d"]
    state fixed = ""
    state busy = false
    VStack(spacing: 0) {
        for row in rows key row {
            Rect().frame(width: 200, height: 40).id(row).moveDisabled(row == fixed).onTap { emit("tap", row) }
        }.onMove { emit("move", from, to) }
        Spacer()
    }.busy(busy)"#;

const CHIPS: &str = r#"
    VStack(spacing: 0) {
        HStack(spacing: 0) {
            for chip in ["a", "b", "c", "d"] key chip {
                Rect().frame(width: 50, height: 40).id(chip).onTap { emit("tap", chip) }
            }.onMove { emit("move", from, to) }
        }
        Spacer()
    }"#;

fn open(source: &str) -> Screen {
    Screen::open(source, surface(200., 200.))
}

impl Screen {
    fn pull(&mut self, x: f64, y: f64) {
        let point = Point { x, y };
        self.input(&[Touch::DragMove { point, threshold: 3., modifiers: 0 }, Touch::MovePress { point, threshold: 3. }]);
    }

    fn settles(&mut self) {
        self.frame_at(self.now + 1.);
    }

    fn drop_at(&mut self, x: f64, y: f64) {
        self.up(x, y);
        self.settles();
    }

    fn ids(&mut self, points: &[(f64, f64)]) -> String {
        points.iter().map(|&(x, y)| self.id_at(x, y)).collect()
    }

    fn id_at(&mut self, x: f64, y: f64) -> String {
        let hits = self.page.hits_at(Point { x, y }).unwrap();
        hits.iter().map(|hit| self.id_of(hit.instance)).find(|id| !id.is_empty()).unwrap_or_else(|| "-".to_owned())
    }

    fn column(&mut self) -> String {
        self.ids(&[20., 60., 100., 140.].map(|y| (100., y)))
    }

    fn across(&mut self) -> String {
        self.ids(&[25., 75., 125., 175.].map(|x| (x, 20.)))
    }

    fn lifts(&self) -> bool {
        self.page.lifted_row_hole().is_some()
    }

    fn list(&mut self, name: &str, rows: &[&str]) {
        let rows: Vec<_> = rows.iter().map(|&row| Input::Text(row)).collect();
        self.set(name, Input::List(&rows));
    }

    fn numbers(&mut self, name: &str, rows: impl IntoIterator<Item = i64>) {
        let rows: Vec<_> = rows.into_iter().map(Input::Int).collect();
        self.set(name, Input::List(&rows));
    }
}

fn drag_first_row(to: f64) -> Screen {
    let mut screen = open(LIST);
    screen.down(100., 20.);
    screen.pull(100., to);
    screen
}

#[test]
fn a_row_follows_the_pointer_and_moves_once_when_it_is_released() {
    let mut screen = open(LIST);
    screen.down(100., 10.);
    screen.pull(100., 60.);
    screen.settles();
    assert_eq!(screen.column(), "bacd");
    screen.pull(130., 110.);
    assert_eq!(screen.column(), "bcad");
    screen.up(130., 110.);
    assert_eq!(screen.events, ["move 0 2"]);
    screen.settles();
    assert!(!screen.page.is_reordering());
    screen.settles();
    assert_eq!(screen.events, ["move 0 2"]);
    assert_eq!(screen.column(), "bcad");
}

#[test]
fn a_move_inside_the_row_does_not_lift_it() {
    let mut screen = open(LIST);
    screen.down(100., 5.);
    screen.pull(150., 35.);
    assert!(screen.page.is_reordering() && !screen.lifts());
    screen.drop_at(150., 35.);
    assert!(screen.events.is_empty(), "{:?}", screen.events);
    screen.down(100., 5.);
    screen.pull(102., 5.);
    screen.drop_at(102., 5.);
    assert_eq!(screen.events, ["tap a"]);
}

#[test]
fn a_row_dropped_where_it_started_neither_moves_nor_taps() {
    let mut screen = open(LIST);
    screen.down(100., 60.);
    screen.pull(100., 110.);
    screen.pull(100., 61.);
    screen.drop_at(100., 61.);
    assert!(screen.events.is_empty(), "{:?}", screen.events);
    assert_eq!(screen.column(), "abcd");
}

#[test]
fn a_row_uses_the_destinations_available_when_it_lifts() {
    let mut screen = open(LIST);
    screen.down(100., 20.);
    screen.list("rows", &["a", "b", "c", "d", "e"]);
    screen.pull(100., 180.);
    screen.drop_at(100., 180.);
    assert_eq!(screen.events, ["move 0 4"]);

    let mut screen = open(LIST);
    screen.down(100., 20.);
    screen.set("fixed", Input::Text("c"));
    screen.pull(100., 140.);
    screen.drop_at(100., 140.);
    assert_eq!(screen.events, ["move 0 1"]);
}

#[test]
fn a_fixed_row_neither_lifts_nor_lets_another_across() {
    let mut screen = open(LIST);
    screen.set("fixed", Input::Text("c"));
    screen.frame();
    screen.down(100., 100.);
    screen.pull(100., 20.);
    assert!(!screen.page.is_reordering());
    screen.up(100., 20.);
    screen.down(100., 20.);
    screen.pull(100., 150.);
    screen.drop_at(100., 150.);
    assert_eq!(screen.events, ["move 0 1"]);
    assert_eq!(screen.column(), "bacd");
}

#[test]
fn escape_puts_the_row_back_and_the_rest_of_the_drag_does_nothing() {
    let mut screen = open(LIST);
    assert!(!screen.key("escape"));
    screen.down(100., 20.);
    screen.pull(100., 110.);
    assert_eq!(screen.column(), "bcad");
    assert!(screen.key("escape"));
    assert_eq!(screen.column(), "abcd");
    screen.pull(100., 140.);
    screen.drop_at(100., 20.);
    assert!(screen.events.is_empty(), "{:?}", screen.events);
    assert_eq!(screen.column(), "abcd");
}

#[test]
fn a_pointer_that_lost_its_button_puts_the_row_back_but_one_that_left_the_window_does_not() {
    let mut screen = drag_first_row(110.);
    screen.exit();
    assert!(screen.lifts());
    screen.move_to(100., 110.);
    assert!(!screen.page.is_reordering());
    screen.settles();
    assert!(screen.events.is_empty(), "{:?}", screen.events);
    assert_eq!(screen.column(), "abcd");
}

#[test]
fn moving_the_pointer_while_the_row_lands_keeps_the_move() {
    let mut screen = drag_first_row(70.);
    screen.up(100., 70.);
    screen.move_to(100., 90.);
    assert!(!screen.key("escape"));
    screen.settles();
    assert_eq!(screen.events, ["move 0 1"]);
}

#[test]
fn a_press_while_the_row_lands_finishes_the_move_first() {
    let mut screen = drag_first_row(70.);
    screen.up(100., 70.);
    screen.click(100., 140.);
    assert_eq!(screen.events, ["move 0 1", "tap d"]);
}

#[test]
fn a_new_list_or_a_busy_row_ends_the_drag() {
    for (busy, order, tap) in [(false, "dcba", "tap d"), (true, "----", "tap a")] {
        let mut screen = drag_first_row(110.);
        if busy { screen.set("busy", Input::Bool(true)) } else { screen.list("rows", &["d", "c", "b", "a"]) }
        screen.settles();
        assert!(!screen.page.is_reordering());
        screen.drop_at(100., 110.);
        assert!(screen.events.is_empty(), "{:?}", screen.events);
        if !busy { assert_eq!(screen.column(), order); }
        screen.set("busy", Input::Bool(false));
        screen.settles();
        screen.click(100., 20.);
        assert_eq!(screen.events, [tap]);
    }
}

#[test]
fn a_chip_drags_along_its_line_only() {
    let mut screen = open(CHIPS);
    screen.down(25., 20.);
    screen.pull(25., 120.);
    assert!(screen.page.is_reordering() && !screen.lifts());
    screen.pull(130., 30.);
    assert_eq!(screen.across(), "bcad");
    screen.drop_at(130., 30.);
    assert_eq!(screen.events, ["move 0 2"]);
}

#[test]
fn chips_keep_their_widths_when_an_action_moves_them() {
    use crate::desktop_input::Host;
    use loom_runtime::{controls::actions::Tap, page::AccessAction};

    let mut screen = open(r#"
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                for chip in [["id": "a", "width": 30], ["id": "b", "width": 60], ["id": "c", "width": 90]] key chip.id {
                    Rect().frame(width: chip.width, height: 40).id(chip.id).accessibility(chip.id)
                }.onMove { emit("move", from, to) }
            }
            Spacer()
        }.frame(width: 200)
    "#);
    let points = [10., 55., 65., 85., 95., 175.].map(|x| (x, 20.));
    assert_eq!(screen.ids(&points), "abbbcc");
    for (event, order) in [("move 0 1", "bbaacc"), ("move 1 2", "bbccca")] {
        let (revision, row) = {
            let shown = screen.page.snapshot().unwrap();
            let row = shown.access.iter().position(|node| node.label == "a").unwrap();
            (shown.revision, row as u32)
        };
        assert!(screen.page.accessibility_action(revision, row, AccessAction::MoveForward, Tap::default(), &mut Host).unwrap());
        screen.hear();
        screen.settles();
        assert_eq!(screen.take(), [event]);
        assert_eq!(screen.ids(&points), order);
    }
}

#[test]
fn a_chip_drags_to_the_left_in_a_right_to_left_line() {
    let mut screen = Screen::open(CHIPS, Surface { right_to_left: true, ..surface(200., 200.) });
    assert_eq!(screen.across(), "dcba");
    screen.down(175., 20.);
    screen.pull(75., 20.);
    assert_eq!(screen.across(), "dacb");
    screen.drop_at(75., 20.);
    assert_eq!(screen.events, ["move 0 2"]);
}

#[test]
fn a_held_chip_lifts_after_the_delay_under_views_that_stop_no_click() {
    let mut covered = open(&format!("ZStack(alignment: .topLeading) {{ {CHIPS} Rect().fillWidth().fillHeight() }}"));
    covered.down(25., 20.);
    assert!(!covered.page.is_reordering());
    let held = CHIPS.replace(".onMove {", ".onMove(hold: true) {");
    let mut screen = open(&format!(
        "ZStack(alignment: .topLeading) {{ {held} ZStack {{ }}.fillWidth().fillHeight() ZStack {{ Rect().fillWidth().fillHeight() }}.fillWidth().fillHeight().hitThrough() }}"
    ));
    screen.down(25., 20.);
    screen.pull(125., 20.);
    screen.settles();
    assert!(!screen.page.is_reordering());
    screen.up(125., 20.);
    screen.down(25., 20.);
    screen.settles();
    assert!(screen.lifts());
    screen.pull(75., 20.);
    screen.drop_at(75., 20.);
    screen.down(25., 20.);
    screen.settles();
    screen.drop_at(25., 20.);
    assert_eq!(screen.events, ["move 0 1"]);
}

#[test]
fn a_lifted_chip_keeps_its_column_when_its_place_moves_to_another_line() {
    let mut screen = open(r#"
        state chips = [["id": "a", "width": 50], ["id": "b", "width": 100], ["id": "c", "width": 100], ["id": "d", "width": 50]]
        Wrap(spacing: 0) {
            for chip in chips key chip.id { Rect().frame(width: chip.width, height: 40).id(chip.id) }.onMove { emit("move", from, to) }
        }.frame(width: 200)"#);
    screen.down(100., 20.);
    screen.pull(100., 60.);
    assert_eq!(screen.ids(&[(25., 20.), (100., 20.)]), "ac");
}

#[test]
fn cells_of_a_grid_move_in_both_directions() {
    let mut screen = open(r#"
        Grid(columns: 2, spacing: 0) {
            for cell in ["a", "b", "c", "d"] key cell { Rect().frame(width: 100, height: 100).id(cell) }.onMove { emit("move", from, to) }
        }"#);
    screen.down(50., 50.);
    screen.pull(52., 52.);
    assert!(screen.page.is_reordering() && !screen.lifts());
    screen.pull(150., 160.);
    screen.drop_at(150., 160.);
    assert_eq!(screen.events, ["move 0 3"]);
    assert_eq!(screen.ids(&[(50., 50.), (150., 50.), (50., 150.), (150., 150.)]), "bcda");
}

fn long_list(list: &str, count: u32) -> Screen {
    open(&format!(r#"
        VStack(spacing: 0) {{
            ScrollView {{ {list}(spacing: 0) {{ for row in range({count}) key row {{ Rect().frame(width: 200, height: 40).id("\(row)") }}.onMove {{ emit("move", from, to) }} }} }}.frame(width: 200, height: 160).id("scroll")
            Rect().frame(width: 200, height: 40)
        }}"#))
}

#[test]
fn a_list_scrolls_while_the_pointer_is_past_its_edge() {
    for list in ["VStack", "List"] {
        let mut screen = long_list(list, 100);
        screen.down(100., 20.);
        screen.pull(100., 150.);
        assert_eq!(screen.offset("scroll").y, 0., "{list}");
        for step in 1..=60 {
            screen.pull(100., 200.);
            screen.frame_at(screen.now + 0.01);
            assert_eq!(screen.offset("scroll").y, f64::from(step) * 40., "{list}");
            assert!(screen.lifts(), "{list}");
        }
        assert_eq!(screen.page.lifted_row_hole(), Some(65), "{list}");
        assert_eq!(screen.ids(&[(100., 20.), (100., 140.)]), "6164", "{list}");
        screen.pull(100., 140.);
        screen.drop_at(100., 140.);
        assert_eq!(screen.events, ["move 0 63"], "{list}");
        assert_eq!(screen.offset("scroll").y, 2400., "{list}");
        assert_eq!(screen.ids(&[(100., 20.), (100., 140.)]), "610", "{list}");
    }
}

#[test]
fn a_strip_stops_scrolling_when_the_dragged_chip_becomes_fixed() {
    let mut screen = open(r#"
        state pending = false
        VStack(spacing: 0) {
            ScrollView(.horizontal) { HStack(spacing: 0) {
                for chip in range(12) key chip {
                    Rect().frame(width: 50, height: 40).moveDisabled(pending).id("chip.\(chip)")
                }.onMove { emit("move", from, to) }
            } }.frame(width: 200, height: 40).id("strip")
            Spacer()
        }"#);
    screen.down(25., 20.);
    screen.pull(220., 20.);
    assert_eq!(screen.offset("strip").x, 20.);
    screen.now += 0.06;
    screen.surface.now = screen.now;
    screen.set("pending", Input::Bool(true));
    screen.frame_at(screen.now + 0.06);
    assert_eq!(screen.offset("strip").x, 20.);
    assert!(!screen.page.is_reordering());
    screen.drop_at(220., 20.);
    assert!(screen.events.is_empty());
    screen.set("pending", Input::Bool(false));
    assert_eq!(screen.id_at(5., 20.), "chip.0");
}

#[test]
fn a_strip_scrolls_while_the_pointer_is_past_its_edge() {
    let mut screen = open(r#"
        VStack(alignment: .leading, spacing: 0) {
            ScrollView(.horizontal) { HStack(spacing: 0) {
                for chip in range(20) key chip { Rect().frame(width: 50, height: 40).id("\(chip)") }.onMove { emit("move", from, to) }
            } }.frame(width: 160, height: 40).id("strip")
            Spacer()
        }"#);
    screen.down(25., 20.);
    for (x, offset) in [(60., 0.), (172., 12.), (-500., 0.)] {
        screen.pull(x, 20.);
        assert_eq!(screen.offset("strip").x, offset, "{x}");
    }
    screen.drop_at(-500., 20.);
    assert!(screen.events.is_empty(), "{:?}", screen.events);
}

#[test]
fn a_held_chip_moves_without_its_own_drag_and_long_press() {
    let mut screen = open(r#"
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) { for chip in ["a", "b"] key chip { Rect().frame(width: 50, height: 40).id(chip).onDrag { emit("drag", ended) }.onLongPress { emit("hold") } }.onMove(hold: true) { emit("move", from, to) } }
            Spacer()
        }"#);
    screen.down(25., 20.);
    screen.settles();
    assert!(screen.lifts());
    assert!(screen.events.is_empty(), "{:?}", screen.events);
    for x in [40., 75.] {
        screen.pull(x, 20.);
        assert!(screen.lifts());
    }
    screen.drop_at(75., 20.);
    assert_eq!(screen.events, ["move 0 1"]);
}

#[test]
fn a_control_or_a_drag_inside_the_row_keeps_the_pointer() {
    let mut screen = open(r#"
        state level = 0.5
        VStack(spacing: 0) {
            for row in ["a", "b", "c", "d"] key row {
                HStack(spacing: 0) {
                    Slider(value: $level).frame(width: 100, height: 40)
                    Rect().frame(width: 100, height: 40).onDrag { emit("drag", ended) }
                }.id(row)
            }.onMove { emit("move", from, to) }
        }"#);
    screen.down(50., 20.);
    assert!(!screen.page.is_reordering());
    screen.pull(50., 100.);
    screen.up(50., 100.);
    screen.down(150., 20.);
    screen.pull(150., 100.);
    screen.drop_at(150., 100.);
    assert_eq!(screen.events, ["drag false", "drag true"]);
}

#[test]
fn a_press_on_a_ripple_ends_the_move_before_it() {
    let mut screen = open(r#"
        VStack(spacing: 0) {
            for row in ["a", "b"] key row { Rect().frame(width: 200, height: 40).id(row) }.onMove { emit("move", from, to) }
            Rect().frame(width: 200, height: 40).ripple(.accent).onTap { emit("tap") }
            Spacer()
        }"#);
    screen.down(100., 20.);
    screen.pull(100., 60.);
    assert!(screen.lifts());
    screen.down(100., 100.);
    assert!(!screen.page.is_reordering());
    screen.drop_at(100., 100.);
    assert_eq!(screen.events, ["tap"]);
    assert_eq!(screen.ids(&[(100., 20.), (100., 60.)]), "ab");
}

const SCROLLED: [f64; 5] = [20., 60., 100., 140., 180.];

fn scrolled(from: f64, to: f64) -> Screen {
    let mut screen = open(r#"
        state rows = range(100)
        ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(width: 200, height: 40).id("\(row)") }.onMove { emit("move", from, to) } } }.id("scroll")"#);
    screen.scroll(Point { x: 100., y: 100. }, 0., -800., true);
    screen.settles();
    assert_eq!(screen.id_at(100., 20.), "20");
    screen.down(100., from);
    screen.pull(100., to);
    assert_eq!(screen.page.lifted_row_hole(), Some(23));
    screen
}

#[test]
fn escape_in_a_scrolled_lazy_list_keeps_its_place() {
    let mut screen = scrolled(20., 140.);
    screen.settles();
    assert_eq!(screen.ids(&SCROLLED.map(|y| (100., y))), "2122232024");
    assert!(screen.key("escape"));
    screen.settles();
    assert_eq!(screen.ids(&SCROLLED.map(|y| (100., y))), "2021222324");
    assert!(screen.events.is_empty(), "{:?}", screen.events);
}

#[test]
fn removing_the_dragged_row_before_the_next_input_keeps_the_scroll_anchor() {
    for escape in [false, true] {
        let mut screen = scrolled(60., 150.);
        screen.numbers("rows", (1..100).filter(|&row| row != 21));
        if escape { screen.key("escape"); } else { screen.pull(100., 175.) }
        assert!(!screen.page.is_reordering(), "{escape}");
        screen.drop_at(100., 175.);
        assert_eq!(screen.offset("scroll").y, 760., "{escape}");
        assert_eq!(screen.ids(&[(100., 20.), (100., 60.)]), "2022", "{escape}");
        assert!(screen.events.is_empty(), "{:?}", screen.events);
    }
}

#[test]
fn changing_the_list_while_the_row_lands_keeps_the_move() {
    let turned = || (1..100).chain([0]).collect::<Vec<_>>();
    let without_the_row = || (0..100).filter(|&row| row != 21).collect();
    for (rows, offset, shown) in [(turned(), 760., "2021"), (without_the_row(), 800., "2022")] {
        let mut screen = scrolled(60., 150.);
        screen.up(100., 150.);
        assert!(screen.lifts());
        assert_eq!(screen.events, ["move 21 23"]);
        screen.numbers("rows", rows);
        screen.settles();
        assert!(!screen.page.is_reordering());
        assert_eq!(screen.offset("scroll").y, offset);
        assert_eq!(screen.ids(&[(100., 20.), (100., 60.)]), shown);
        assert_eq!(screen.events, ["move 21 23"]);
    }
}

fn count(screen: &mut Screen, ids: &[&str], count: i64) {
    let rows: Vec<_> = ids.iter().map(|&id| [("id", Input::Text(id)), ("count", Input::Int(count))]).collect();
    let rows: Vec<_> = rows.iter().map(|row| Input::Record(row)).collect();
    screen.set("rows", Input::List(&rows));
}

fn drag_counted(list: &str) -> Screen {
    let mut screen = open(&format!(r#"
        state rows = []
        on count(value) {{ rows[0].count = value }}
        VStack(spacing: 0) {{
            {list}(spacing: 0) {{
                for row in rows key row.id {{ Rect().frame(width: 200, height: 40).id(row.id).opacity(1 - row.count * 0.1) }}.onMove {{ emit("move", from, to) }}
            }}
            Spacer()
        }}"#));
    count(&mut screen, &["a", "b", "c", "d"], 0);
    screen.frame();
    screen.down(100., 20.);
    screen.pull(100., 110.);
    screen
}

#[test]
fn changing_a_rows_value_keeps_the_drag() {
    for list in ["VStack", "List"] {
        for whole_list in [false, true] {
            let name = format!("{list}, whole list {whole_list}");
            let update = |screen: &mut Screen, value| {
                if whole_list { count(screen, &["a", "b", "c", "d"], value) } else { screen.send("count", &[value]) }
            };
            let mut screen = drag_counted(list);
            assert_eq!(screen.column(), "bcad", "{name}");
            update(&mut screen, 1);
            screen.settles();
            assert!(screen.lifts(), "{name}");
            assert_eq!(screen.column(), "bcad", "{name}");
            update(&mut screen, 2);
            screen.pull(100., 150.);
            assert_eq!(screen.column(), "bcda", "{name}");
            screen.up(100., 150.);
            update(&mut screen, 3);
            screen.settles();
            assert_eq!(screen.events, ["move 0 3"], "{name}");
            assert!(!screen.page.is_reordering(), "{name}");
            update(&mut screen, 4);
            screen.settles();
            assert_eq!(screen.column(), "abcd", "{name}");
            assert!(matches!(screen.value("rows"), Value::List(_)));
        }
    }
}

#[test]
fn a_value_changed_after_escape_shows_the_list_order() {
    let mut screen = drag_counted("VStack");
    screen.send("count", &[1]);
    assert!(screen.key("escape"));
    screen.settles();
    assert_eq!(screen.column(), "abcd");
    screen.drop_at(100., 110.);
    assert!(screen.events.is_empty(), "{:?}", screen.events);
}

#[test]
fn changing_the_row_order_still_ends_the_drag() {
    for list in ["VStack", "List"] {
        for (ids, order) in [(&["a", "b", "d", "c"][..], "abdc"), (&["a", "b", "c"], "abc-")] {
            let mut screen = drag_counted(list);
            count(&mut screen, ids, 0);
            screen.settles();
            assert!(!screen.page.is_reordering());
            screen.drop_at(100., 110.);
            assert!(screen.events.is_empty(), "{:?}", screen.events);
            assert_eq!(screen.column(), order, "{list}");
        }
    }
}

#[test]
fn a_held_row_waits_for_its_time_and_escape_ends_the_wait() {
    let mut screen = open(&LIST.replace(".onMove {", ".onMove(hold: true) {"));
    screen.down(100., 20.);
    assert!(screen.page.is_reordering() && !screen.lifts());
    assert!(!screen.key("escape"));
    screen.settles();
    assert!(!screen.page.is_reordering());
    screen.input(&[Touch::CancelPress]);
    screen.down(100., 20.);
    screen.settles();
    assert!(screen.lifts());
    assert!(screen.key("escape"));
    assert!(!screen.page.is_reordering());
}
