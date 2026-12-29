use loom_charts::{
    ChartKind, DateStyle, Label, Span, XFormat, XTicks, currency_detail, detail_date, detail_number, range_title,
    scale_number, usd, x_label, x_tick_indices,
};

const START: f64 = 1_704_067_200.0;
const DAY: f64 = 86_400.0;
const WHOLE: Span = Span::new(0.0, 1.0);

fn plan(plot_width: f64, side_inset: f64, format: XFormat, step_interval: f64) -> XTicks {
    XTicks { plot_width, side_inset, format, step_interval, range: WHOLE, kind: ChartKind::Line }
}

fn ticks(x: &[f64], plan: XTicks) -> Vec<usize> {
    let mut indices = vec![usize::MAX];
    x_tick_indices(x, plan, &mut indices);
    indices
}

fn text(label: Label) -> String {
    label.text(|_, _| String::new())
}

#[test]
fn scale_labels_have_no_negative_zero_after_rounding() {
    for value in [-0.0000001, -0.001, -0.0049] {
        assert_eq!(scale_number(value), "0");
    }
    assert_eq!(scale_number(-0.006), "-0.01");
    assert_eq!(scale_number(0.006), "0.01");
}

#[test]
fn scale_labels_move_to_the_next_unit_when_rounding_reaches_a_thousand() {
    for (value, label) in
        [(999.96, "1K"), (999_960.0, "1M"), (-999_960.0, "-1M"), (999_960_000.0, "1B"), (999_900.0, "999.9K")]
    {
        assert_eq!(scale_number(value), label);
    }
}

#[test]
fn scale_labels_are_short() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, 1e-12, -1e-12] {
        assert_eq!(scale_number(value), "0");
    }
    for (value, label) in [
        (0.05, "0.05"),
        (0.5, "0.5"),
        (-0.25, "-0.25"),
        (1.0, "1"),
        (1.5, "1.5"),
        (12.34, "12.3"),
        (-42.7, "-42.7"),
        (1_000.0, "1K"),
        (1_500.0, "1.5K"),
        (12_340.0, "12.3K"),
        (1_000_000.0, "1M"),
        (2_550_000.0, "2.5M"),
        (1_000_000_000.0, "1B"),
        (-3_450_000_000.0, "-3.5B"),
    ] {
        assert_eq!(scale_number(value), label);
    }
}

#[test]
fn detail_numbers_are_grouped_and_have_at_most_two_decimals() {
    for value in [f64::NAN, f64::INFINITY, 0.0, -0.0] {
        assert_eq!(detail_number(value), "0");
    }
    for (value, label) in [
        (42.0, "42"),
        (-42.0, "-42"),
        (999.0, "999"),
        (1_000.0, "1 000"),
        (-1_000.0, "-1 000"),
        (12_345.0, "12 345"),
        (1_234_567.0, "1 234 567"),
        (-12_345_678.0, "-12 345 678"),
        (12_345.67, "12 345.67"),
        (-1_234_567.5, "-1 234 567.5"),
        (999.996, "1 000"),
        (12.34, "12.34"),
        (12.30, "12.3"),
        (-0.001, "-0"),
        (1.15, "1.15"),
        (1e16, "10000000000000000"),
    ] {
        assert_eq!(detail_number(value), label);
    }
}

#[test]
fn currencies_are_told_in_their_own_unit_and_in_dollars() {
    for (value, currency, label) in [
        (0.0, "TON", "0"),
        (1_500_000_000.0, "TON", "1.5"),
        (123_456_789.0, "TON", "0.123456789"),
        (-500_000_000.0, "TON", "-0.5"),
        (12_345.0, "XTR", "12 345"),
        (12.5, "", "12.5"),
    ] {
        assert_eq!(currency_detail(value, currency), label);
    }
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(usd(10.0, "XTR", rate), "");
    }
    for (value, currency, rate, label) in [
        (500_000_000.0, "TON", 1.5, "~$0.750"),
        (2_000_000_000.0, "TON", 5.2, "~$10.4"),
        (1.0, "XTR", 1.0, "~$1.000"),
        (1.0, "XTR", 1.01, "~$1.0"),
    ] {
        assert_eq!(usd(value, currency, rate), label);
    }
}

#[test]
fn negative_dollars_keep_the_decimals_of_positive_ones() {
    assert_eq!(usd(-500.0, "XTR", 1.0), "~$-500.0");
    assert_eq!(usd(-2_000_000_000.0, "TON", 5.2), "~$-10.4");
    assert_eq!(usd(-0.5, "XTR", 1.0), "~$-0.500");
}

#[test]
fn a_time_without_a_date_is_told_as_a_number() {
    assert!(!text(x_label(f64::MAX, XFormat::Day)).is_empty());
    assert_eq!(text(detail_date(f64::INFINITY, false)), "0");
}

#[test]
fn explicit_date_formats_keep_small_times_in_seconds() {
    let times = [0.0, 12.0, 24.0];
    let shown = ticks(&times, plan(480.0, 16.0, XFormat::Day, 12.0));
    assert!(!shown.is_empty());
    for index in shown {
        let day = Label::Date { seconds: times[index], style: DateStyle::MonthDay };
        assert_eq!(x_label(times[index], XFormat::Day), day);
    }
    for time in times {
        let expected = detail_date(time, true);
        assert_eq!(expected, Label::Date { seconds: time, style: DateStyle::Time });
        assert_eq!(x_label(time, XFormat::Hour), expected);
        assert_eq!(x_label(time, XFormat::Minutes5), expected);
    }
    assert_eq!(text(x_label(12.0, XFormat::TimeOfDay)), "12:00");
    assert_eq!(text(x_label(12.0, XFormat::Auto)), "12:00");
}

#[test]
fn dates_count_from_the_last_sample_and_hours_have_no_title() {
    let days: Vec<f64> = (0..60).map(|index| START + f64::from(index) * DAY).collect();
    assert_eq!(ticks(&days, plan(360.0, 16.0, XFormat::Day, DAY)), [11, 27, 43, 59]);
    let hours: Vec<f64> = (0..24).map(f64::from).collect();
    let shown = ticks(&hours, XTicks { kind: ChartKind::Step, ..plan(360.0, 16.0, XFormat::TimeOfDay, 1.0) });
    assert_eq!(shown.last().map(|index| text(x_label(hours[*index], XFormat::TimeOfDay))), Some("23:00".into()));
    assert_eq!(range_title(&hours, WHOLE, XFormat::TimeOfDay, 1.0, ChartKind::Line, false), None);
}

#[test]
fn lines_have_four_to_nine_dates_for_every_sample_interval() {
    let intervals = [
        (30.0 * DAY, 24),
        (7.0 * DAY, 52),
        (DAY, 60),
        (43_200.0, 60),
        (21_600.0, 60),
        (1_800.0, 96),
        (60.0, 240),
        (1.0, 120),
    ];
    for (seconds, count) in intervals {
        let x: Vec<f64> = (0..count).map(|index| START + f64::from(index) * seconds).collect();
        for kind in [ChartKind::Line, ChartKind::Area, ChartKind::StackedArea] {
            let count = ticks(&x, XTicks { kind, ..plan(360.0, 0.0, XFormat::Auto, seconds) }).len();
            assert!((4..=9).contains(&count), "{kind:?} {seconds}: {count}");
        }
    }
}

#[test]
fn dates_follow_the_samples_after_an_unusual_first_interval() {
    let mut x = vec![START - 3.0 * DAY];
    x.extend((0..59).map(|index| START + f64::from(index) * DAY));
    for kind in [ChartKind::Line, ChartKind::Bars] {
        assert_eq!(
            ticks(&x, XTicks { kind, ..plan(360.0, 0.0, XFormat::Day, 3.0 * DAY) }),
            [11, 27, 43, 59],
            "{kind:?}"
        );
    }
}

#[test]
fn clustered_dates_part_when_the_chart_zooms_in() {
    let x = [0.0, 8.0, 13.0, 15.0, 16.0, 17.0, 31.0, 40.0, 55.0, 60.0].map(|day| START + day * DAY);
    let whole = plan(420.0, 16.0, XFormat::Day, 8.0 * DAY);
    assert_eq!(ticks(&x, whole), [1, 5, 7, 9]);
    assert_eq!(ticks(&x, XTicks { range: Span::new(0.2, 0.3), ..whole }), [2, 3, 4, 5, 6]);
}

#[test]
fn repeated_times_share_a_label_and_an_exact_distance_fits() {
    let x = [0.0, 10.0, 20.0, 32.0, 40.0, 40.0, 80.0];
    assert_eq!(ticks(&x, plan(400.0, 0.0, XFormat::Day, 10.0)), [1, 2, 3, 6]);
    assert_eq!(ticks(&x, plan(400.0, 0.0, XFormat::Hour, 10.0)), [1, 2, 3, 4, 6]);
}

#[test]
fn a_cut_date_does_not_displace_the_last_visible_one() {
    let x = [0.0, 20.0, 40.0, 49.0, 50.0, 53.0, 100.0];
    let half = XTicks { range: Span::new(0.0, 0.5), ..plan(400.0, 16.0, XFormat::Day, 20.0) };
    assert_eq!(ticks(&x, half), [0, 1, 2, 4]);
}
