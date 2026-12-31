use super::*;

const SERIES: &str =
    r#"[["id": "b", "name": "Blue"], ["id": "a", "name": "Amber"], ["id": "c", "name": "Cherry"]]"#;
const BLUE: Point = Point { x: 40., y: 15. };
const AMBER: Point = Point { x: 130., y: 15. };
const CHERRY: Point = Point { x: 220., y: 15. };

fn legend() -> Charts {
    Charts::open(
        400.,
        30.,
        &format!(
            r#"state series = {SERIES}
state shown = null
ChartLegend(series: series, visible: $shown).onChange {{ emit("shown", newValue) }}
    .frame(width: 400, height: 30)"#
        ),
    )
}

fn named<'a>(id: &'a str) -> [(&'a str, Input<'a>); 1] {
    [("id", Input::Text(id))]
}

fn chip(charts: &Charts, index: usize) -> Frame {
    charts.chips(0)[index].0.shape.frame
}

fn hold(charts: &mut Charts, point: Point) -> Vec<String> {
    charts.down(point);
    charts.wait(0.4);
    charts.up(point);
    charts.calls()
}

fn places(charts: &Charts) -> Vec<f64> {
    let chips = charts.chips(0);
    chips.iter().map(|(chip, _)| chip.shape.frame.x).collect()
}

#[test]
fn a_press_switches_a_series_and_a_long_one_leaves_it_alone() {
    let mut charts = legend();
    for beside in [at(5., 15.), at(390., 15.)] {
        charts.click(beside);
        assert_eq!(hold(&mut charts, beside), [""; 0]);
    }
    assert!(!charts.act(Role::Group, 3));
    assert_eq!(charts.visible(0), [true; 3]);
    charts.click(AMBER);
    assert_eq!(charts.calls(), ["shown [b, c]"]);
    assert_eq!(hold(&mut charts, AMBER), ["shown [a]"]);
    assert_eq!(charts.visible(0), [false, true, false]);
    let rest = places(&charts);
    charts.click(AMBER);
    assert_eq!(charts.calls(), [""; 0]);
    assert_eq!(charts.state(1), "[a]");
    charts.wait(0.01);
    charts.wait(0.05);
    let moved: Vec<_> = places(&charts)
        .iter()
        .zip(&rest)
        .map(|(a, b)| a != b)
        .collect();
    assert_eq!(moved, [false, true, false]);
    assert_eq!(hold(&mut charts, AMBER), ["shown [b, a, c]"]);
    assert_eq!(charts.visible(0), [true; 3]);
}

#[test]
fn the_only_shown_name_shakes_and_comes_back() {
    let mut charts = legend();
    charts.set(1, Input::List(&[Input::Text("b")]));
    let rest = places(&charts);
    charts.click(BLUE);
    charts.wait(0.01);
    for (step, offset) in [0., -5., 5., -3.5, 3.5, -1.5, 0.].into_iter().enumerate() {
        charts.surface.now = 0.01 + 0.28 * step as f64 / 6.;
        charts.wait(0.);
        let shown = places(&charts);
        assert!(
            (shown[0] - rest[0] - offset).abs() < 1e-9,
            "{step} {shown:?}"
        );
        assert_eq!(shown[1..], rest[1..]);
    }
    for (time, moves) in [(0.28 - 1e-6, true), (0.28 + 1e-6, false)] {
        let mut charts = legend();
        charts.set(1, Input::List(&[Input::Text("b")]));
        charts.click(BLUE);
        charts.wait(0.01);
        charts.wait(time);
        assert_eq!(charts.page.snapshot().unwrap().moves_on, moves, "{time}");
        assert_eq!(places(&charts) != rest, moves, "{time}");
    }
}

#[test]
fn a_chosen_series_stays_until_the_page_names_others() {
    let mut charts = Charts::open(
        400.,
        100.,
        &format!(
            "state series = {SERIES}\nstate shown = null\nstate title = \"\"\nstate part = true
VStack {{ Text(title)\nif part {{ ChartLegend(series: series, visible: shown).frame(width: 400, height: 30) }} }}"
        ),
    );
    let cherry = at(CHERRY.x, charts.part(0, |_, _, frame| frame.y) + 15.);
    let alone = |charts: &mut Charts| {
        hold(charts, cherry);
        assert_eq!(charts.visible(0), [false, false, true]);
    };
    alone(&mut charts);
    charts.set(2, Input::Text("Growth"));
    assert_eq!(charts.visible(0), [false, false, true]);
    charts.set(3, Input::Bool(false));
    charts.set(3, Input::Bool(true));
    assert_eq!(charts.visible(0), [true; 3]);
    alone(&mut charts);
    charts.set(1, Input::List(&[Input::Text("a")]));
    assert_eq!(charts.visible(0), [false, true, false]);
    let (c, a) = (named("c"), named("a"));
    charts.set(0, Input::List(&[Input::Record(&c), Input::Record(&a)]));
    charts.set(1, Input::Null);
    assert_eq!(charts.visible(0), [true, true]);
    charts.set(0, Input::List(&[]));
    assert!(charts.visible(0).is_empty() && charts.chips(0).is_empty());
}

struct Names<F> {
    wide: F,
    asked: Vec<String>,
}

impl<F: Fn(&str) -> f64> AccessHost for Names<F> {}

impl<F: Fn(&str) -> f64> TextHost for Names<F> {
    fn segment_width(&mut self, label: &str, _: f32) -> Option<f64> {
        self.asked.push(label.to_owned());
        Some((self.wide)(label))
    }

    fn text(&mut self, item: TextItem<'_>, room: f64) -> TextAnswer {
        Room.text(item, room)
    }

    fn image(&mut self, name: &str) -> Size {
        Room.image(name)
    }
}

impl<F: Fn(&str) -> f64> Names<F> {
    fn new(wide: F) -> Self {
        Self {
            wide,
            asked: Vec::new(),
        }
    }

    fn open(&mut self, width: f64, source: &str) -> Charts {
        let surface = Surface {
            viewport: Size {
                width,
                height: 400.,
            },
            ..Surface::default()
        };
        let page =
            Page::open_owned(&compiled(source), Trust::App, &[], &[], surface, self).unwrap();
        Charts {
            page,
            surface,
            calls: Vec::new(),
        }
    }

    fn click(&mut self, charts: &mut Charts, point: Point) {
        let release = Touch::Release {
            point,
            window_local: None,
            cancelled: false,
        };
        for event in [Touch::ClickPress { point, clicks: 1 }, release] {
            let input = TimedInput { time: 0., event };
            let tap = |_, _, _| Tap::default();
            let page = &mut charts.page;
            page.step_inputs(&[], &[input], charts.surface, self, tap)
                .unwrap();
        }
    }
}

fn measured(charts: &Charts) -> Vec<Frame> {
    let place = charts.part(0, |_, _, frame| frame);
    let shown = charts.page.snapshot().unwrap();
    let commands = &shown.display.drawing().unwrap().commands;
    let mut parts = commands.iter();
    let legend = parts.find(|part| matches!(part.step, Step::Control { .. }));
    let chips = shown.layout.chart_chips(legend.unwrap().element);
    chips
        .iter()
        .map(|&chip| frame(chip.x + place.x, chip.y + place.y, chip.width, chip.height))
        .collect()
}

#[test]
fn chips_are_hit_inside_their_frames_and_in_every_row() {
    let mut host = Names::new(|_: &str| 5.);
    let mut charts = host.open(
        132.,
        r#"state shown = null
ChartLegend(series: [["name": "a"], ["name": "b"], ["name": "c"]], visible: $shown).frame(width: 132)"#,
    );
    assert_eq!(
        measured(&charts),
        [
            frame(16., 0., 45., 30.),
            frame(69., 0., 45., 30.),
            frame(16., 38., 45., 30.)
        ]
    );
    for (point, shown) in [
        (at(62., 15.), ""),
        (at(16., 34.), ""),
        (at(16., 0.), "[y1, y2]"),
        (at(38.5, 53.), "[y1]"),
    ] {
        host.click(&mut charts, point);
        assert_eq!(charts.state(0), shown, "{point:?}");
    }
    let mut empty = legend();
    empty.set(0, Input::List(&[]));
    for point in [at(0., 0.), BLUE] {
        empty.click(point);
        assert_eq!(empty.calls(), [""; 0]);
    }
}

#[test]
fn a_legend_without_a_width_is_320_wide_and_asks_for_the_names_in_order() {
    let size = |charts: &Charts| charts.part(0, |_, _, frame| (frame.width, frame.height));
    let mut host = Names::new(|_: &str| 20.);
    let wide = |part: &str| format!("ScrollView(.horizontal) {{ {part} }}");
    let charts = host.open(500., &wide(&format!("ChartLegend(series: {SERIES})")));
    assert_eq!(size(&charts), (320., 30.));
    assert!(!host.asked.is_empty());
    for names in host.asked.chunks(3) {
        assert_eq!(names, ["Blue", "Amber", "Cherry"]);
    }
    let failed = host.open(500., &wide(r#"Chart(type: .line, error: "failed")"#));
    assert_eq!(size(&failed), (320., 338.));
    host.asked.clear();
    let plain = host.open(200., "VStack { Chart(type: .line) }");
    assert_eq!((size(&plain), host.asked.len()), ((200., 250.), 0));
}

#[test]
fn a_currency_chart_resizes_from_skeleton_to_error_to_plot() {
    let mut charts = Charts::open(
        440.,
        420.,
        r##"state loading = true
state err = ""
state x = [1704067200, 1704153600, 1704240000]
state s = [["id": "y0", "name": "TON", "color": "#3497ED", "values": [1000000000, 2500000000, 1800000000]]]
VStack(spacing: 0) {
    Chart(type: .stackedBars, series: s, x: x, currency: "TON", rate: 5.5, loading: loading, skeletonSeries: 3, error: err, animated: false).id("chart")
}"##,
    );
    let chart = charts.page.named_instance("chart").unwrap() as usize;
    let height = |charts: &Charts| {
        let shown = charts.page.snapshot().unwrap();
        let element = shown.layout.element(chart).unwrap();
        shown.layout.layout.tree.n(element).frame.height
    };
    assert!(height(&charts) > 308.);
    charts
        .page
        .step(
            &[
                Event::Set(SlotId(0), Input::Bool(false)),
                Event::Set(SlotId(1), Input::Text("Unavailable")),
            ],
            &[],
            charts.surface,
            &mut Room,
        )
        .unwrap();
    assert_eq!(height(&charts), 338.);
    charts.set(1, Input::Text(""));
    assert_eq!(height(&charts), 250.);
}

fn pressed() -> Charts {
    Charts::open(
        400.,
        600.,
        r#"state series = [["id": "joined", "name": "joined"], ["id": "left", "name": "left"], ["id": "muted", "name": "muted"]]
state shown = null
state part = true
state side = 0
state busy = false
VStack(alignment: .leading, spacing: 0) {
    Rectangle().frame(width: 400, height: 500)
    if part {
        ChartLegend(series: series, visible: $shown).onChange { emit("shown", newValue) }
            .disabled(busy).frame(width: 400, height: 30).offset(x: side)
    }
    Spacer()
}"#,
    )
}

fn middle(chip: Frame) -> Point {
    at(chip.x + chip.width / 2., chip.y + 10.)
}

#[test]
fn a_click_counts_anywhere_on_the_chip_and_only_once() {
    let mut charts = pressed();
    let left = chip(&charts, 1);
    assert_eq!((left.y, left.height), (500., 30.));
    charts.down(middle(left));
    assert_eq!(charts.calls(), [""; 0]);
    charts.up(at(left.x + left.width - 1., 529.));
    assert_eq!(charts.calls(), ["shown [joined, muted]"]);
    charts.wait(1.);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn holding_a_chip_counts_once_after_four_tenths_of_a_second() {
    let mut charts = pressed();
    let (joined, muted) = (chip(&charts, 0), chip(&charts, 2));
    charts.down(middle(muted));
    charts.surface.now = 0.4 - 1e-9;
    charts.wait(0.);
    assert_eq!(charts.calls(), [""; 0]);
    charts.surface.now = 0.4;
    charts.wait(0.);
    assert_eq!(charts.calls(), ["shown [muted]"]);
    charts.drag(middle(joined));
    charts.up(middle(muted));
    charts.wait(1.);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn moving_on_the_chip_keeps_the_wait_and_leaving_it_keeps_only_the_click() {
    let mut charts = pressed();
    let left = chip(&charts, 1);
    charts.down(at(left.x, 510.));
    charts.drag(at(left.x + left.width - 1., 500.));
    charts.wait(0.4);
    assert_eq!(charts.calls(), ["shown [left]"]);

    let mut charts = pressed();
    charts.down(middle(left));
    charts.drag(at(left.x + left.width, 510.));
    charts.drag(middle(left));
    charts.wait(1.);
    assert_eq!(charts.calls(), [""; 0]);
    charts.up(middle(left));
    assert_eq!(charts.calls(), ["shown [joined, muted]"]);
}

#[test]
fn releasing_beside_the_chip_does_nothing() {
    let mut charts = pressed();
    let [joined, left, muted] = [0, 1, 2].map(|index| chip(&charts, index));
    for point in [
        at(joined.x + joined.width - 1., 510.),
        at(left.x - 1., 510.),
        at(left.x + left.width, 510.),
        at(muted.x, 510.),
        at(middle(left).x, 530.),
        at(900., 510.),
    ] {
        charts.down(middle(left));
        charts.up(point);
        charts.wait(1.);
        assert_eq!(charts.calls(), [""; 0], "{point:?}");
    }
}

#[test]
fn a_press_needs_a_chip_with_a_series() {
    let mut charts = pressed();
    let [left, muted] = [1, 2].map(|index| chip(&charts, index));
    for beside in [
        at(muted.x + muted.width + 50., 510.),
        at(left.x + left.width + 1., 510.),
        at(middle(left).x, 499.),
        at(middle(left).x, 531.),
    ] {
        assert_eq!(hold(&mut charts, beside), [""; 0], "{beside:?}");
    }
    let ids = ["joined", "left"].map(named);
    charts.set(
        0,
        Input::List(&[Input::Record(&ids[0]), Input::Record(&ids[1])]),
    );
    assert_eq!(hold(&mut charts, middle(muted)), [""; 0]);
    assert_eq!(hold(&mut charts, middle(left)), ["shown [left]"]);
}

#[test]
fn another_series_under_the_pointer_is_left_alone() {
    let ids = ["joined", "left", "muted"].map(named);
    let list = |order: &[usize]| {
        order
            .iter()
            .map(|&at| Input::Record(&ids[at]))
            .collect::<Vec<_>>()
    };
    for (changed, wanted) in [(&[0, 1, 2][..], 1), (&[1, 0, 2], 0), (&[0], 0), (&[], 0)] {
        for waits in [false, true] {
            let mut charts = pressed();
            charts.set(0, Input::List(&list(&[0, 1, 2])));
            let point = middle(chip(&charts, 1));
            charts.down(point);
            charts.set(0, Input::List(&list(changed)));
            if waits {
                charts.wait(0.4);
                charts.set(0, Input::List(&list(&[0, 1, 2])));
            }
            charts.up(point);
            assert_eq!(charts.calls().len(), wanted, "{changed:?} {waits}");
        }
    }
}

#[test]
fn the_series_is_found_where_the_legend_is_now() {
    let mut charts = pressed();
    let before = middle(chip(&charts, 1));
    let after = at(before.x + 100., 510.);
    charts.down(before);
    charts.set(3, Input::Int(100));
    charts.wait(0.4);
    assert_eq!(charts.calls(), [""; 0]);
    charts.up(after);
    assert_eq!(charts.calls(), [""; 0]);
    charts.down(after);
    charts.set(3, Input::Int(0));
    charts.drag(before);
    charts.wait(0.4);
    assert_eq!(charts.calls(), ["shown [left]"]);
}

#[test]
fn a_removed_or_disabled_legend_and_a_cancelled_press_do_nothing() {
    for (slot, value) in [(2, false), (4, true)] {
        let mut charts = pressed();
        let point = middle(chip(&charts, 1));
        charts.down(point);
        charts.set(slot, Input::Bool(value));
        charts.drag(point);
        charts.wait(0.4);
        charts.up(point);
        charts.set(slot, Input::Bool(!value));
        charts.wait(0.4);
        assert_eq!(charts.calls(), [""; 0], "{slot}");
        charts.click(point);
        assert_eq!(charts.calls(), ["shown [joined, muted]"], "{slot}");
    }
    for event in [
        Touch::CancelPress,
        Touch::Release {
            point: at(150., 510.),
            window_local: None,
            cancelled: true,
        },
    ] {
        let mut charts = pressed();
        charts.down(middle(chip(&charts, 1)));
        charts.touch(event);
        charts.wait(0.4);
        assert_eq!(charts.calls(), [""; 0]);
    }
    let mut charts = pressed();
    charts.down(middle(chip(&charts, 1)));
    charts.wait(0.25);
    charts.down(middle(chip(&charts, 2)));
    charts.wait(0.25);
    assert_eq!(charts.calls(), [""; 0]);
    charts.wait(0.25);
    assert_eq!(charts.calls(), ["shown [muted]"]);
}

#[test]
fn the_last_series_stays_and_the_page_hears_nothing() {
    let mut charts = pressed();
    charts.set(1, Input::List(&[Input::Text("joined")]));
    let joined = chip(&charts, 0);
    charts.click(middle(joined));
    assert_eq!(charts.calls(), [""; 0]);
    assert_eq!(charts.state(1), "[joined]");
    charts.wait(0.01);
    charts.wait(0.05);
    assert_ne!(chip(&charts, 0), joined);
    for visible in ["$shown", "[true, true]", "[]"] {
        let mut single = Charts::open(
            400.,
            30.,
            &format!(
                r#"state shown = null
ChartLegend(series: [["id": "only"]], visible: {visible}).onChange {{ emit("shown", newValue) }}"#
            ),
        );
        for time in [0., 0.4] {
            single.down(BLUE);
            single.wait(time);
            single.up(BLUE);
        }
        assert!(!single.act(Role::Group, 0), "{visible}");
        assert_eq!((single.calls(), single.state(0)), (vec![], "".into()));
        assert_eq!(single.visible(0), [true]);
    }
}

const TWO: &str = r#"[["name": "Joined"], ["name": "Left"]]"#;

fn look(names: &str, visible: &str, width: f64, style: &str, dark: bool) -> Charts {
    let surface = Surface {
        viewport: Size {
            width,
            height: 100.,
        },
        dark,
        ..Surface::default()
    };
    let source = format!(
        "ChartLegend(series: {names}, visible: {visible}, style: {style}).frame(width: {width})"
    );
    Charts::open_on(surface, &source)
}

fn drawing<T>(
    charts: &Charts,
    line: impl FnMut(&str, f32, f32) -> Result<Label, Error>,
    read: impl FnOnce(DisplayList<'_>) -> T,
) -> T {
    charts.part(0, |source, shown, frame| {
        let measure = |label: &str| Ok(width(label));
        let drawing = StepFills::chart_legend(source, shown, frame, measure, line);
        read(drawing.unwrap().unwrap().list())
    })
}

fn titles(charts: &Charts) -> (Vec<String>, Vec<u32>) {
    let mut titles = Vec::new();
    let line = |label: &str, size: f32, weight: f32| {
        assert_eq!((size, weight), (14., 500.));
        titles.push(label.to_owned());
        line(label, size, weight)
    };
    let inks = drawing(charts, line, |list| {
        list.text.iter().map(|word| word.tint.unwrap()).collect()
    });
    (titles, inks)
}

#[test]
fn glass_chips_have_a_light_border_and_a_sheen() {
    let charts = look(TWO, "[true, false]", 200., ".glass", false);
    let light = charts.chips(0);
    let [(on, Some(sheen)), (off, None)] = light[..] else {
        panic!("{light:?}")
    };
    let (names, inks) = titles(&charts);
    assert_eq!(names, ["✓ Joined", "Left"]);
    assert_eq!(inks, [0xffffffff, 0xf34c44ff]);
    assert_eq!(
        [on.shape.frame, off.shape.frame],
        [frame(16., 0., 88., 30.), frame(112., 0., 72., 30.)]
    );
    assert_eq!([on.shape.radii, off.shape.radii], [[15.; 4]; 2]);
    assert_eq!([on.color, off.color], [0x3497edff, 0]);
    assert_eq!([on.border, off.border], [1.; 2]);
    assert_eq!(
        [on.border_color, off.border_color],
        [0xffffff61, 0xf34c448c]
    );
    assert_eq!(
        (sheen.shape.frame, sheen.shape.radii),
        (frame(17., 1., 86., 28.), [14.; 4])
    );
    let dark = look(TWO, "[true, false]", 200., ".glass", true).chips(0);
    assert_eq!(
        [dark[0].0.border_color, dark[1].0.border_color],
        [0xffffff38, 0xf34c448c]
    );
}

#[test]
fn flat_chips_have_a_border_only_when_they_are_empty() {
    let charts = look(TWO, "[true, false]", 200., ".classic", true);
    let flat = charts.chips(0);
    let [(on, None), (off, None)] = flat[..] else {
        panic!("{flat:?}")
    };
    let (names, inks) = titles(&charts);
    assert_eq!(names, ["✓ Joined", "Left"]);
    assert_eq!(inks, [0xffffffff, 0xf34c44ff]);
    assert_eq!([on.shape.radii, off.shape.radii], [[6.; 4]; 2]);
    assert_eq!([on.color, off.color], [0x3497edff, 0]);
    assert_eq!([on.border, off.border], [0., 1.]);
    assert_eq!(
        [on.border_color, off.border_color],
        [0x3497edff, 0xf34c44ff]
    );
}

#[test]
fn a_chip_keeps_the_colour_of_its_series_and_a_fainter_part_has_its_own_opacity() {
    let faint =
        r##"[["name": "Joined", "color": "#33333380"], ["name": "Left", "color": "#33333380"]]"##;
    let charts = look(faint, "[true, false]", 200., ".glass", false);
    let chips = charts.chips(0);
    let (on, off) = (chips[0].0, chips[1].0);
    assert_eq!((on.color, on.border_color), (0x33333380, 0xffffff61));
    assert_eq!((off.color, off.border_color), (0, 0x3333338c));
    assert_eq!(titles(&charts).1, [0xffffffff, 0x33333380]);
}

#[test]
fn one_series_or_no_room_needs_no_legend() {
    let one = r#"[["name": "Joined"]]"#;
    for (names, visible, room, count) in [
        ("[]", "[]", 200., 0),
        (one, "[true]", 200., 0),
        (TWO, "[true, true]", 1., 0),
        (TWO, "[true, true]", 1.5, 2),
    ] {
        let chips = look(names, visible, room, ".glass", false).chips(0);
        assert_eq!(chips.len(), count, "{names} {room}");
        for (chip, sheen) in chips {
            let (chip, sheen) = (chip.shape.frame, sheen.unwrap().shape.frame);
            assert_eq!(sheen, frame(chip.x + 1., chip.y + 1., 0., 28.));
        }
    }
}

#[test]
fn a_shown_series_has_a_mark_and_a_sheen_that_ends_above_the_lower_edge() {
    let list = r#"[["name": "Joined"], ["name": "Left"], ["name": "A very long series name"]]"#;
    let charts = look(list, "[false, false]", 200., ".glass", false);
    assert_eq!(titles(&charts).0, ["Joined", "Left", "✓ A very long ser…"]);
    let chips = charts.chips(0);
    let filled: Vec<_> = chips.iter().map(|(chip, _)| chip.color != 0).collect();
    assert_eq!(filled, [false, false, true]);
    assert_eq!(chips[2].0.shape.frame, frame(16., 38., 168., 30.));
    let stops: Vec<_> = drawing(&charts, line, |list| {
        let stops = list.stops.iter();
        stops.map(|stop| (stop.at, stop.color)).collect()
    });
    assert_eq!(
        stops,
        [(0., 0xffffff3d), (0.6, 0xffffff00), (1., 0xffffff00)]
    );
}

#[test]
fn a_name_stands_in_the_middle_of_its_chip_on_whole_points() {
    let list = r#"[["name": "A very long series name"], ["name": "Joined"]]"#;
    let charts = look(list, "null", 200., ".glass", false);
    let chip = chip(&charts, 1);
    assert_eq!(chip, frame(16., 38., 88., 30.));
    let line = |_: &str, _: f32, _: f32| {
        Ok(Label {
            block: 0,
            width: 47.,
            height: 16.,
            ascent: 14.,
        })
    };
    let (x, y) = drawing(&charts, line, |list| {
        let word = &list.text[1];
        (f64::from(word.x), f64::from(word.baseline) - 14.)
    });
    assert_eq!((x - 0.5 - chip.x, y - 0.5 - chip.y), (19., 5.));
}

#[test]
fn drawn_chips_are_the_ones_the_layout_measured() {
    let names = ["Joined", "A very long series name", "🇮🇹 Café"];
    let mut host = Names::new(width);
    let mut charts = host.open(
        300.,
        r#"VStack { ChartLegend(series: [["name": "Joined"], ["name": "A very long series name"], ["name": "🇮🇹 Café"]], visible: [false, true], style: .classic) }"#,
    );
    let whole = &["Joined", "✓ A very long series n…", "✓ 🇮🇹 Café"][..];
    for (room, titles) in [
        (240., whole),
        (104., &["Joi…", "✓ A v…", "✓ 🇮🇹 C…"]),
        (72., &["✓ ", "✓ "]),
        (240., whole),
    ] {
        host.asked.clear();
        charts.surface.viewport.width = room;
        let page = &mut charts.page;
        page.step(&[], &[], charts.surface, &mut host).unwrap();
        let (mut asked, mut shown) = (Vec::new(), Vec::new());
        let drawn: Vec<_> = charts.part(0, |source, snapshot, frame| {
            let measure = |label: &str| {
                asked.push(label.to_owned());
                Ok(width(label))
            };
            let line = |label: &str, size: f32, weight: f32| {
                shown.push(label.to_owned());
                line(label, size, weight)
            };
            let drawing = StepFills::chart_legend(source, snapshot, frame, measure, line);
            let drawing = drawing.unwrap().unwrap();
            let quads = drawing.list().quads.iter();
            quads.map(|quad| quad.shape.frame).collect()
        });
        assert!(!host.asked.is_empty());
        for layout in host.asked.chunks(asked.len()) {
            assert_eq!(asked, layout, "{room}");
        }
        asked.retain(|label| names.contains(&label.as_str()));
        assert_eq!(asked, names, "{room}");
        assert_eq!(shown, titles, "{room}");
        assert_eq!(drawn, measured(&charts), "{room}");
        let height = charts.part(0, |_, _, frame| frame.y + frame.height);
        assert_eq!(drawn[2].y + 30., height, "{room}");
    }
}

fn restored_series(hold_until_due: bool) {
    let names = ["joined", "left", "muted"].map(named);
    let all = [Input::Record(&names[0]), Input::Record(&names[1]), Input::Record(&names[2])];
    let remaining = [Input::Record(&names[0]), Input::Record(&names[2])];
    let mut charts = pressed();
    charts.set(0, Input::List(&all));
    let point = middle(chip(&charts, 1));
    charts.down(point);
    charts.set(0, Input::List(&remaining));
    charts.set(0, Input::List(&all));
    if hold_until_due {
        charts.wait(0.4);
    }
    charts.up(point);
    let calls = charts.calls();
    assert!(calls.is_empty(), "restored series, hold={hold_until_due}: {calls:?}");
    charts.click(point);
    assert_eq!(charts.calls(), ["shown [joined, muted]"]);
}

#[test]
fn a_series_that_disappears_and_returns_cannot_take_an_old_click() {
    restored_series(false);
}

#[test]
fn a_series_that_disappears_and_returns_cannot_take_an_old_hold() {
    restored_series(true);
}

#[test]
fn a_hidden_and_restored_legend_cannot_take_the_old_hold() {
    for parent in [false, true] {
        for long in [false, true] {
            let hidden = ".hidden(off)";
            let (own, outer) = if parent { ("", hidden) } else { (hidden, "") };
            let mut charts = Charts::open(400., 30., &format!(r#"state series = {SERIES}
state shown = null
state off = false
VStack {{ ChartLegend(series: series, visible: $shown).onChange {{ emit("shown", newValue) }}.frame(width: 400, height: 30){own} }}{outer}"#));
            let point = middle(chip(&charts, 1));
            charts.down(point);
            charts.set(2, Input::Bool(true));
            charts.set(2, Input::Bool(false));
            if long { charts.wait(0.4); }
            charts.up(point);
            let calls = charts.calls();
            assert!(calls.is_empty(), "parent {parent}, long {long}: {calls:?}");
            charts.click(point);
            assert_eq!(charts.calls(), ["shown [b, c]"]);
        }
    }
}

#[test]
fn an_explicitly_transparent_legend_keeps_its_click() {
    let mut charts = Charts::open(400., 30., &format!(r#"state series = {SERIES}
state shown = null
state off = false
ChartLegend(series: series, visible: $shown).onChange {{ emit("shown", newValue) }}.frame(width: 400, height: 30).opacity(off ? 0 : 1)"#));
    let point = middle(chip(&charts, 1));
    charts.down(point);
    charts.set(2, Input::Bool(true));
    charts.set(2, Input::Bool(false));
    charts.up(point);
    assert_eq!(charts.calls(), ["shown [b, c]"]);
}

#[test]
fn a_legend_wraps_in_a_narrow_window() {
    let source = r#"state shown = null
ChartLegend(series: [["id": "y0", "name": "A"], ["id": "y1", "name": "B"]], visible: $shown).frame(width: 100)"#;
    let mut host = Names::new(|_: &str| 5.);
    let second_row = at(38., 53.);
    let mut narrow = host.open(100., source);
    host.click(&mut narrow, second_row);
    assert_eq!(narrow.state(0), "[y0]");
    let mut wide = host.open(300., &source.replace("width: 100", "width: 300"));
    let before = wide.state(0);
    host.click(&mut wide, second_row);
    assert_eq!(wide.state(0), before);
    host.click(&mut wide, at(38., 15.));
    assert_eq!(wide.state(0), "[y1]");
}
