use super::*;

const MIDDLE: Point = Point { x: 166., y: 140. };
const DAY_FIVE: Point = Point {
    x: 16. + 300. * 3.2 / 5.4,
    y: 140.,
};

const HALF: [usize; 10] = [5, 10, 15, 20, 25, 30, 35, 40, 45, 50];

fn chart(b: [usize; 10], more: &str) -> Charts {
    Charts::open(
        332.,
        275.,
        &format!(
            r#"state range = [0.2, 0.8]
state visible = ["a", "b"]
Chart(type: .percent, x: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], zoomToPie: true, range: range, visible: visible{more},
    series: [["id": "a", "values": [10, 20, 30, 40, 50, 60, 70, 80, 90, 100]], ["id": "b", "values": {b:?}]])"#
        ),
    )
}

fn shares(charts: &Charts) -> Vec<(usize, i64)> {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        chart
            .sectors
            .iter()
            .map(|sector| (sector.series, sector.slice.percent))
            .collect()
    })
}

fn rows(charts: &Charts) -> Option<Vec<String>> {
    charts.part(0, |source, _, frame| {
        let tooltip = source
            .stroke_chart(frame, 1., false)
            .unwrap()?
            .overlay?
            .tooltip?;
        Some(
            tooltip
                .tooltip
                .rows
                .into_iter()
                .map(|row| row.label + " " + &row.value)
                .collect(),
        )
    })
}

fn motion(charts: &Charts) -> ([f64; 2], Vec<f64>) {
    charts.part(0, |source, _, _| {
        let motion = source.motion.unwrap();
        (
            [motion.range.lower, motion.range.upper],
            motion.pops.clone(),
        )
    })
}

fn choose(charts: &mut Charts, lower: f64, upper: f64) {
    charts.set(
        0,
        Input::List(&[Input::Double(lower), Input::Double(upper)]),
    );
}

fn is_open(charts: &Charts) -> bool {
    charts.part(0, |source, _, _| source.shows_pie())
}

fn close(charts: &mut Charts) {
    charts.click(at(24., 20.));
    assert!(!is_open(charts));
}

#[test]
fn a_day_has_its_own_shares_and_only_the_shown_series() {
    let mut charts = chart([10; 10], "");
    charts.click(DAY_FIVE);
    assert!(is_open(&charts));
    charts.settle();
    assert_eq!(shares(&charts), [(0, 86), (1, 14)]);
    charts.set(1, Input::List(&[Input::Text("b")]));
    charts.touch(Touch::Leave);
    charts.settle();
    assert_eq!(shares(&charts), [(1, 100)]);
    assert_eq!(motion(&charts).1, [0., 0.]);
    close(&mut charts);
    assert_eq!(shares(&charts), []);
    assert_eq!(rows(&charts), None);
}

#[test]
fn a_slice_of_a_day_moves_out_at_once_without_motion() {
    let mut charts = chart(HALF, "");
    charts.click(DAY_FIVE);
    charts.touch(Touch::Leave);
    charts.settle();
    let pops = |charts: &Charts| {
        let moves = charts.page.snapshot().unwrap().moves_on;
        (motion(charts).1, moves)
    };
    assert_eq!(shares(&charts).len(), 2);
    assert_eq!(pops(&charts), (vec![0., 0.], false));
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(rows(&charts).unwrap(), ["b 30"]);
    assert_eq!(pops(&charts), (vec![0., 0.], true));
    charts.surface.reduces_motion = true;
    charts.wait(0.);
    assert_eq!(pops(&charts), (vec![0., 1.], false));
    charts.touch(Touch::Leave);
    charts.settle();
    assert_eq!(pops(&charts), (vec![0., 0.], false));
}

#[test]
fn a_closed_pie_takes_its_raised_slice_along() {
    let mut charts = chart(HALF, "");
    charts.surface.reduces_motion = true;
    charts.click(DAY_FIVE);
    charts.hover(MIDDLE.x, MIDDLE.y);
    charts.wait(0.);
    assert_eq!(motion(&charts).1, [0., 1.]);
    close(&mut charts);
    charts.click(DAY_FIVE);
    charts.touch(Touch::Leave);
    charts.settle();
    assert_eq!(motion(&charts).1, [0., 0.]);
}

#[test]
fn a_pie_that_opens_or_closes_under_a_resting_pointer_names_what_lies_there() {
    let mut charts = chart(HALF, "");
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(rows(&charts).unwrap(), ["a 50", "b 25"]);
    charts.click(DAY_FIVE);
    assert!(is_open(&charts));
    for _ in 0..2 {
        assert_eq!(rows(&charts).unwrap(), ["b 30"]);
        charts.settle();
    }
    close(&mut charts);
    for _ in 0..2 {
        assert_eq!(rows(&charts).unwrap(), ["a 50", "b 25"]);
        charts.settle();
    }
}

#[test]
fn a_pie_that_opens_over_a_moving_range_names_a_slice_and_returns_to_the_end_of_the_range() {
    let mut charts = chart(HALF, "");
    choose(&mut charts, 0., 1.);
    charts.settle();
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(rows(&charts).unwrap(), ["a 50", "b 25"]);
    charts.wait(0.1);
    let upper = moving(&mut charts, [0., 0.5])[1];
    assert!(upper > 0.5 && upper < 1.);
    charts.click(MIDDLE);
    assert!(is_open(&charts));
    let day = opened(&charts);
    assert_eq!(rows(&charts).unwrap().len(), 1);
    charts.settle();
    assert_eq!(opened(&charts), day);
    close(&mut charts);
    assert_eq!(motion(&charts).0, [0., 0.5]);
}

#[test]
fn a_pie_ends_the_motion_of_the_range() {
    let mut charts = chart(HALF, "");
    choose(&mut charts, 0., 1.);
    charts.settle();
    let upper = moving(&mut charts, [0., 0.5])[1];
    assert!(upper > 0.5 && upper < 1.);
    charts.click(MIDDLE);
    assert!(is_open(&charts));
    charts.wait(0.);
    let day = motion(&charts).0;
    charts.wait(0.02);
    assert_eq!(motion(&charts).0, day);
    close(&mut charts);
    charts.wait(0.);
    assert_eq!(motion(&charts).0, [0., 0.5]);
    charts.wait(0.02);
    assert_eq!(motion(&charts).0, [0., 0.5]);
}

fn moving(charts: &mut Charts, range: [f64; 2]) -> [f64; 2] {
    choose(charts, range[0], range[1]);
    charts.wait(0.);
    charts.wait(0.02);
    motion(charts).0
}

fn week(count: usize, around: usize, range: &str) -> Charts {
    let row = |step: usize| -> Vec<_> { (0..count).map(|day| day * step).collect() };
    let data = format!(
        r#"type: .percent, zoomToPie: true, range: range, x: {:?},
        series: [["id": "a", "color": "red", "darkColor": "blue", "values": {:?}], ["id": "b", "values": {:?}]]"#,
        row(100 * 86_400),
        row(1),
        row(10)
    );
    let mut charts = Charts::open(
        332.,
        323.,
        &format!(
            "state range = {range}
VStack(spacing: 0) {{
    Chart({data}).frame(height: 275)
    ChartPreview({data}).frame(height: 48)
}}"
        ),
    );
    charts.click(at(16. + 300. * around as f64 / (count - 1) as f64, 140.));
    assert!(is_open(&charts));
    charts
}

fn opened(charts: &Charts) -> (String, Vec<f64>) {
    let sums = charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        chart
            .sectors
            .iter()
            .map(|sector| sector.slice.sum)
            .collect()
    });
    (plot(charts, 0).title, sums)
}

const DAYS: [&str; 10] = [
    "Thursday, 1 January 1970",
    "Saturday, 11 April 1970",
    "Monday, 20 July 1970",
    "Wednesday, 28 October 1970",
    "Friday, 5 February 1971",
    "Sunday, 16 May 1971",
    "Tuesday, 24 August 1971",
    "Thursday, 2 December 1971",
    "Saturday, 11 March 1972",
    "Monday, 19 June 1972",
];

fn stands(charts: &Charts, first: usize, day: usize, count: usize) {
    let percent = |index: usize| (index as f64 / count as f64 * 100.).round();
    let (lower, upper) = (percent(day - first), percent(day - first + 1));
    assert_eq!(
        charts.said(Role::Slider),
        format!("Chart range: {lower}%–{upper}%")
    );
    let sums = if day == 0 {
        Vec::new()
    } else {
        vec![day as f64, day as f64 * 10.]
    };
    assert_eq!(opened(charts), (DAYS[day].to_owned(), sums));
}

#[test]
fn a_pie_offers_the_week_around_the_opened_day_inside_the_data() {
    for (count, around, week) in [(10, 5, 2..9), (10, 0, 0..7), (10, 9, 3..10), (3, 1, 0..3)] {
        let mut charts = self::week(count, around, "[0, 1]");
        let (first, last, pages) = (week.start, week.end - 1, week.len());
        stands(&charts, first, around, pages);
        for day in (first..around).rev() {
            assert!(charts.act(Role::Slider, 0));
            stands(&charts, first, day, pages);
        }
        assert!(!charts.act(Role::Slider, 0));
        for day in first + 1..=last {
            assert!(charts.act(Role::Slider, 1));
            stands(&charts, first, day, pages);
        }
        assert!(!charts.act(Role::Slider, 1));
    }
}

#[test]
fn a_pie_keeps_the_colors_of_the_series() {
    let charts = week(10, 5, "[0, 1]");
    for (dark, color) in [(false, "red"), (true, "blue")] {
        let colors = charts.part(0, |source, _, frame| {
            source
                .stroke_chart(frame, 1., dark)
                .unwrap()
                .unwrap()
                .colors
        });
        assert_eq!((colors.len(), &colors[0][..]), (2, color));
    }
}

#[test]
fn a_page_of_a_pie_leaves_the_range_of_the_whole_chart_alone() {
    let mut charts = week(10, 5, "[0.2, 0.8]");
    charts.settle();
    charts.hover(MIDDLE.x, MIDDLE.y);
    let day = opened(&charts);
    assert_eq!(day, (DAYS[5].to_owned(), vec![5., 50.]));
    choose(&mut charts, 0.1, 0.9);
    charts.settle();
    assert_eq!(opened(&charts), day);
    assert_eq!(rows(&charts).unwrap(), ["b 50"]);
    assert_eq!(charts.said(Role::Slider), "Chart range: 43%–57%");
    for _ in 0..3 {
        assert!(charts.act(Role::Slider, 0));
    }
    assert_eq!(charts.said(Role::Slider), "Chart range: 0%–14%");
    assert_eq!(opened(&charts), (DAYS[2].to_owned(), vec![2., 20.]));
    assert_eq!(rows(&charts), None);
    close(&mut charts);
    assert_eq!(charts.said(Role::Slider), "Chart range: 10%–90%");
    assert_eq!(motion(&charts).0, [0.1, 0.9]);
}

#[test]
fn a_slice_is_named_only_inside_the_circle() {
    let part = 1. - (-0.36_f64).exp();
    let mut charts = Charts::open(
        132.,
        135.,
        r#"state kind = "line"
Chart(type: kind, x: [0, 10, 20, 30, 40], series: [["id": "a", "values": [1, 2, 3, 4, 5]]])"#,
    );
    let overlay = |charts: &Charts| {
        charts.part(0, |source, _, frame| {
            source.stroke_chart(frame, 1., false).unwrap()?.overlay
        })
    };
    charts.hover(96., 70.);
    assert_eq!(rows(&charts).unwrap(), ["a 4"]);
    assert_eq!(overlay(&charts).unwrap().bullets.len(), 1);
    charts.set(0, Input::Text("pie"));
    assert_eq!(motion(&charts).1, [0.]);
    for _ in 0..2 {
        let shown = overlay(&charts).unwrap();
        assert!(shown.crosshair.is_none() && shown.bullets.is_empty());
        assert_eq!(rows(&charts).unwrap(), ["a 15"]);
        charts.hover(96., 70.);
        charts.settle();
        assert_eq!(motion(&charts).1, [1.]);
    }
    charts.wait(0.1);
    charts.hover(97., 70.);
    assert_eq!(rows(&charts), None);
    charts.wait(0.);
    charts.wait(0.02);
    assert!((motion(&charts).1[0] - (1. - part)).abs() < 1e-12);
    assert!(charts.page.snapshot().unwrap().moves_on);
    charts.hover(96., 70.);
    assert_eq!(rows(&charts).unwrap(), ["a 15"]);
    charts.settle();
    assert_eq!(motion(&charts).1, [1.]);
    charts.touch(Touch::Leave);
    assert_eq!(rows(&charts), None);
    charts.settle();
    assert_eq!(motion(&charts).1, [0.]);
}

#[test]
fn a_label_stands_around_the_middle_of_its_place() {
    let charts = Charts::open(
        132.,
        135.,
        r#"Chart(type: .pie, x: [1, 2], series: [["id": "a", "values": [3, 1]], ["id": "b", "values": [2, 2]]])"#,
    );
    let places = charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        let labels = chart.sectors.into_iter().filter_map(|sector| sector.label);
        labels
            .map(|(text, _, place)| (text, place))
            .collect::<Vec<_>>()
    });
    let words = write(&charts, 0, |_| Label {
        block: 1,
        width: 21.,
        height: 14.,
        ascent: 11.,
    });
    assert_eq!((places.len(), words.len()), (2, 2));
    for ((text, [x, y]), word) in places.into_iter().zip(words) {
        assert_eq!(text, word.text);
        assert!((word.x - (x - 10.5)).abs() < 1e-5);
        assert!((word.y - (y - 7.5)).abs() < 1e-5);
    }
}
