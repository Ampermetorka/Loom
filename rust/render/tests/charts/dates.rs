use super::*;
use loom_runtime::{
    environment::{Answer, Environment, FactHost, FormatBatch, Query},
    values::{self, Error as Fault},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const MIDNIGHT: i64 = 100 * 86_400 - 3 * 3600;
const MIDDLE: Point = Point { x: 166., y: 100. };

struct Calendar {
    zone: i64,
    asked: AtomicUsize,
}

impl FactHost for Calendar {
    fn formats(
        &self,
        values: Values<'_>,
        queries: &[Query<'_>],
    ) -> values::Result<Option<FormatBatch>> {
        self.asked.fetch_add(queries.len(), Ordering::Relaxed);
        let mut batch = FormatBatch::default();
        for query in queries {
            if query.opcode == 87 {
                batch.push(&[Input::Text(","), Input::Text(".")])?;
                continue;
            }
            let local = values.double(query.arguments[0]).unwrap() as i64 + self.zone * 3600;
            let (day, minute) = (local.div_euclid(86_400), local.rem_euclid(86_400) / 60);
            let text = match values.text(query.arguments[1])?.as_str() {
                "HH:mm" => format!("{:02}:{:02}", minute / 60, minute % 60),
                look => format!("{look} {day}"),
            };
            batch.push(&[Input::Text(&text)])?;
        }
        Ok(Some(batch))
    }

    fn resolve(&self, _: Values<'_>, _: &[Query<'_>]) -> values::Result<Vec<Answer<'_>>> {
        Err(Fault::InvalidReference)
    }
}

fn in_zone(zone: i64) -> (Arc<Calendar>, Environment<'static>) {
    let calendar = Arc::new(Calendar {
        zone,
        asked: AtomicUsize::new(0),
    });
    let environment = Environment::default().with_owned_fact_host(&[57, 87, 103], calendar.clone());
    (calendar, environment)
}

fn open(more: &str, step: i64, rows: &[&[f64]]) -> (Arc<Calendar>, Charts) {
    let (calendar, environment) = in_zone(3);
    let x: Vec<_> = (0..rows[0].len() as i64)
        .map(|at| MIDNIGHT + at * step)
        .collect();
    let series: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, values)| format!(r#"["id": "{index}", "values": {values:?}]"#))
        .collect();
    let source = format!("Chart({more}, x: {x:?}, series: [{}])", series.join(", "));
    let surface = Surface {
        viewport: Size {
            width: 332.,
            height: 200.,
        },
        ..Surface::default()
    };
    let page = Page::open_owned_with_environment(
        &compiled(&source),
        Trust::App,
        &[],
        &[],
        environment,
        surface,
        &mut Room,
    )
    .unwrap();
    let charts = Charts {
        page,
        surface,
        calls: Vec::new(),
    };
    (calendar, charts)
}

fn days() -> (Arc<Calendar>, Charts) {
    open("type: .line", 86_400, &[&[0., 1., 0., 1., 0.]])
}

fn hours() -> (Arc<Calendar>, Charts) {
    open("type: .line, zoomed: true", 3600, &[&[0., 1.].repeat(12)])
}

fn shares() -> (Arc<Calendar>, Charts) {
    let rows: [&[f64]; 2] = [&[1., 2., 3.], &[3., 2., 1.]];
    open("type: .percent, zoomToPie: true", 86_400, &rows)
}

fn below(charts: &Charts) -> Vec<String> {
    let labels = plot(charts, 0).horizontal;
    labels.into_iter().map(|(_, label)| label).collect()
}

fn beside(charts: &Charts) -> Vec<String> {
    let labels = plot(charts, 0).vertical;
    labels.into_iter().map(|(_, label, ..)| label).collect()
}

fn pointed(charts: &Charts) -> Option<String> {
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        Some(chart.overlay?.tooltip?.title)
    })
}

fn named(look: &str, days: std::ops::Range<i64>) -> Vec<String> {
    days.map(|day| format!("{look} {day}")).collect()
}

fn hourly(first: i64) -> Vec<String> {
    let hours = (0..6).map(|at| (first + at * 4) % 24);
    hours.map(|hour| format!("{hour:02}:00")).collect()
}

#[test]
fn the_host_writes_the_days_and_the_hours_in_its_time_zone() {
    for ((_, mut charts), title, labels, day) in [
        (
            days(),
            "medium 100 - medium 104",
            named("MMMd", 100..105),
            "medium 102",
        ),
        (hours(), "full 100", hourly(3), "11:00"),
        (
            shares(),
            "medium 100 - medium 102",
            named("MMMd", 100..103),
            "medium 101",
        ),
    ] {
        assert_eq!(plot(&charts, 0).title, title);
        assert_eq!(below(&charts), labels);
        assert_eq!(pointed(&charts), None);
        charts.hover(MIDDLE.x, MIDDLE.y);
        assert_eq!(pointed(&charts).unwrap(), day);
        assert_eq!(below(&charts), labels);
    }
}

#[test]
fn an_opened_day_has_its_full_name() {
    let (_, mut charts) = shares();
    charts.click(MIDDLE);
    assert_eq!(plot(&charts, 0).title, "full 101");
    charts.settle();
    charts.click(at(24., 20.));
    assert_eq!(plot(&charts, 0).title, "medium 100 - medium 102");
    assert_eq!(below(&charts), named("MMMd", 100..103));
}

#[test]
fn the_values_have_the_decimal_point_of_the_host() {
    assert_eq!(beside(&days().1), ["0", "0,5"]);
    assert_eq!(beside(&shares().1), ["0", "25", "50", "75", "100"]);
}

fn told(charts: &mut Charts) -> Vec<String> {
    charts.hover(MIDDLE.x, MIDDLE.y);
    charts.part(0, |source, _, frame| {
        let chart = source.stroke_chart(frame, 1., false).unwrap().unwrap();
        let rows = chart.overlay.unwrap().tooltip.unwrap().tooltip.rows;
        rows.into_iter().map(|row| row.value).collect()
    })
}

#[test]
fn the_tooltip_has_the_decimal_point_of_the_host() {
    let rows: [&[f64]; 2] = [&[0.5, 1234.5, 0.5], &[2., 0.25, 2.]];
    for (more, expected) in [
        ("type: .line", vec!["1 234,5", "0,25"]),
        ("type: .stackedBars", vec!["1 234,5", "0,25", "1 234,75"]),
        ("type: .pie", vec!["1 235,5"]),
    ] {
        assert_eq!(told(&mut open(more, 86_400, &rows).1), expected, "{more}");
    }
    let coins = r#"type: .stackedBars, currency: "TON", rate: 2"#;
    let nano: [&[f64]; 1] = [&[1e9, 1_500_000_000., 1e9]];
    assert_eq!(told(&mut open(coins, 86_400, &nano).1), ["1,5", "~$3.0"]);
}

#[test]
fn a_label_is_asked_for_once() {
    let (calendar, mut charts) = days();
    charts.hover(MIDDLE.x, MIDDLE.y);
    let asked = calendar.asked.load(Ordering::Relaxed);
    assert!(asked > 0);
    charts.settle();
    charts.touch(Touch::Leave);
    charts.hover(MIDDLE.x, MIDDLE.y);
    assert_eq!(pointed(&charts).unwrap(), "medium 102");
    assert_eq!(calendar.asked.load(Ordering::Relaxed), asked);
}

#[test]
fn another_time_zone_writes_the_labels_anew() {
    for ((_, mut charts), title, labels) in [
        (days(), "medium 99 - medium 103", named("MMMd", 99..104)),
        (hours(), "medium 99 - medium 100", hourly(21)),
        (shares(), "medium 99 - medium 101", named("MMMd", 99..102)),
    ] {
        let (_, environment) = in_zone(-3);
        let refreshed = charts
            .page
            .refresh_environment(environment, charts.surface, &mut Room);
        refreshed.unwrap();
        assert_eq!(plot(&charts, 0).title, title);
        assert_eq!(below(&charts), labels);
    }
}
