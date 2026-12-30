use super::*;

type Samples = (Vec<f64>, Vec<(String, String, Vec<f64>)>);

fn samples(charts: &Charts) -> Samples {
    charts.part(0, |source, _, _| {
        let data = source.data(1 << 20).unwrap();
        let styles = (0..source.series.len()).filter_map(|at| source.series_style(at).unwrap());
        let styles: Vec<_> = styles.collect();
        assert_eq!(styles.len(), data.series().len());
        let named = styles
            .into_iter()
            .zip(data.series())
            .map(|(style, series)| {
                assert_eq!(style.name, series.name());
                (style.id, style.name, series.values().to_vec())
            });
        (data.x().to_vec(), named.collect())
    })
}

fn chart(x: &str, series: &str) -> Charts {
    Charts::open(
        400.,
        250.,
        &format!(
            "state x = {x}\nstate series = {series}\nChart(type: .line, x: x, series: series)"
        ),
    )
}

fn named(id: &str, name: &str, values: &[f64]) -> (String, String, Vec<f64>) {
    (id.into(), name.into(), values.to_vec())
}

#[test]
fn samples_follow_the_order_of_the_axis() {
    let charts = chart("[3, 1, 2]", r#"[["values": [30, 10, 20]]]"#);
    assert_eq!(
        samples(&charts),
        (vec![1., 2., 3.], vec![named("y0", "y0", &[10., 20., 30.])])
    );
    let charts = chart(
        "[4, 2, 2, 3]",
        r#"[
    ["id": "long", "values": [40, 21, 22, 30, 999]],
    ["title": "Short", "values": ["4.5", true]],
    null,
    ["name": "Absent"]
]"#,
    );
    let series = vec![
        named("long", "long", &[21., 22., 30., 40.]),
        named("y1", "Short", &[1., 0., 0., 4.5]),
        named("y3", "Absent", &[0.; 4]),
    ];
    assert_eq!(samples(&charts), (vec![2., 2., 3., 4.], series));
}

#[test]
fn a_chart_without_an_axis_counts_its_samples() {
    let charts = chart(
        "[]",
        r##"[["values": [1, 2, 1000000000000, -3]], ["color": "#ABCDEF", "values": [2]]]"##,
    );
    let series = vec![
        named("y0", "y0", &[1., 2., 1e12, -3.]),
        named("y1", "y1", &[2., 0., 0., 0.]),
    ];
    assert_eq!(samples(&charts), (vec![0., 1., 2., 3.], series));
    let colors = charts.part(0, |source, _, frame| {
        source
            .stroke_chart(frame, 1., false)
            .unwrap()
            .unwrap()
            .colors
    });
    assert_eq!(colors, ["", "#ABCDEF"]);
    assert_eq!(samples(&chart("[]", "[]")), (vec![], vec![]));
}

#[test]
fn an_edited_value_a_new_name_and_no_data_are_seen_at_once() {
    let mut charts = chart("[0, 1]", r#"[["title": "Original", "values": [2, 4]]]"#);
    let first = samples(&charts);
    let values = [Input::Int(2), Input::Int(8)];
    let edited = [
        ("title", Input::Text("Edited")),
        ("values", Input::List(&values)),
    ];
    charts.set(1, Input::List(&[Input::Record(&edited)]));
    assert_eq!(first.1, [named("y0", "Original", &[2., 4.])]);
    assert_eq!(samples(&charts).1, [named("y0", "Edited", &[2., 8.])]);
    charts.set(0, Input::Null);
    charts.set(1, Input::Null);
    assert_eq!(samples(&charts), (vec![], vec![]));
}

fn follows(steps: &[(Option<&[i64]>, Vec<Option<&[i64]>>)]) {
    let mut charts = chart("[]", "[]");
    for (step, (axis, rows)) in steps.iter().enumerate() {
        let ints = |values: &[i64]| values.iter().copied().map(Input::Int).collect::<Vec<_>>();
        let x = axis.map(ints);
        let values: Vec<_> = rows.iter().map(|row| row.map(ints)).collect();
        let fields: Vec<_> = values
            .iter()
            .map(|row| row.as_ref().map(|row| [("values", Input::List(row))]))
            .collect();
        let series: Vec<_> = fields
            .iter()
            .map(|row| row.as_ref().map_or(Input::Null, |row| Input::Record(row)))
            .collect();
        let events = [
            Event::Set(
                SlotId(0),
                x.as_ref().map_or(Input::Null, |x| Input::List(x)),
            ),
            Event::Set(SlotId(1), Input::List(&series)),
        ];
        charts
            .page
            .step(&events, &[], charts.surface, &mut Room)
            .unwrap();
        let count = axis.map_or_else(
            || {
                rows.iter()
                    .flatten()
                    .map(|row| row.len())
                    .max()
                    .unwrap_or(0)
            },
            <[i64]>::len,
        );
        let mut order: Vec<_> = (0..count).collect();
        if let Some(axis) = axis {
            order.sort_by_key(|&at| axis[at]);
        }
        let kept = rows
            .iter()
            .take(256)
            .enumerate()
            .filter_map(|(at, row)| Some((at, (*row)?)));
        let wanted: Vec<_> = kept
            .map(|(at, row)| {
                let values = order
                    .iter()
                    .map(|&at| row.get(at).map_or(0., |&value| value as f64))
                    .collect();
                (format!("y{at}"), format!("y{at}"), values)
            })
            .collect();
        let axis = order
            .iter()
            .map(|&at| axis.map_or(at, |axis| axis[at] as usize) as f64)
            .collect::<Vec<_>>();
        assert!(samples(&charts) == (axis, wanted), "step {step}");
    }
}

#[test]
fn edited_moved_and_dropped_series_keep_their_samples() {
    let up: Vec<i64> = (0..320).collect();
    let down: Vec<i64> = up.iter().rev().copied().collect();
    let (fixed, ones) = (&up[..300], vec![1; 330]);
    follows(&[
        (Some(&down), vec![Some(fixed), Some(&[3, 5])]),
        (Some(&down), vec![Some(fixed), Some(&[7, 9])]),
        (Some(&up), vec![Some(fixed), Some(&[7, 9])]),
        (None, vec![Some(fixed), Some(&[7, 9])]),
        (None, vec![Some(fixed), Some(&ones)]),
        (None, vec![Some(fixed), Some(&[7, 9])]),
    ]);
    let (a, b): (&[i64], &[i64]) = (&[1, 2], &[3, 4]);
    let orders = [
        vec![None, Some(a), Some(b)],
        vec![Some(b), Some(a)],
        vec![Some(a), Some(b)],
        vec![None, Some(b)],
        vec![Some(a), Some(b)],
        vec![Some(a)],
        vec![Some(b), Some(a)],
    ];
    follows(&orders.map(|rows| (Some(&[0, 1, 2][..]), rows)));
}

#[test]
fn a_chart_has_at_most_256_series_in_any_order() {
    let numbers: Vec<[i64; 1]> = (0..258).map(|n| [n]).collect();
    let mut rows: Vec<Option<&[i64]>> = numbers.iter().map(|n| Some(&n[..])).collect();
    let mut steps = vec![rows.clone()];
    rows.insert(254, None);
    steps.push(rows.clone());
    rows.remove(0);
    steps.push(rows.clone());
    rows.swap(255, 256);
    steps.push(rows);
    follows(
        &steps
            .into_iter()
            .map(|rows| (Some(&[0, 1][..]), rows))
            .collect::<Vec<_>>(),
    );
}

#[test]
fn a_long_chart_follows_a_change_of_every_value() {
    let rows = |factor: i64| (0..100).map(|at| at * factor).collect::<Vec<i64>>();
    let axis = rows(1);
    let (double, triple) = (rows(2), rows(3));
    follows(&[
        (Some(&axis), vec![Some(&double)]),
        (Some(&axis), vec![Some(&double)]),
        (Some(&axis), vec![Some(&triple)]),
    ]);
}

#[test]
fn a_saved_page_has_its_parts_and_hears_every_choice() {
    let source = r##"state range = [0.2, 0.8]
state visible = ["y0", "y1"]
state zoomedX = 0.0
state zoomedIdx = -1
state zoomOutCount = 0
state zoomed = false
state x = [1704067200, 1704153600, 1704240000]
state series = [
    ["id": "y0", "name": "Joined", "color": "#34C759", "values": [10, 20, 30]],
    ["id": "y1", "name": "Left", "color": "#FF3B30", "values": [2, 5, 1]]
]
VStack(spacing: 0) {
    Chart(type: .line, series: series, x: x, range: $range, visible: $visible, zoomable: true, zoomed: zoomed, style: .glass)
        .onZoom { zoomedX = x; zoomedIdx = index }
        .onZoomOut { zoomOutCount += 1 }
    ChartPreview(type: .line, series: series, x: x, range: $range, visible: $visible)
    ChartLegend(series: series, visible: $visible)
}"##;
    let mut charts = Charts::open(360., 600., source);
    let parts = |charts: &Charts| [0, 1, 2].map(|at| charts.part(at, |_, _, frame| frame));
    let first = parts(&charts);
    assert_eq!(first.map(|part| part.height), [250., 48., 30.]);
    assert!(charts.row(Role::Slider) < charts.row(Role::Group));
    assert_eq!(charts.chips(2).len(), 2);
    let top = first[0].y;
    let strip = |part: f64| at(16. + 328. * part, top + 274.);
    for (from, to) in [(0.2, 0.3), (0.8, 0.9)] {
        charts.down(strip(from));
        charts.drag(strip(to));
        charts.up(strip(to));
    }
    let range = charts.part(0, |source, _, _| source.target_range().unwrap());
    assert_eq!(
        charts.state(0),
        format!("[{}, {}]", range.lower, range.upper)
    );
    assert!((range.lower - 0.3).abs() < 1e-12 && (range.upper - 0.9).abs() < 1e-12);
    charts.click(at(150., top + 313.));
    assert_eq!(
        (charts.state(1), charts.visible(0)),
        ("[y0]".into(), vec![true, false])
    );
    charts.click(at(16. + 328. / 3., top + 100.));
    assert_eq!(
        (charts.state(2), charts.state(3)),
        ("1704153600".into(), "1".into())
    );
    charts.set(5, Input::Bool(true));
    charts.click(at(24., top + 20.));
    assert_eq!(charts.state(4), "1");
    assert_eq!(parts(&charts), first);
    let compiled = compiled(source);
    let guest = Page::open_owned(
        &compiled,
        Trust::Untrusted,
        &[],
        &[],
        charts.surface,
        &mut Room,
    );
    assert!(guest.is_ok());
}

fn title(kind: &str, x: &[f64], options: &str) -> String {
    let source = format!(r#"Chart(type: {kind}, x: {x:?}, series: [["values": [1, 2]]]{options})"#);
    Charts::open(400., 250., &source).part(0, |source, _, frame| {
        source
            .stroke_chart(frame, 1., false)
            .unwrap()
            .unwrap()
            .title
    })
}

const NOON: f64 = 1_704_196_800.;

#[test]
fn a_title_names_the_shown_days() {
    let midnight = NOON - DAY / 2.;
    assert_eq!(
        title(
            ".line",
            &[midnight - 1_800., midnight - 300.],
            ", xFormat: \"5min\""
        ),
        "Monday, 1 January 2024"
    );
    assert_eq!(
        title(
            ".line",
            &[midnight - 1_800., midnight + 300.],
            ", xFormat: \"5min\""
        ),
        "1 Jan 2024 - 2 Jan 2024"
    );
    assert_eq!(
        title(".bars", &[midnight - 300.], ", xFormat: \"hour\""),
        "Monday, 1 January 2024"
    );
    assert_eq!(
        title(".line", &[NOON - DAY, NOON], ""),
        "1 Jan 2024 - 2 Jan 2024"
    );
    assert_eq!(
        title(".line", &[NOON, NOON + 3_600.], ", xFormat: \"day\""),
        "Tuesday, 2 January 2024"
    );
    assert_eq!(
        title(".step", &[NOON, NOON + DAY], ", xFormat: \"day\""),
        ""
    );
    assert_eq!(
        title(
            ".step",
            &[NOON, NOON + DAY],
            ", xFormat: \"day\", dualAxis: true"
        ),
        "1 Jan 2024 - 3 Jan 2024"
    );
    assert_eq!(
        title(".bars", &[NOON, NOON + DAY * 3.], ", xFormat: \"day\""),
        "2 Jan 2024 - 5 Jan 2024"
    );
}

#[test]
fn dates_and_times_have_their_own_form_under_the_plot_and_in_the_tooltip() {
    let days = [NOON - DAY, NOON];
    for (format, zoomed, wanted) in [
        ("day", false, ["2 Jan", "2 Jan 2024"]),
        ("5min", true, ["12:00", "12:00"]),
        ("hour", true, ["12:00", "12:00"]),
    ] {
        let mut charts = Charts::open(
            400.,
            250.,
            &format!(
                r#"Chart(type: .line, x: {days:?}, series: [["values": [1, 2]]], xFormat: "{format}", zoomed: {zoomed})"#
            ),
        );
        charts.hover(384., 100.);
        let shown = charts.part(0, |source, _, frame| {
            let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
            let last = chart
                .horizontal
                .iter()
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap()
                .1
                .clone();
            [last, chart.overlay.unwrap().tooltip.unwrap().title]
        });
        assert_eq!(shown, wanted, "{format}");
    }
}
