use super::*;

const LINES: &str = r#"[["id": "a", "name": "Joined", "values": [1, 2, 3]], ["id": "b", "name": "Left", "values": [3, 2, 1]]]"#;
const HEARS_RANGE: &str = r#").onChange { emit("range", newValue) }.padding(0"#;
const HEARS_SERIES: &str = r#").onChange { emit("visible", newValue) }.padding(0"#;
const GIVEN: u32 = 3;
const SERIES: u32 = 4;
const KIND: u32 = 5;
const FLAG: u32 = 7;

fn page(
    width: f64,
    [days, lines, given]: [&str; 3],
    kind: &str,
    [chart, preview, legend]: [&str; 3],
) -> Charts {
    Charts::open(
        width,
        340.,
        &format!(
            r#"state range = [0, 1]
state other = [0, 1]
state visible = ["a", "b"]
state given = {given}
state lines = {lines}
state kind = "{kind}"
state days = {days}
state flag = false
VStack {{
    Chart(type: kind, x: days, series: lines{chart}).frame(height: 250)
        .onZoom {{ emit("zoom", x, index) }}.onZoomOut {{ emit("out") }}
    ChartPreview(type: kind, x: days, series: lines{preview}).frame(height: 42)
    ChartLegend(series: lines{legend}).frame(height: 30)
}}"#
        ),
    )
}

fn card(kind: &str, chart: &str, preview: &str, legend: &str) -> Charts {
    page(
        232.,
        ["[1, 2, 3]", LINES, "null"],
        kind,
        [chart, preview, legend],
    )
}

fn two_days(kind: &str, given: &str, more: &str) -> Charts {
    let lines = r#"[["id": "a", "name": "a", "values": [1, 5]], ["id": "b", "name": "b", "values": [1, 5]]]"#;
    let chart = format!(", range: given{more}, zoomToPie: true");
    let strip = format!(", range: given{more}{HEARS_RANGE}");
    page(232., ["[0, 1]", lines, given], kind, [&chart, &strip, ""])
}

fn ten_days(kind: &str, given: &str, chart: &str, preview: &str) -> Charts {
    let values = |step: usize| format!("{:?}", (1..=10).map(|day| day * step).collect::<Vec<_>>());
    let lines = format!(
        r#"[["id": "a", "name": "a", "values": {}], ["id": "b", "name": "b", "values": {}]]"#,
        values(10),
        values(5)
    );
    page(
        232.,
        ["[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]", &lines, given],
        kind,
        [chart, preview, ""],
    )
}

fn on(charts: &Charts, part: usize, x: f64) -> Point {
    let place = charts.part(part, |_, _, frame| frame);
    at(place.x + x, place.y + if part == 0 { 150. } else { 21. })
}

fn pull(charts: &mut Charts, from: f64, to: f64) {
    charts.down(on(charts, 1, from));
    charts.drag(on(charts, 1, to));
    charts.up(on(charts, 1, to));
}

fn close(charts: &mut Charts) {
    let top = charts.part(0, |_, _, frame| frame.y);
    charts.click(at(24., top + 20.));
}

fn hide(charts: &mut Charts, legend: usize, chip: usize) {
    let chip = charts.chips(legend)[chip].0.shape.frame;
    charts.click(at(chip.x + chip.width / 2., chip.y + chip.height / 2.));
}

fn give(charts: &mut Charts, [lower, upper]: [f64; 2]) {
    charts.set(
        GIVEN,
        Input::List(&[Input::Double(lower), Input::Double(upper)]),
    );
}

fn rows(charts: &mut Charts, ids: [&str; 2], values: [&[f64]; 2]) {
    let values = values.map(|row| row.iter().copied().map(Input::Double).collect::<Vec<_>>());
    let rows = [0, 1].map(|at| {
        [
            ("id", Input::Text(ids[at])),
            ("values", Input::List(&values[at])),
        ]
    });
    charts.set(
        SERIES,
        Input::List(&[Input::Record(&rows[0]), Input::Record(&rows[1])]),
    );
}

fn range(charts: &Charts, index: usize) -> [f64; 2] {
    let range = charts.part(index, |source, _, _| source.target_range().unwrap());
    [range.lower, range.upper]
}

fn ranges(charts: &Charts) -> [[f64; 2]; 2] {
    [range(charts, 0), range(charts, 1)]
}

fn shown(charts: &Charts) -> [f64; 2] {
    charts.part(0, |source, _, _| {
        let range = source.motion.unwrap().range;
        [range.lower, range.upper]
    })
}

fn moves(charts: &Charts) -> bool {
    charts.page.snapshot().unwrap().moves_on
}

fn masks(charts: &Charts) -> [Vec<bool>; 2] {
    [charts.visible(0), charts.visible(1)]
}

fn pie(charts: &Charts, index: usize) -> Option<(usize, [f64; 2])> {
    charts.part(index, |source, _, _| {
        source.zoomed_to_pie().then(|| {
            let drawing = source
                .stroke_preview(frame(0., 0., 200., 40.), 1., false)
                .unwrap()
                .unwrap();
            assert!(drawing.strokes.is_empty() && drawing.bands.is_empty());
            (drawing.bars[0].1.len(), [drawing.lower, drawing.upper])
        })
    })
}

fn pies(charts: &Charts) -> [Option<(usize, [f64; 2])>; 2] {
    [pie(charts, 0), pie(charts, 1)]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn bound_card(kind: &str, count: i64, given: [f64; 2], options: &str) -> Charts {
    let days = (0..count).map(|day| (1_704_067_200 + day * 86_400) as f64).collect::<Vec<_>>();
    let series = |multiplier| (1..=count).map(|day| (day * multiplier) as f64).collect::<Vec<_>>();
    let (joined, left) = (series(10), series(5));
    Charts::open(400., 340., &format!(
        r##"state days = {days:?}
state series = [
    ["id": "y0", "name": "Joined", "color": "#34C759", "values": {joined:?}],
    ["id": "y1", "name": "Left", "color": "#FF3B30", "values": {left:?}]
]
state range = {given:?}
state visible = ["y0", "y1"]
VStack(spacing: 0) {{
    Chart(type: "{kind}", series: series, x: days, range: $range, visible: $visible{options}).height(250).fillWidth()
        .onZoom {{ emit("zoom", x, index) }}.onZoomOut {{ emit("zoomOut") }}
    ChartPreview(type: "{kind}", series: series, x: days, range: $range, visible: $visible, minRange: 0.1).height(48).fillWidth()
        .onChange {{ emit("range", newValue) }}
    ChartLegend(series: series, visible: $visible).fillWidth()
        .onChange {{ emit("visible", newValue) }}
}}"##
    ))
}

#[test]
fn bound_preview_resizes_pans_and_resets_the_range() {
    let preview = |fraction| at(16. + 368. * fraction, 274.);
    let check = |charts: &mut Charts, expected: [f64; 2]| {
        let calls = charts.calls();
        let call = calls.last().unwrap().strip_prefix("range [").unwrap().strip_suffix(']').unwrap();
        let actual: Vec<f64> = call.split(", ").map(|part| part.parse().unwrap()).collect();
        assert_eq!(actual.len(), 2);
        assert!(actual.iter().zip(expected).all(|(&a, b)| (a - b).abs() <= 1e-6), "{actual:?} != {expected:?}");
    };
    for (from, first, to, after_first, after_second) in [
        (0.8, 0.9, 0., [0.2, 0.9], [0.2, 0.3]),
        (0.2, 0.1, 1., [0.1, 0.8], [0.7, 0.8]),
    ] {
        let mut charts = bound_card("line", 5, [0.2, 0.8], "");
        charts.down(preview(from));
        charts.drag(preview(first));
        charts.up(preview(first));
        check(&mut charts, after_first);
        charts.down(preview(first));
        charts.drag(preview(0.5));
        charts.drag(preview(to));
        charts.up(preview(to));
        check(&mut charts, after_second);
    }

    let mut charts = bound_card("line", 5, [0.2, 0.8], "");
    charts.down(preview(0.5));
    for (point, expected) in [(0.6, [0.3, 0.9]), (1., [0.4, 1.]), (0., [0., 0.6])] {
        charts.drag(preview(point));
        check(&mut charts, expected);
    }
    charts.up(preview(0.));

    let mut charts = bound_card("line", 5, [0.2, 0.8], "");
    let point = preview(0.5);
    charts.touch(Touch::ClickPress { point, clicks: 2 });
    charts.up(point);
    check(&mut charts, [0., 1.]);
}

#[test]
fn chart_clicks_select_dates_only_when_the_chart_takes_them() {
    let middle = at(200., 100.);
    let mut charts = bound_card("line", 5, [0., 1.], ", zoomable: true");
    for (point, event) in [(middle, "zoom 1704240000 2"), (at(384., 100.), "zoom 1704412800 4")] {
        charts.click(point);
        assert_eq!(charts.calls(), [event]);
    }
    for options in [
        "",
        ", zoomable: true, loading: true",
        r#", zoomable: true, error: "No data""#,
    ] {
        let mut charts = bound_card("line", 5, [0., 1.], options);
        charts.click(middle);
        assert!(charts.calls().is_empty(), "{options}");
    }
    for (from, through) in [(100., [200., 300.]), (200., [300., 200.])] {
        charts.down(at(from, 100.));
        for x in through {
            charts.drag(at(x, 100.));
        }
        charts.up(at(through[1], 100.));
        assert!(charts.calls().is_empty());
    }

    let mut charts = bound_card("line", 5, [0., 1.], ", zoomable: true, zoomed: true");
    charts.click(middle);
    assert!(charts.calls().is_empty());
    charts.click(at(24., 20.));
    assert_eq!(charts.calls(), ["zoomOut"]);
}

#[test]
fn a_click_selects_the_interval_of_bars_and_dual_axis_steps() {
    for (kind, options) in [
        ("bars", ", zoomable: true"),
        ("stackedBars", ", zoomable: true"),
        ("step", ", zoomable: true, dualAxis: true"),
    ] {
        let mut charts = bound_card(kind, 7, [0., 1.], options);
        for index in 0..7 {
            for part in [0.1, 0.4, 0.6, 0.9] {
                charts.click(at(16. + 368. * (f64::from(index) + part) / 7., 100.));
            }
            let event = format!("zoom {} {index}", 1_704_067_200 + index * 86_400);
            assert_eq!(charts.calls(), [event.as_str(); 4], "{kind}");
        }
    }
    let mut charts = bound_card("step", 5, [0., 1.], ", zoomable: true");
    charts.click(at(16. + 368. * 2.25 / 5., 100.));
    assert_eq!(charts.calls(), ["zoom 1704153600 1"]);
}

#[test]
fn parts_are_found_through_groups_and_the_first_of_a_kind_counts() {
    let chart = format!("Chart(type: .line, x: [1, 2, 3], series: {LINES}).frame(height: 100)");
    let strip =
        format!("ChartPreview(type: .line, x: [1, 2, 3], series: {LINES}).frame(height: 42)");
    let source = format!(
        "state grouped = true\nVStack {{\nVStack {{ {chart} }}\nif grouped {{ {chart}\n{strip} }}\n{chart}\nChartLegend(series: {LINES}).frame(height: 30)\n{strip}\n}}"
    );
    let mut charts = Charts::open(232., 460., &source);
    hide(&mut charts, 4, 0);
    let (all, left) = (vec![true, true], vec![false, true]);
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|index| charts.visible(index)),
        [&all, &left, &left, &all, &left, &all].map(Vec::clone)
    );
    charts.down(on(&charts, 2, 216.));
    charts.drag(on(&charts, 2, 116.));
    charts.up(on(&charts, 2, 116.));
    assert_eq!(
        [0, 1, 2, 3, 5].map(|index| range(&charts, index)),
        [[0., 1.], [0., 0.5], [0., 0.5], [0., 1.], [0., 1.]]
    );
}

#[test]
fn a_click_opens_and_closes_the_pie_on_the_chart_and_its_strip() {
    let mut charts = card("percent", ", zoomToPie: true", "", "");
    assert_eq!(pies(&charts), [None; 2]);
    charts.click(on(&charts, 0, 16.));
    assert_eq!(pies(&charts), [Some((3, [0., 1. / 3.])); 2]);
    close(&mut charts);
    assert_eq!(pies(&charts), [None; 2]);
    charts.set(KIND, Input::Text("pie"));
    charts.click(on(&charts, 0, 146.));
    assert_eq!(pies(&charts), [None; 2]);
}

#[test]
fn the_page_hears_only_of_zooms_and_a_zoom_opens_no_pie() {
    let mut charts = card(
        "percent",
        ", zoomToPie: true, zoomable: true, zoomed: flag",
        "",
        "",
    );
    charts.click(on(&charts, 0, 116.));
    assert!(pie(&charts, 0).is_some());
    close(&mut charts);
    let top = charts.part(0, |_, _, frame| frame.y);
    charts.click(at(200., top + 20.));
    assert_eq!(charts.calls(), [""; 0]);
    charts.set(KIND, Input::Text("line"));
    charts.click(on(&charts, 0, 116.));
    assert_eq!(pies(&charts), [None; 2]);
    charts.set(FLAG, Input::Bool(true));
    close(&mut charts);
    assert_eq!(charts.calls(), ["zoom 2 1", "out"]);
    assert_eq!(pies(&charts), [None; 2]);
}

#[test]
fn a_range_moves_the_chart_at_once_and_reaches_the_page() {
    let mut charts = card("percent", ", zoomToPie: true", HEARS_RANGE, "");
    charts.wait(1.);
    charts.down(on(&charts, 1, 216.));
    charts.drag(on(&charts, 1, 116.));
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0., 0.5]; 2]);
    assert_eq!(charts.calls(), ["range [0, 0.5]"]);
}

#[test]
fn a_day_of_the_pie_stays_on_the_card_and_the_dragged_strip_counts() {
    let second = "ChartPreview(type: kind, x: days, series: lines).onChange { emit(\"second\", newValue) }.padding(0";
    let strips = format!("{HEARS_RANGE}).frame(height: 42)\n{second}");
    let mut charts = card("percent", ", zoomToPie: true", &strips, "");
    charts.click(on(&charts, 0, 16.));
    assert_eq!(pie(&charts, 2), None);
    pull(&mut charts, 40., 110.);
    let day = Some((3, [1. / 3., 2. / 3.]));
    assert_eq!(pies(&charts), [day; 2]);
    assert_eq!(charts.calls(), [""; 0]);
    assert_eq!([0, 1, 2].map(|index| range(&charts, index)), [[0., 1.]; 3]);
    charts.down(on(&charts, 2, 216.));
    charts.drag(on(&charts, 2, 116.));
    charts.up(on(&charts, 2, 116.));
    assert_eq!(charts.calls(), ["second [0, 0.5]"]);
    assert_eq!(range(&charts, 2), [0., 0.5]);
    assert_eq!(pies(&charts), [day; 2]);
    close(&mut charts);
    pull(&mut charts, 216., 66.);
    assert_eq!(charts.calls(), ["range [0, 0.25]"]);
    assert_eq!(ranges(&charts), [[0., 0.25]; 2]);
}

#[test]
fn a_chart_with_a_range_of_its_own_waits_for_the_page() {
    let mut charts = card("line", ", range: $other", ", range: $range", "");
    pull(&mut charts, 216., 116.);
    charts.settle();
    assert_eq!([range(&charts, 0), shown(&charts)], [[0., 1.]; 2]);
    assert_eq!(range(&charts, 1), [0., 0.5]);
    assert_eq!([charts.state(0), charts.state(1)], ["[0, 0.5]", "[0, 1]"]);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn chosen_series_reach_the_page_and_the_card() {
    let mut charts = card("percent", ", zoomToPie: true", "", HEARS_SERIES);
    hide(&mut charts, 2, 0);
    assert_eq!(charts.calls(), ["visible [b]"]);
    assert_eq!(masks(&charts), [[false, true]; 2]);
    let mut charts = Charts::open(
        232.,
        300.,
        &format!(
            "state visible = [\"a\", \"b\"]\nVStack {{\nChart(type: .line, x: [1, 2, 3], series: {LINES}).frame(height: 250)\nChartLegend(series: {LINES}, visible: $visible).frame(height: 30)\n}}"
        ),
    );
    hide(&mut charts, 1, 0);
    assert_eq!(charts.state(0), "[b]");
    assert_eq!(charts.calls(), [""; 0]);
    assert_eq!(masks(&charts), [[true, true], [false, true]]);
}

#[test]
fn a_range_moves_a_chart_with_the_same_range_and_reaches_who_asked() {
    let (bound, other) = (", range: $range", ", range: $other");
    let hears = format!("{bound}{HEARS_RANGE}");
    for (chart, preview, follows, written, told) in [
        (bound, bound, true, true, false),
        ("", "", true, false, false),
        (other, bound, false, true, false),
        ("", bound, false, true, false),
        (bound, "", false, false, false),
        ("", HEARS_RANGE, true, false, true),
        (other, &hears, false, true, true),
    ] {
        let mut charts = card("line", chart, preview, "");
        charts.wait(1.);
        charts.down(on(&charts, 1, 216.));
        charts.drag(on(&charts, 1, 116.));
        charts.wait(0.);
        let half = |chosen: bool| [0., if chosen { 0.5 } else { 1. }];
        assert_eq!(
            [shown(&charts), range(&charts, 0), range(&charts, 1)],
            [half(follows), half(follows), half(true)],
            "{chart} {preview}"
        );
        assert_eq!(
            [charts.state(0), charts.state(1)],
            [if written { "[0, 0.5]" } else { "[0, 1]" }, "[0, 1]"],
            "{chart} {preview}"
        );
        let calls: &[&str] = if told { &["range [0, 0.5]"] } else { &[] };
        assert_eq!(charts.calls(), calls, "{chart} {preview}");
    }
}

#[test]
fn the_days_of_a_pie_stay_between_the_strip_and_the_chart() {
    let hears = format!(", range: $range{HEARS_RANGE}");
    let mut charts = card("percent", ", zoomToPie: true, range: $other", &hears, "");
    charts.click(on(&charts, 0, 16.));
    pull(&mut charts, 40., 110.);
    assert_eq!(pies(&charts), [Some((3, [1. / 3., 2. / 3.])); 2]);
    assert_eq!([charts.state(0), charts.state(1)], ["[0, 1]"; 2]);
    assert_eq!(charts.calls(), [""; 0]);
    close(&mut charts);
    pull(&mut charts, 216., 116.);
    assert_eq!(ranges(&charts), [[0., 1.], [0., 0.5]]);
    assert_eq!([charts.state(0), charts.state(1)], ["[0, 0.5]", "[0, 1]"]);
    assert_eq!(charts.calls(), ["range [0, 0.5]"]);
}

#[test]
fn series_of_the_page_reach_the_charts_through_it() {
    for (legend, follows, written, told) in [
        (", visible: $visible", false, true, false),
        ("", true, false, false),
        (HEARS_SERIES, true, false, true),
    ] {
        let mut charts = card("line", "", "", legend);
        hide(&mut charts, 2, 0);
        assert_eq!(masks(&charts), [[!follows, true]; 2], "{legend}");
        assert_eq!(charts.visible(2), [false, true], "{legend}");
        let state = if written { "[b]" } else { "[a, b]" };
        assert_eq!(charts.state(2), state, "{legend}");
        let calls: &[&str] = if told { &["visible [b]"] } else { &[] };
        assert_eq!(charts.calls(), calls, "{legend}");
    }
}

fn tooltip(charts: &Charts) -> bool {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        chart
            .overlay
            .is_some_and(|overlay| overlay.tooltip.is_some())
    })
}

#[test]
fn a_drag_and_the_days_of_a_pie_have_ranges_of_their_own() {
    let lines = r#"[["id": "a", "name": "a", "values": [1, 2, 3, 4]], ["id": "b", "name": "b", "values": [4, 3, 2, 1]]]"#;
    let mut charts = page(
        232.,
        ["[1, 2, 3, 4]", lines, "null"],
        "percent",
        [", zoomToPie: true", HEARS_RANGE, ""],
    );
    pull(&mut charts, 216., 96.);
    charts.down(on(&charts, 1, 16.));
    charts.drag(on(&charts, 1, 36.));
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0.1, 0.4]; 2]);
    assert_eq!(charts.calls(), ["range [0, 0.4]", "range [0.1, 0.4]"]);
    charts.drag(on(&charts, 1, 36.));
    charts.up(on(&charts, 1, 36.));
    assert_eq!(charts.calls(), [""; 0]);
    charts.click(on(&charts, 0, 116.));
    let slice = on(&charts, 0, 146.);
    charts.hover(slice.x, slice.y);
    assert!(tooltip(&charts));
    pull(&mut charts, 90., 200.);
    assert!(!tooltip(&charts));
    assert_eq!(pies(&charts), [Some((4, [0.75, 1.])); 2]);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn a_range_of_the_page_during_a_pie_waits_for_its_end() {
    let mut charts = card(
        "percent",
        ", zoomToPie: true, range: given",
        ", range: given",
        "",
    );
    charts.click(on(&charts, 0, 16.));
    let day = pies(&charts);
    assert!(day[0].is_some());
    give(&mut charts, [0.25, 0.75]);
    assert_eq!(pies(&charts), day);
    close(&mut charts);
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0.25, 0.75]; 2]);
    charts.wait(0.02);
    assert_eq!(shown(&charts), [0.25, 0.75]);
    charts.set(GIVEN, Input::Null);
    charts.wait(0.);
    assert_eq!(
        [shown(&charts), range(&charts, 0)],
        [[0.25, 0.75], [0., 1.]]
    );
    assert!(moves(&charts));
    assert_eq!(range(&charts, 1), [0., 1.]);
}

#[test]
fn a_day_of_a_pie_leaves_the_range_of_the_page_alone() {
    let mut charts = ten_days(
        "percent",
        "[0.2, 0.8]",
        ", zoomToPie: true, range: given",
        ", range: given",
    );
    charts.click(on(&charts, 0, 116.));
    charts.wait(0.);
    let day = pies(&charts);
    assert_eq!(day[0].map(|day| day.0), Some(7));
    give(&mut charts, [0.1, 0.9]);
    charts.wait(0.);
    assert_eq!(pies(&charts), day);
    charts.click(on(&charts, 1, 20.));
    let first = pies(&charts);
    assert_eq!(first[0], first[1]);
    assert_eq!(first[0].unwrap().1[0], 0.);
    assert_ne!(first, day);
    close(&mut charts);
    charts.wait(0.);
    assert_eq!(pies(&charts), [None; 2]);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0.1, 0.9]; 2]);
    charts.wait(0.02);
    assert_eq!(shown(&charts), [0.1, 0.9]);
}

#[test]
fn picked_series_live_through_loading_and_are_forgotten_without_data() {
    let lines =
        r#"[["id": "a", "name": "a", "values": [1]], ["id": "b", "name": "b", "values": [1]]]"#;
    let mut charts = page(
        232.,
        ["[1]", lines, "null"],
        "line",
        [", loading: flag, visible: given", ", visible: given", ""],
    );
    hide(&mut charts, 2, 0);
    charts.set(FLAG, Input::Bool(true));
    charts.wait(1.);
    charts.set(FLAG, Input::Bool(false));
    assert_eq!(masks(&charts), [[false, true]; 2]);
    charts.set(GIVEN, Input::List(&[Input::Text("a")]));
    assert_eq!(masks(&charts), [[true, false]; 2]);
    charts.set(GIVEN, Input::Null);
    assert_eq!(masks(&charts), [[false, true]; 2]);
    charts.set(SERIES, Input::List(&[]));
    rows(&mut charts, ["a", "b"], [&[1.], &[1.]]);
    assert_eq!(masks(&charts), [[true, true]; 2]);
}

#[test]
fn only_new_data_or_a_new_type_closes_the_pie_of_a_strip() {
    let mut charts = two_days("percent", "null", "");
    charts.click(on(&charts, 0, 16.));
    let day = Some((2, [0., 0.5]));
    assert_eq!(pies(&charts), [day; 2]);
    rows(&mut charts, ["a", "b"], [&[1., 5.], &[1., 5.]]);
    assert_eq!(pies(&charts), [day; 2]);
    rows(&mut charts, ["a", "b"], [&[2., 5.], &[2., 5.]]);
    assert_eq!(pies(&charts), [None; 2]);
    charts.click(on(&charts, 0, 16.));
    assert_eq!(pies(&charts), [day; 2]);
    charts.set(KIND, Input::Text("bars"));
    assert_eq!(pies(&charts), [None; 2]);
    charts.part(1, |source, _, _| {
        let drawing = source
            .stroke_preview(frame(16., 1., 200., 40.), 1., false)
            .unwrap()
            .unwrap();
        let bars = drawing
            .bars
            .iter()
            .map(|(series, bars)| (*series, bars.len()));
        assert_eq!(bars.collect::<Vec<_>>(), [(0, 2), (1, 2)]);
    });
}

#[test]
fn picked_series_stay_until_the_ids_change() {
    let lines = r#"[["id": "a", "name": "a", "values": [1, 5]], ["id": "b", "name": "b", "values": [1, 5]]]"#;
    let mut charts = page(
        232.,
        ["[0, 1]", lines, "null"],
        "percent",
        [", zoomToPie: true, visible: given", ", visible: given", ""],
    );
    hide(&mut charts, 2, 1);
    assert_eq!(masks(&charts), [[true, false]; 2]);
    charts.click(on(&charts, 0, 16.));
    assert!(pie(&charts, 1).is_some());
    rows(&mut charts, ["a", "b"], [&[2., 5.], &[2., 5.]]);
    assert_eq!(pies(&charts), [None; 2]);
    assert_eq!(masks(&charts), [[true, false]; 2]);
    charts.set(KIND, Input::Text("bars"));
    charts.set(GIVEN, Input::List(&[Input::Text("b")]));
    assert_eq!(masks(&charts), [[false, true]; 2]);
    charts.set(GIVEN, Input::Null);
    assert_eq!(masks(&charts), [[true, false]; 2]);
    rows(&mut charts, ["b", "a"], [&[2., 5.], &[2., 5.]]);
    assert_eq!(masks(&charts), [[true, true]; 2]);
}

#[test]
fn a_paged_strip_takes_its_range_and_has_no_ends_to_pull() {
    let mut charts = two_days("line", "[0.2, 0.8]", ", paged: true");
    assert_eq!(ranges(&charts), [[0.2, 0.8]; 2]);
    assert_eq!(pies(&charts), [None; 2]);
    pull(&mut charts, 176., 196.);
    let [lower, upper] = range(&charts, 1);
    assert!(near(lower, 0.3) && near(upper, 0.9), "{lower} {upper}");
}

#[test]
fn a_drag_moves_the_range_until_it_ends() {
    let mut charts = two_days("line", "[0.2, 0.6]", "");
    charts.drag(on(&charts, 1, 100.));
    charts.down(on(&charts, 1, 96.));
    assert_eq!(range(&charts, 1), [0.2, 0.6]);
    assert_eq!(charts.calls(), [""; 0]);
    charts.drag(on(&charts, 1, 116.));
    let moved = range(&charts, 1);
    assert!(near(moved[0], 0.3) && near(moved[1], 0.7), "{moved:?}");
    assert_eq!(charts.calls().len(), 1);
    charts.up(on(&charts, 1, 116.));
    charts.drag(on(&charts, 1, 156.));
    assert_eq!(ranges(&charts), [moved; 2]);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn new_data_and_another_type_end_a_drag() {
    let changes: [(fn(&mut Charts), bool); 4] = [
        (|_| (), false),
        (|charts| charts.set(FLAG, Input::Bool(true)), false),
        (
            |charts| rows(charts, ["a", "b"], [&[4., 5., 6.], &[3., 2., 1.]]),
            true,
        ),
        (|charts| charts.set(KIND, Input::Text("bars")), true),
    ];
    let more = r#", range: [0.2, 0.6], title: flag ? "Views" : """#;
    for (index, (change, ended)) in changes.into_iter().enumerate() {
        let mut charts = card("line", "", more, "");
        let stands = |charts: &Charts, wanted: [f64; 2]| {
            let got = range(charts, 1);
            let same = got.iter().zip(wanted).all(|(a, b)| near(*a, b));
            assert!(same, "{index} {got:?} {wanted:?}");
        };
        charts.down(on(&charts, 1, 96.));
        charts.drag(on(&charts, 1, 116.));
        stands(&charts, [0.3, 0.7]);
        change(&mut charts);
        charts.drag(on(&charts, 1, 136.));
        stands(&charts, if ended { [0.2, 0.6] } else { [0.4, 0.8] });
        charts.down(on(&charts, 1, 116.));
        charts.drag(on(&charts, 1, 136.));
        stands(&charts, if ended { [0.3, 0.7] } else { [0.5, 0.9] });
    }
}

#[test]
fn a_double_click_shows_everything_and_begins_no_drag() {
    let mut charts = two_days("line", "[0.2, 0.6]", "");
    let point = on(&charts, 1, 96.);
    charts.touch(Touch::ClickPress { point, clicks: 2 });
    assert_eq!(ranges(&charts), [[0., 1.]; 2]);
    charts.drag(on(&charts, 1, 116.));
    assert_eq!(ranges(&charts), [[0., 1.]; 2]);
}

fn scale(charts: &Charts) -> f64 {
    charts.part(0, |source, _, _| source.axes().unwrap().0.upper)
}

fn first_days(given: &str) -> Charts {
    let mut charts = ten_days("line", given, ", range: given", ", range: given");
    charts.settle();
    charts
}

#[test]
fn a_press_on_the_strip_shows_its_range_at_once_and_the_scale_follows() {
    let presses: [fn(&mut Charts); 4] = [
        |charts| charts.down(on(charts, 1, 196.)),
        |charts| {
            let point = on(charts, 1, 60.);
            charts.touch(Touch::ClickPress { point, clicks: 2 });
        },
        |charts| assert!(charts.act(Role::Slider, 1)),
        |charts| assert!(charts.act(Role::Slider, 2)),
    ];
    for (index, press) in presses.into_iter().enumerate() {
        let mut charts = first_days("[0, 0.4]");
        let start = scale(&charts);
        press(&mut charts);
        assert_ne!(range(&charts, 0), [0., 0.4], "{index}");
        assert_eq!(shown(&charts), range(&charts, 0), "{index}");
        assert_eq!(scale(&charts), start, "{index}");
        charts.wait(0.02);
        charts.wait(0.02);
        let next = scale(&charts);
        charts.settle();
        let end = scale(&charts);
        assert!(start < next && next < end, "{index} {start} {next} {end}");
    }
}

#[test]
fn a_drag_of_the_strip_moves_the_range_and_the_scale_at_once() {
    let mut charts = first_days("[0, 0.4]");
    let start = scale(&charts);
    charts.down(on(&charts, 1, 60.));
    charts.drag(on(&charts, 1, 160.));
    assert_eq!(shown(&charts), range(&charts, 0));
    let end = scale(&charts);
    assert!(end > start);
    assert!(!moves(&charts));
    charts.settle();
    assert_eq!(scale(&charts), end);
}

#[test]
fn a_spoken_step_names_the_day_that_lies_under_a_resting_pointer() {
    let mut charts = first_days("[0, 1]");
    let point = on(&charts, 0, 56.);
    charts.hover(point.x, point.y);
    let named = |charts: &Charts| {
        charts.part(0, |source, _, frame| {
            let chart = source.stroke_chart(frame, 1., false).unwrap()?;
            Some(chart.overlay?.tooltip?.tooltip.rows[0].value.clone())
        })
    };
    assert_eq!(named(&charts).unwrap(), "30");
    assert!(charts.act(Role::Slider, 0));
    assert_eq!(named(&charts).unwrap(), "40");
    charts.settle();
    assert_eq!(named(&charts).unwrap(), "40");
    assert!(charts.act(Role::Slider, 2));
    assert_eq!(named(&charts).unwrap(), "30");
}

#[test]
fn a_click_beside_the_window_brings_it_there() {
    let mut charts = two_days("line", "[0.2, 0.4]", "");
    charts.down(on(&charts, 1, 176.));
    let moved = range(&charts, 1);
    assert!(near(moved[0], 0.7) && near(moved[1], 0.9), "{moved:?}");
    assert_eq!(range(&charts, 0), moved);
    assert_eq!(charts.calls().len(), 1);
}

#[test]
fn a_drag_in_a_pie_stays_on_its_days() {
    let mut charts = two_days("percent", "null", "");
    charts.click(on(&charts, 0, 16.));
    charts.down(on(&charts, 1, 116.));
    assert_eq!(pies(&charts), [Some((2, [0., 0.5])); 2]);
    charts.drag(on(&charts, 1, 196.));
    charts.up(on(&charts, 1, 196.));
    assert_eq!(pies(&charts), [Some((2, [0.5, 1.])); 2]);
    pull(&mut charts, 196., 96.);
    assert_eq!(pies(&charts), [Some((2, [0., 0.5])); 2]);
    charts.down(on(&charts, 1, 146.));
    assert_eq!(pies(&charts), [Some((2, [0.5, 1.])); 2]);
    assert_eq!(charts.calls(), [""; 0]);
}

#[test]
fn page_ranges_use_record_aliases_and_normalize_the_bounds() {
    for (given, expected) in [
        (
            r#"["start": 0.375, "end": 0.875, "min": 0.125, "max": 0.625, "lower": 0.25, "upper": 0.75]"#,
            [0.25, 0.75],
        ),
        (
            r#"["start": 0.375, "end": 0.875, "min": 0.625, "max": 0.125]"#,
            [0.125, 0.625],
        ),
        (r#"["start": 0.875, "end": 0.9375]"#, [0.75, 1.]),
        ("[0.5]", [0., 1.]),
        (
            r#"["lower": "invalid", "min": 0.25, "upper": 0.75]"#,
            [0., 0.75],
        ),
    ] {
        let charts = two_days("line", given, ", minRange: 0.25");
        assert_eq!(ranges(&charts), [expected; 2], "{given}");
    }
}

#[test]
fn a_handle_stops_at_the_smallest_range() {
    let mut charts = two_days("line", "[0.2, 0.8]", ", minRange: 0.5");
    charts.down(on(&charts, 1, 176.));
    assert_eq!(range(&charts, 1), [0.2, 0.8]);
    assert_eq!(charts.calls(), [""; 0]);
    charts.drag(on(&charts, 1, 36.));
    let [lower, upper] = range(&charts, 1);
    assert_eq!(lower, 0.2);
    assert!(near(upper, 0.7), "{upper}");
}

#[test]
fn a_pie_keeps_the_range_of_the_strip_for_its_end() {
    let mut charts = two_days("percent", "null", "");
    let second_day = |charts: &mut Charts| {
        charts.click(on(charts, 0, 116.));
        charts.click(on(charts, 1, 200.));
        assert_eq!(pies(charts), [Some((2, [0.5, 1.])); 2]);
    };
    pull(&mut charts, 216., 96.);
    pull(&mut charts, 16., 36.);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
    second_day(&mut charts);
    charts.set(GIVEN, Input::Null);
    assert_eq!(pies(&charts), [Some((2, [0.5, 1.])); 2]);
    give(&mut charts, [0.2, 0.8]);
    assert_eq!(pies(&charts), [Some((2, [0.5, 1.])); 2]);
    close(&mut charts);
    assert_eq!(pies(&charts), [None; 2]);
    assert_eq!(ranges(&charts), [[0.2, 0.8]; 2]);
    pull(&mut charts, 56., 36.);
    pull(&mut charts, 176., 96.);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
    second_day(&mut charts);
    close(&mut charts);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
}

#[test]
fn a_range_of_the_page_moves_the_strip_once_for_each_new_value() {
    let mut charts = two_days("line", "null", "");
    give(&mut charts, [0.2, 0.8]);
    assert_eq!(ranges(&charts), [[0.2, 0.8]; 2]);
    pull(&mut charts, 56., 36.);
    pull(&mut charts, 176., 96.);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
    give(&mut charts, [0.2, 0.8]);
    assert_eq!(ranges(&charts), [[0.1, 0.4]; 2]);
    give(&mut charts, [0.3, 0.7]);
    assert_eq!(ranges(&charts), [[0.3, 0.7]; 2]);
    pull(&mut charts, 76., 36.);
    let more = [0.3, 0.7, 1.].map(Input::Double);
    charts.set(GIVEN, Input::List(&more));
    assert_eq!(ranges(&charts), [[0.1, 0.7]; 2]);
    charts.set(GIVEN, Input::Null);
    assert_eq!(ranges(&charts), [[0., 1.]; 2]);
}

#[test]
fn spoken_steps_move_the_range_and_the_day() {
    let mut charts = two_days("percent", "[0.2, 0.8]", ", minRange: 0.5");
    assert_eq!(charts.offered(Role::Slider).len(), 3);
    assert!(!charts.act(Role::Slider, 3));
    assert_eq!(range(&charts, 1), [0.2, 0.8]);
    assert!(charts.act(Role::Slider, 0));
    assert_eq!(ranges(&charts), [[0.25, 0.75]; 2]);
    assert!(charts.act(Role::Slider, 2));
    assert_eq!(ranges(&charts), [[0., 1.]; 2]);
    charts.click(on(&charts, 0, 16.));
    assert_eq!(pies(&charts), [Some((2, [0., 0.5])); 2]);
    assert!(charts.act(Role::Slider, 1));
    assert_eq!(pies(&charts), [Some((2, [0.5, 1.])); 2]);
}

#[test]
fn a_pie_draws_its_days_in_the_strip_and_its_end_all_of_them() {
    let drawn = |charts: &Charts| {
        charts.part(1, |source, _, _| {
            let drawing = source
                .stroke_preview(frame(16., 1., 200., 40.), 2., false)
                .unwrap()
                .unwrap();
            let lines = drawing.strokes.iter().chain(&drawing.bands);
            let lines = lines.map(|(series, points)| (*series, points.len()));
            let bars = drawing
                .bars
                .iter()
                .map(|(series, bars)| (*series, bars.len()));
            (lines.collect::<Vec<_>>(), bars.collect::<Vec<_>>())
        })
    };
    let mut charts = ten_days("line", "null", "", "");
    assert_eq!(drawn(&charts), (vec![(0, 10), (1, 10)], vec![]));
    hide(&mut charts, 2, 1);
    assert_eq!(drawn(&charts), (vec![(0, 10)], vec![]));
    let mut charts = ten_days("percent", "null", ", zoomToPie: true", "");
    let whole = drawn(&charts);
    assert_eq!(whole, (vec![(0, 20), (1, 20)], vec![]));
    charts.click(on(&charts, 0, 116.));
    assert_eq!(drawn(&charts), (vec![], vec![(0, 7), (1, 7)]));
    close(&mut charts);
    assert_eq!(drawn(&charts), whole);
}

#[test]
fn the_days_of_a_pie_are_neither_resized_nor_left() {
    let lines = r#"[["id": "a", "name": "a", "values": [1, 2, 3, 4]], ["id": "b", "name": "b", "values": [4, 3, 2, 1]]]"#;
    let mut charts = page(
        132.,
        ["[1, 2, 3, 4]", lines, "[0.25, 0.5]"],
        "percent",
        [", zoomToPie: true", ", paged: true, range: given", ""],
    );
    let press = |charts: &mut Charts, x: f64, clicks: u32| {
        let point = on(charts, 1, x);
        charts.touch(Touch::ClickPress { point, clicks });
    };
    let shift = |charts: &mut Charts, x: f64| {
        let point = on(charts, 1, x);
        charts.touch(Touch::MovePress {
            point,
            threshold: 0.,
        });
    };
    press(&mut charts, 42., 2);
    assert_eq!(range(&charts, 1), [0.25, 0.5]);
    charts.up(on(&charts, 1, 42.));
    let day = |lower: f64| [Some((4, [lower, lower + 0.25])); 2];
    charts.click(on(&charts, 0, 49.));
    assert_eq!(pies(&charts), day(0.25));
    press(&mut charts, 41., 2);
    assert_eq!(pies(&charts), day(0.25));
    shift(&mut charts, 42.);
    assert_eq!(pies(&charts), day(0.25));
    shift(&mut charts, 66.);
    assert_eq!(pies(&charts), day(0.5));
    shift(&mut charts, 42.);
    assert_eq!(pies(&charts), day(0.25));
    charts.up(on(&charts, 1, 42.));
    charts.click(on(&charts, 1, 110.));
    assert_eq!(pies(&charts), day(0.75));
    assert!(!charts.act(Role::Slider, 1));
    assert_eq!(pies(&charts), day(0.75));
    pull(&mut charts, 100., 50.);
    assert_eq!(pies(&charts), day(0.25));
    assert!(charts.act(Role::Slider, 0));
    assert_eq!(pies(&charts), day(0.));
}

#[test]
fn a_range_of_the_page_moves_only_after_the_first_picture() {
    let mut charts = ten_days("line", "[0.1, 0.4]", ", range: given", ", range: given");
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 0)], [[0.1, 0.4]; 2]);
    assert!(!moves(&charts));
    give(&mut charts, [0.1, 0.4]);
    charts.wait(0.);
    assert!(!moves(&charts));
    let same = [("min", Input::Double(0.1)), ("max", Input::Double(0.4))];
    charts.set(GIVEN, Input::Record(&same));
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 0)], [[0.1, 0.4]; 2]);
    assert!(!moves(&charts));
    charts.surface.reduces_motion = true;
    give(&mut charts, [0.5, 0.9]);
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 0)], [[0.5, 0.9]; 2]);
    charts.surface.reduces_motion = false;
    give(&mut charts, [0., 0.4]);
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 0)], [[0.5, 0.9], [0., 0.4]]);
    assert!(moves(&charts));
}

#[test]
fn a_drag_stops_the_motion_and_stays_until_the_page_has_another_range() {
    let mut charts = ten_days("line", "[0, 0.5]", ", range: given", ", range: given");
    charts.wait(1.);
    give(&mut charts, [0.5, 1.]);
    charts.wait(0.);
    charts.wait(0.02);
    let moving = shown(&charts);
    assert!(
        moving[0] > 0. && moving[0] < 0.5 && moves(&charts),
        "{moving:?}"
    );
    charts.down(on(&charts, 1, 116.));
    charts.drag(on(&charts, 1, 56.));
    charts.wait(0.);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0.2, 1.]; 2]);
    assert!(!moves(&charts));
    charts.up(on(&charts, 1, 56.));
    pull(&mut charts, 216., 96.);
    assert_eq!(ranges(&charts), [[0.2, 0.4]; 2]);
    give(&mut charts, [0.5, 1.]);
    assert_eq!(ranges(&charts), [[0.2, 0.4]; 2]);
    give(&mut charts, [0., 1.]);
    assert_eq!(ranges(&charts), [[0., 1.]; 2]);
}

#[test]
fn picked_series_stay_until_the_series_are_others() {
    let mut charts = ten_days("line", "null", ", visible: given", ", visible: given");
    let values = |top: f64, part: f64| (1..=10).map(move |day| f64::from(day) * top / (10. * part));
    let next = |charts: &mut Charts, ids: [&str; 2]| {
        let [a, b] = [1., 2.].map(|part| values(50., part).collect::<Vec<_>>());
        rows(charts, ids, [&a, &b]);
    };
    hide(&mut charts, 2, 0);
    assert_eq!(masks(&charts), [[false, true]; 2]);
    next(&mut charts, ["a", "b"]);
    assert_eq!(masks(&charts), [[false, true]; 2]);
    charts.set(GIVEN, Input::List(&[Input::Text("a")]));
    assert_eq!(masks(&charts), [[true, false]; 2]);
    charts.set(GIVEN, Input::Null);
    assert_eq!(masks(&charts), [[false, true]; 2]);
    for ids in [["a", "c"], ["a", "b"]] {
        next(&mut charts, ids);
        assert_eq!(masks(&charts), [[true, true]; 2]);
    }
}

#[test]
fn options_and_a_range_keep_the_pie_and_a_new_type_closes_it() {
    let mut charts = ten_days(
        "percent",
        "[0.2, 0.8]",
        ", zoomToPie: !flag, range: given",
        ", range: given",
    );
    charts.click(on(&charts, 0, 116.));
    let day = pies(&charts);
    assert_eq!(day[0].map(|day| day.0), Some(7));
    give(&mut charts, [0.3, 0.6]);
    assert_eq!(pies(&charts), day);
    charts.set(FLAG, Input::Bool(true));
    assert_eq!(pies(&charts), day);
    charts.set(KIND, Input::Text("line"));
    charts.wait(0.);
    assert_eq!(pies(&charts), [None; 2]);
    assert_eq!([shown(&charts), range(&charts, 1)], [[0.3, 0.6]; 2]);
}

#[test]
fn a_hidden_and_restored_preview_does_not_continue_the_old_drag() {
    let mut charts = card("line", "", r#", range: [0.2, 0.6]).hidden(flag).onChange { emit("range", newValue) }.padding(0"#, "");
    charts.down(on(&charts, 1, 96.));
    assert_eq!(range(&charts, 1), [0.2, 0.6]);
    charts.set(FLAG, Input::Bool(true));
    charts.set(FLAG, Input::Bool(false));
    charts.drag(on(&charts, 1, 116.));
    charts.up(on(&charts, 1, 116.));
    assert_eq!(range(&charts, 1), [0.2, 0.6]);
    assert!(charts.calls().is_empty());
    pull(&mut charts, 96., 116.);
    let moved = range(&charts, 1);
    assert!(near(moved[0], 0.3) && near(moved[1], 0.7), "{moved:?}");
}
