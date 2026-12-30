use super::*;

const ONE: &str = r#"[["id": "a", "name": "A", "values": [1, 2, 3, 4, 5]]]"#;

#[derive(Debug)]
struct Marker {
    x: f64,
    line: [f64; 2],
    dots: Vec<[f64; 2]>,
}

fn chart(x: &str, series: &str, range: [f64; 2], more: &str) -> Charts {
    Charts::open(
        132.,
        135.,
        &format!(
            "state range = {range:?}
Chart(type: .step, x: {x}, series: {series}, range: range, zoomable: true{more})
    .onZoom {{ emit(\"zoom\", x, index) }}"
        ),
    )
}

fn marker(charts: &Charts) -> Option<Marker> {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap()?;
        assert_eq!(chart.plot, super::frame(16., 40., 100., 60.));
        let overlay = chart.overlay?;
        let line = overlay.crosshair.unwrap();
        let dots = overlay.bullets.iter().map(|dot| {
            [
                dot.frame.x + dot.frame.width / 2.,
                dot.frame.y + dot.frame.height / 2.,
            ]
        });
        Some(Marker {
            x: overlay.tooltip.unwrap().anchor_x - 16.,
            line: [line.x, line.x + line.width],
            dots: dots.collect(),
        })
    })
}

fn lines(charts: &Charts) -> Vec<Vec<[f64; 2]>> {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        let lines = chart.strokes.iter();
        lines
            .map(|(_, line)| line.iter().map(|point| [point.x, point.y]).collect())
            .collect()
    })
}

fn on_plot(x: f64, y: f64) -> Point {
    at(16. + x, 40. + y)
}

#[test]
fn a_step_shows_the_nearest_sample_and_two_axes_the_step_under_the_pointer() {
    for (more, zoom, x) in [
        ("", "zoom 0 0", 20.),
        (", dualAxis: true", "zoom 10 1", 30.),
    ] {
        let mut charts = chart("[0, 10, 20, 30, 40]", ONE, [0., 1.], more);
        let point = on_plot(26., 30.);
        charts.hover(point.x, point.y);
        let shown = marker(&charts).unwrap();
        assert_eq!((shown.x, shown.line[0]), (x, x), "{more}");
        assert_eq!(shown.dots.len(), 1, "{more}");
        assert_eq!(shown.dots[0][0], x, "{more}");
        charts.click(point);
        assert_eq!(charts.calls(), [zoom], "{more}");
    }
}

#[test]
fn a_marker_stands_at_the_end_of_its_step() {
    for (x, away, index, zoom, from, to) in [
        ("[0, 10, 20, 30, 40]", 26., 0, "zoom 0 0", 0., 20.),
        ("[0, 10, 30, 35, 40]", 44., 1, "zoom 10 1", 20., 40.),
    ] {
        let mut charts = chart(x, ONE, [0., 1.], "");
        let line = &lines(&charts)[0];
        let [start, end] = [line[index * 2], line[index * 2 + 1]];
        assert_eq!((start[0], end[0], start[1]), (from, to, end[1]), "{x}");
        assert!(away > end[0]);
        let point = on_plot(away, start[1]);
        charts.hover(point.x, point.y);
        let shown = marker(&charts).unwrap();
        assert_eq!((shown.x, shown.line[0]), (to, to), "{x}");
        assert_eq!(shown.dots, [end], "{x}");
        charts.click(point);
        assert_eq!(charts.calls(), [zoom], "{x}");
    }
}

#[test]
fn a_cut_step_keeps_its_marker_on_the_plot_and_opens_its_own_day() {
    for (range, away, x, line, zoom) in [
        ([0.2, 0.56], 95., 100., [99., 100.], "zoom 20 2"),
        ([0.2, 0.56], 100., 100., [99., 100.], "zoom 20 2"),
        ([0.2, 0.56], 0., 0., [0., 1.], "zoom 0 0"),
        ([0.42, 0.7], 10., 0., [0., 1.], "zoom 10 1"),
        ([0.42, 0.7], 0., 0., [0., 1.], "zoom 10 1"),
    ] {
        let mut charts = chart("[0, 10, 20, 30, 40]", ONE, range, "");
        let point = on_plot(away, 30.);
        charts.hover(point.x, point.y);
        let shown = marker(&charts).unwrap();
        assert_eq!((shown.x, shown.line), (x, line), "{range:?} {away}");
        assert_eq!(shown.dots.len(), 1, "{range:?} {away}");
        assert_eq!(shown.dots[0][0], x, "{range:?} {away}");
        charts.click(point);
        assert_eq!(charts.calls(), [zoom], "{range:?} {away}");
    }
}

#[test]
fn two_axes_never_show_a_step_that_ends_before_the_plot() {
    let mut charts = chart("[0, 10, 20, 30, 40]", ONE, [0.42, 0.7], ", dualAxis: true");
    for away in [0., 10., 60.] {
        let point = on_plot(away, 30.);
        charts.hover(point.x, point.y);
        let shown = marker(&charts).unwrap();
        assert!((shown.x - 400. / 14.).abs() < 1e-9, "{away} {shown:?}");
        charts.click(point);
        assert_eq!(charts.calls(), ["zoom 20 2"], "{away}");
    }
}

#[test]
fn a_step_of_two_axes_is_as_long_as_the_time_between_its_samples() {
    let series = r#"[["id": "a", "values": [1, 2, 3]], ["id": "b", "values": [11, 10, 9]]]"#;
    let mut charts = chart("[10, 20, 100]", series, [0.3, 0.8], ", dualAxis: true");
    let lines = lines(&charts);
    assert_eq!(lines.len(), 2);
    let ends: Vec<_> = lines
        .iter()
        .map(|line| {
            let [start, end] = [line[line.len() - 2], line[line.len() - 1]];
            assert!(start[0] < 0. && end[0] > 100. && start[1] == end[1]);
            end[1]
        })
        .collect();
    assert_eq!(ends, [24., 33.]);
    let point = on_plot(5., ends[0]);
    charts.hover(point.x, point.y);
    let shown = marker(&charts).unwrap();
    assert!((shown.x - 60.).abs() < 1e-6, "{shown:?}");
    assert_eq!(shown.dots, [[shown.x, 24.], [shown.x, 33.]]);
    charts.click(point);
    assert_eq!(charts.calls(), ["zoom 100 2"]);
}
