use super::*;

const LINES: &str = r#"[["id": "a", "name": "Joined", "values": [30, 15, 5]], ["id": "b", "name": "Left", "values": [10, 0, 5]]]"#;

struct Shown {
    line: Option<Frame>,
    dots: Vec<(usize, Frame)>,
    rows: Vec<String>,
    title: String,
    anchor: f64,
}

fn shown(charts: &Charts) -> Option<Shown> {
    charts.part(0, |source, _, frame| {
        let overlay = source.stroke_chart(frame, 2., false).unwrap()?.overlay?;
        let tooltip = overlay.tooltip.unwrap();
        Some(Shown {
            line: overlay.crosshair,
            dots: overlay
                .bullets
                .into_iter()
                .map(|dot| (dot.series, dot.frame))
                .collect(),
            rows: tooltip
                .tooltip
                .rows
                .into_iter()
                .map(|row| row.label + " " + &row.value)
                .collect(),
            title: tooltip.title,
            anchor: tooltip.anchor_x,
        })
    })
}

fn chart(kind: &str, more: &str) -> Charts {
    Charts::open(
        232.,
        175.,
        &format!(
            r#"state series = {LINES}
state x = [1, 2, 3]
state range = [0, 1]
state visible = ["a", "b"]
state kind = "{kind}"
state loading = false
Chart(type: kind, series: series, x: x, range: range, visible: visible, loading: loading, xFormat: "day"{more})
    .onZoom {{ emit("zoom", x, index) }}.onZoomOut {{ emit("out") }}.frame(width: 232, height: 175)"#
        ),
    )
}

#[test]
fn a_line_shows_its_sample_with_a_line_dots_and_a_tooltip() {
    let mut charts = chart("line", "");
    charts.hover(116., 90.);
    let both = shown(&charts).unwrap();
    let scale = charts.part(0, |source, _, _| source.axes().unwrap().0);
    assert_eq!((scale.lower, scale.upper), (0., 50.));
    assert_eq!(both.line, Some(frame(100., 0., 1., 100.)));
    assert_eq!(
        both.dots,
        [(0, frame(96., 66., 8., 8.)), (1, frame(96., 96., 8., 8.))]
    );
    assert_eq!(
        (both.rows, both.anchor),
        (vec!["Joined 15".into(), "Left 0".into()], 116.)
    );
    charts.set(3, Input::List(&[Input::Text("b")]));
    let one = shown(&charts).unwrap();
    assert_eq!(
        (one.dots[0].0, one.dots.len(), one.rows),
        (1, 1, vec!["Left 0".into()])
    );
}

#[test]
fn bars_and_slices_show_only_a_tooltip() {
    let mut bars = chart("bars", "");
    bars.hover(200., 130.);
    let last = shown(&bars).unwrap();
    assert_eq!((last.line, last.dots, last.anchor), (None, vec![], 216.));
    assert_eq!(last.rows, ["Joined 5", "Left 5"]);
    let mut pie = chart("pie", "");
    pie.hover(100., 110.);
    let slice = shown(&pie).unwrap();
    assert_eq!((slice.line, slice.dots, slice.anchor), (None, vec![], 50.));
    assert_eq!(
        (slice.rows, slice.title),
        (vec!["Joined 50".into()], "".into())
    );
    pie.hover(150., 100.);
    assert_eq!(shown(&pie).unwrap().rows, ["Left 15"]);
    pie.hover(20., 45.);
    assert!(shown(&pie).is_none());
}

#[test]
fn nothing_is_shown_beside_the_plot_or_without_samples() {
    let mut charts = chart("area", "");
    for (x, y) in [
        (116., 39.),
        (116., 141.),
        (7., 90.),
        (225., 90.),
        (400., 90.),
    ] {
        charts.hover(x, y);
        assert!(shown(&charts).is_none(), "{x} {y}");
    }
    charts.hover(224., 90.);
    assert_eq!(shown(&charts).unwrap().rows, ["Joined 5", "Left 5"]);
    charts.set(1, Input::List(&[]));
    charts.set(0, Input::List(&[]));
    assert!(shown(&charts).is_none());
}

#[test]
fn a_tooltip_turns_to_the_free_side_on_whole_pixels() {
    let mut charts = chart("line", ", style: .classic");
    charts.hover(16., 139.);
    charts.part(0, |source, _, frame| {
        let mut tooltip = source
            .stroke_chart(frame, 2., false)
            .unwrap()
            .unwrap()
            .overlay
            .unwrap()
            .tooltip
            .unwrap();
        for (anchor, scale, x) in [
            (50.4, 2., 58.),
            (50.4, 1., 58.),
            (50.75, 2., 58.5),
            (50.75, 1., 58.),
            (150., 2., 52.),
        ] {
            tooltip.anchor_x = anchor;
            let plan = tooltip.plan(332., scale, |_, _| 6.);
            assert_eq!((plan.x, plan.width), (x, 90.), "{anchor} {scale}");
        }
    });
    let drawn = charts.drawn(0, |list| list.shadows[0].shape.frame);
    let (width, height) = charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 2., false).unwrap().unwrap();
        let tooltip = chart.overlay.unwrap().tooltip.unwrap();
        let plan = tooltip.plan(232., 2., |label, _| super::width(label));
        (plan.width, plan.height)
    });
    assert_eq!(drawn, frame(24., 45., width, height));
}

#[test]
fn a_chart_edge_keeps_the_nearest_sample_on_the_plot() {
    for (low, high, pointer, edge, value) in [
        (0.1, 1., 16., 0., "Joined 30"),
        (0., 0.9, 216., 200., "Joined 5"),
    ] {
        let mut charts = chart("line", "");
        charts.set(2, Input::List(&[Input::Double(low), Input::Double(high)]));
        charts.settle();
        charts.hover(pointer, 90.);
        let hit = shown(&charts).unwrap();
        assert_eq!(hit.rows[0], value);
        assert_eq!(hit.line.unwrap().x, edge);
        assert_eq!(hit.anchor, 16. + edge);
        assert_eq!(hit.dots.len(), 2);
        assert!(hit.dots.iter().all(|(_, dot)| dot.x + 4. == edge));
    }
}

#[test]
fn a_chart_edge_leaves_room_for_the_zoom_button_beside_the_day() {
    for pane in [240., 320., 520.] {
        let mut charts = Charts::open(
            pane,
            250.,
            &format!("Chart(type: .percent, x: [0, 10, 20], series: {LINES}, zoomToPie: true)"),
        );
        charts.click(at(16., 120.));
        let words = written(&charts, 0);
        let button = words.iter().find(|word| word.text == "‹ Zoom Out").unwrap();
        let day = words.iter().find(|word| word.text.starts_with("Thursday")).unwrap();
        assert!(day.x >= button.x + width(&button.text) + 10., "{}", day.x);
        assert!(day.x + width(&day.text) <= pane);
        if pane == 240. {
            assert!(day.text.ends_with('…'));
        } else {
            assert_eq!(day.text, "Thursday, 1 January 1970");
        }
        if pane == 520. {
            assert_eq!(day.x, 163.5);
        }
    }
}

#[test]
fn a_chart_edge_keeps_twelve_languages_above_the_picker() {
    let series = (0..12)
        .map(|i| format!(r#"["id": "{i}", "name": "Language {i}", "values": [1, 2, 3]]"#))
        .collect::<Vec<_>>()
        .join(", ");
    let mut charts = Charts::open(
        360.,
        292.,
        &format!(
            r#"state lines = [{series}]
VStack(spacing: 0) {{
    Chart(type: .percent, x: [0, 1, 2], series: lines, zoomToPie: true).frame(height: 250)
    ChartPreview(type: .percent, x: [0, 1, 2], series: lines).frame(height: 42)
}}"#
        ),
    );
    charts.hover(30., 100.);
    assert_eq!(shown(&charts).unwrap().rows.len(), 12);
    let tip = charts.drawn(0, |list| list.shadows[0].shape.frame);
    let picker = charts.part(1, |_, _, frame| frame);
    assert!(tip.y >= 0. && tip.y + tip.height <= picker.y, "{tip:?} {picker:?}");
    let words = written(&charts, 0);
    let rows: Vec<_> = words.iter().filter(|w| w.text.starts_with("Language ")).collect();
    assert_eq!(rows.len(), 12);
    assert!(rows.windows(2).all(|pair| pair[1].y >= pair[0].y + 14.));
    assert!(rows[11].y + 14. <= tip.y + tip.height);
}

#[test]
fn a_shorter_range_moves_the_line_and_the_scale() {
    let mut charts = chart("line", "");
    let half = [Input::Double(0.), Input::Double(0.5)];
    charts.set(3, Input::List(&[Input::Text("a")]));
    charts.settle();
    charts.hover(117., 90.);
    let whole = shown(&charts).unwrap();
    assert_eq!(whole.line, Some(frame(100., 0., 1., 100.)));
    assert_eq!((whole.dots.len(), whole.dots[0].0), (1, 0));
    assert_eq!(whole.rows, ["Joined 15"]);
    charts.set(2, Input::List(&half));
    charts.settle();
    let kept = shown(&charts).unwrap();
    let scale = charts.part(0, |source, _, _| source.axes().unwrap().0);
    assert_eq!((scale.lower, scale.upper), (10., 30.));
    assert_eq!((kept.line.unwrap().x, kept.rows), (200., whole.rows));
    assert_eq!(kept.dots, [(0, frame(196., 71., 8., 8.))]);

    let mut charts = chart("line", "");
    charts.set(2, Input::List(&half));
    charts.settle();
    charts.hover(216., 90.);
    let last = shown(&charts).unwrap();
    assert_eq!((last.line.unwrap().x, last.anchor), (200., 216.));
    assert_eq!((last.dots[0].1.y + 4., last.dots[1].1.y + 4.), (70., 100.));
    charts.hover(24., 139.);
    assert_eq!(shown(&charts).unwrap().rows, ["Joined 30", "Left 10"]);
}

#[test]
fn a_pointer_eight_points_beside_the_plot_still_finds_the_last_shown_sample() {
    let mut charts = Charts::open(
        132.,
        175.,
        r#"Chart(type: .line, x: [0, 10, 20], series: [["name": "A", "values": [1, 2, 3]]], range: [0, 0.5], zoomable: true)
    .onZoom { emit("zoom", x, index) }"#,
    );
    assert_eq!(plot(&charts, 0).plot, frame(16., 40., 100., 100.));
    for (x, row, zoom) in [
        (120., Some("A 2"), "zoom 10 1"),
        (123.5, Some("A 2"), "zoom 10 1"),
        (8., Some("A 1"), "zoom 0 0"),
        (7., None, ""),
        (125., None, ""),
    ] {
        charts.hover(x, 90.);
        let rows = shown(&charts).map(|shown| shown.rows.concat());
        assert_eq!(rows.as_deref(), row, "{x}");
        charts.click(at(x, 90.));
        assert_eq!(charts.calls().concat(), zoom, "{x}");
    }
}

fn evenly(kind: &str, count: usize, step: f64, more: &str) -> Charts {
    let x: Vec<_> = (0..count).map(|at| at as f64 * step).collect();
    let (a, b): (Vec<_>, Vec<_>) = (0..count).map(|at| (at, at * 10)).unzip();
    Charts::open(
        232.,
        175.,
        &format!(
            r#"Chart(type: "{kind}", x: {x:?}, series: [["name": "A", "values": {a:?}], ["name": "B", "values": {b:?}]]{more})
    .onZoom {{ emit("zoom", x, index) }}.onZoomOut {{ emit("out") }}"#
        ),
    )
}

#[test]
fn a_click_zooms_only_where_the_chart_allows_it() {
    let both = ", zoomable: true, zoomToPie: true";
    for (kind, index, more, wanted, opens) in [
        ("line", 4, ", zoomable: true", "zoom 400 4", false),
        ("line", 4, "", "", false),
        ("line", 4, ", zoomable: true, zoomed: true", "", false),
        ("percent", 5, ", zoomable: true", "zoom 500 5", false),
        ("stacked_area", 5, both, "zoom 500 5", false),
        ("percent", 5, both, "", true),
        ("pie", 1, ", zoomable: true", "", false),
    ] {
        let mut charts = evenly(kind, 10, 100., more);
        let x = 16. + 200. * f64::from(index) / 9.;
        charts.click(at(x, 160.));
        assert_eq!(charts.calls(), [""; 0], "{kind}{more}");
        charts.click(at(x, 139.));
        assert_eq!(charts.calls().concat(), wanted, "{kind}{more}");
        let zoomed = charts.part(0, |source, _, _| source.zoomed_to_pie());
        assert_eq!(zoomed, opens, "{kind}{more}");
    }
    let mut week = evenly("percent", 10, DAY, both);
    week.click(at(16. + 200. * 5. / 9., 139.));
    assert_eq!(plot(&week, 0).title, "Tuesday, 6 January 1970");
    let mut last = evenly("line", 5, 10., ", zoomable: true");
    last.click(at(216., 139.));
    assert_eq!(last.calls(), ["zoom 40 4"]);
}

#[test]
fn the_button_back_takes_clicks_six_points_around_it() {
    let mut charts = chart("line", ", zoomed: true");
    let button = charts.drawn(0, |list| {
        let mut quads = list.quads.iter();
        let button = quads.find(|quad| quad.shape.radii == [13.; 4]).unwrap();
        button.shape.frame
    });
    assert_eq!(button, frame(12., 7., 75., 26.));
    for (x, y, taken) in [
        (6., 1., true),
        (92.5, 38.5, true),
        (5.5, 20., false),
        (93., 20., false),
    ] {
        charts.click(at(x, y));
        let heard: &[&str] = if taken { &["out"] } else { &[] };
        assert_eq!(charts.calls(), heard, "{x} {y}");
    }
    let mut plain = chart("line", "");
    plain.click(at(24., 20.));
    assert_eq!(plain.calls(), [""; 0]);
}

#[test]
fn the_button_back_closes_the_pie_first() {
    for more in ["", ", zoomed: true"] {
        let mut charts = chart("percent", &format!(", zoomToPie: true{more}"));
        charts.click(at(116., 90.));
        assert!(charts.part(0, |source, _, _| source.shows_pie()), "{more}");
        charts.click(at(24., 20.));
        assert!(charts.part(0, |source, _, _| !source.shows_pie()), "{more}");
        assert_eq!(charts.calls(), [""; 0], "{more}");
        charts.click(at(24., 20.));
        assert_eq!(charts.calls().len(), usize::from(!more.is_empty()));
    }
}

#[test]
fn a_pointer_over_the_tooltip_keeps_its_sample_and_a_click_opens_it() {
    let mut charts = chart("line", ", zoomable: true");
    charts.hover(16., 139.);
    let tooltip = charts.drawn(0, |list| list.shadows[0].shape.frame);
    assert_eq!(shown(&charts).unwrap().rows, ["Joined 30", "Left 10"]);
    let inside = at(tooltip.x + tooltip.width - 1., tooltip.y + 1.);
    assert!(inside.x > 66.);
    charts.hover(inside.x, inside.y);
    assert_eq!(shown(&charts).unwrap().rows, ["Joined 30", "Left 10"]);
    charts.click(inside);
    assert_eq!(charts.calls(), ["zoom 1 0"]);
    let beside = at(inside.x, tooltip.y + tooltip.height + 1.);
    charts.hover(beside.x, beside.y);
    assert_eq!(shown(&charts).unwrap().rows, ["Joined 15", "Left 0"]);
    charts.click(beside);
    assert_eq!(charts.calls(), ["zoom 2 1"]);
}

#[test]
fn a_click_beside_the_tooltip_takes_the_sample_under_it() {
    let days = |kind: &str| {
        let mut charts = evenly(kind, 5, DAY, ", zoomable: true, zoomToPie: true");
        charts.hover(16., 139.);
        charts
    };
    let middle = at(116., 139.);
    let mut line = days("line");
    let tooltip = line.drawn(0, |list| list.shadows[0].shape.frame);
    assert!(middle.y > tooltip.y + tooltip.height);
    line.click(middle);
    assert_eq!(line.calls(), ["zoom 172800 2"]);
    let mut percent = days("percent");
    percent.hover(middle.x, middle.y);
    let tooltip = percent.drawn(0, |list| list.shadows[0].shape.frame);
    percent.click(at(tooltip.x + 2., tooltip.y + 2.));
    assert_eq!(percent.calls(), [""; 0]);
    assert!(percent.part(0, |source, _, _| source.shows_pie()));
    assert_eq!(plot(&percent, 0).title, "Saturday, 3 January 1970");
    let mut pie = days("pie");
    pie.click(at(116., 90.));
    assert_eq!(pie.calls(), [""; 0]);
}

#[test]
fn a_loading_failed_or_empty_chart_takes_no_click() {
    let some = "series: [[\"values\": [30, 15, 5]]], x: [1, 2, 3]";
    for (data, more, taken) in [
        (some, "", true),
        (some, ", error: \"error\"", false),
        (some, ", loading: true", false),
        ("series: [], x: []", "", false),
    ] {
        let source = format!(
            r#"Chart(type: .line, {data}, zoomed: true{more}).onZoomOut {{ emit("out") }}"#
        );
        let mut charts = Charts::open(232., 175., &source);
        charts.click(at(15., 15.));
        assert_eq!(charts.calls().len(), usize::from(taken), "{data}{more}");
    }
    let mut charts = chart("percent", ", zoomed: true, zoomToPie: true");
    charts.click(at(116., 90.));
    let shows_pie = |charts: &Charts| charts.part(0, |source, _, _| source.shows_pie());
    assert!(shows_pie(&charts));
    charts.set(5, Input::Bool(true));
    charts.click(at(15., 15.));
    assert_eq!(charts.calls(), [""; 0]);
    charts.set(5, Input::Bool(false));
    assert!(shows_pie(&charts));
    charts.click(at(15., 15.));
    assert_eq!((charts.calls(), shows_pie(&charts)), (vec![], false));
    charts.click(at(15., 15.));
    assert_eq!(charts.calls(), ["out"]);
}

#[test]
fn a_tooltip_has_an_ink_for_its_title_its_arrow_its_names_and_its_values() {
    for (style, title, name) in [
        ("glass", ("text", 1.), ("text", 0.75)),
        ("classic", ("secondary", 1.), ("secondary", 1.)),
    ] {
        let mut charts = chart("line", &format!(", zoomable: true, style: .{style}"));
        charts.hover(16., 139.);
        let token = |(name, alpha): (&str, f64)| {
            let ink = charts.part(0, |_, shown, _| shown.layout.theme.token(name));
            let [r, g, b, a] = [ink[0], ink[1], ink[2], ink[3] * alpha];
            let [r, g, b, a] = [r, g, b, a].map(|part| (part * 255.).round() as u32);
            r << 24 | g << 16 | b << 8 | a
        };
        let words = written(&charts, 0);
        let ink = |text: &str| {
            let mut words = words.iter().filter(|word| word.size == 12.);
            words.find(|word| word.text == text).unwrap().color
        };
        let heading = shown(&charts).unwrap().title;
        assert_eq!(ink(&heading), token(title), "{style}");
        assert_eq!(ink("›"), token(("secondary", 1.)), "{style}");
        assert_eq!([ink("Joined"), ink("Left")], [token(name); 2], "{style}");
        assert_eq!([ink("30"), ink("10")], [0x3497edff, 0xf34c44ff], "{style}");
    }
}

#[test]
fn bars_beside_the_pointer_are_half_transparent_and_lines_are_not() {
    let inks = |charts: &Charts| {
        charts.drawn(0, |list| {
            let paths: Vec<_> = list.paths.iter().map(|path| path.color).collect();
            let quads = list.quads.iter().map(|quad| quad.color);
            let bars = quads.filter(|ink| [0x3497ed, 0xf34c44].contains(&(ink >> 8)));
            (paths, bars.collect::<Vec<_>>())
        })
    };
    let (joined, left) = (0x3497edff, 0xf34c44ff);
    for (kind, still, picked) in [
        (
            "bars",
            (vec![], vec![joined, joined, joined, left, left]),
            (vec![0x3497ed80, 0xf34c4480], vec![joined, left]),
        ),
        (
            "line",
            (vec![joined, left], vec![]),
            (vec![joined, left], vec![]),
        ),
    ] {
        let mut charts = chart(kind, "");
        assert_eq!(inks(&charts), still, "{kind}");
        charts.hover(200., 130.);
        assert_eq!(shown(&charts).unwrap().rows, ["Joined 5", "Left 5"]);
        assert_eq!(inks(&charts), picked, "{kind}");
        charts.touch(Touch::Leave);
        assert_eq!(inks(&charts), still, "{kind}");
    }
}

#[test]
fn a_pointer_in_the_first_bucket_highlights_the_drawn_bar_after_repeated_times() {
    for kind in ["bars", "stacked_bars"] {
        let mut charts = Charts::open(
            232.,
            175.,
            &format!(
                r#"Chart(type: "{kind}", x: [10, 10, 20], series: [["name": "A", "values": [2, 6, 4]]])"#
            ),
        );
        let area = plot(&charts, 0).plot;
        let x = area.width * 0.15;
        charts.hover(area.x + x, area.y + area.height / 2.);
        assert_eq!(shown(&charts).unwrap().rows, ["A 2"], "{kind}");
        charts.part(0, |source, _, frame| {
            let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
            let first = chart.bars[0].1[0];
            assert_eq!(chart.highlights, [(0, vec![first])], "{kind}");
            assert!(
                first.x < x && x < first.x + first.width,
                "{kind}: cursor at {x} misses highlighted bar {first:?}"
            );
        });
    }
}

#[test]
fn clicking_the_tooltip_opens_the_day_it_names() {
    let mut charts = chart("line", ", zoomable: true");
    charts.hover(216., 139.);
    let tooltip = charts.drawn(0, |list| list.shadows[0].shape.frame);
    let point = at(tooltip.x + 4., tooltip.y + tooltip.height / 2.);
    assert!(point.x < 166., "{tooltip:?}");
    charts.hover(point.x, point.y);
    charts.click(point);
    assert_eq!(charts.calls(), ["zoom 3 2"]);
    charts.touch(Touch::Leave);
    charts.settle();
    assert!(shown(&charts).is_none());
    charts.click(point);
    assert_eq!(charts.calls(), ["zoom 2 1"]);
}
