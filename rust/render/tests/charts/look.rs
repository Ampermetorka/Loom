use super::*;
use loom_render::list::{Layer, PathStyle};
use loom_runtime::display::ChartStage;

const VIEWS: &str = r#"[["id": "a", "name": "Views", "values": [100, 220, 180, 400]], ["id": "b", "name": "Shares", "values": [1, 4, 2, 9]]]"#;

fn chart(kind: &str, more: &str) -> Charts {
    Charts::open(
        332.,
        275.,
        &format!(r#"Chart(type: "{kind}", x: [1, 2, 3, 4], series: {VIEWS}{more})"#),
    )
}

fn axes(charts: &Charts) -> [Option<(f64, f64)>; 2] {
    let (left, right) = charts.part(0, |source, _, _| source.axes().unwrap());
    [
        Some((left.lower, left.upper)),
        right.map(|right| (right.lower, right.upper)),
    ]
}

fn ticks(charts: &Charts, right: bool) -> (Vec<f64>, Vec<String>) {
    let all = plot(charts, 0)
        .vertical
        .into_iter()
        .filter(|tick| tick.2 == right);
    all.map(|(y, label, ..)| (y, label)).unzip()
}

type Tick = (f64, String, bool, Option<usize>);

fn scales(charts: &Charts) -> ([Option<(f64, f64)>; 2], Vec<Tick>) {
    (axes(charts), plot(charts, 0).vertical)
}

fn assert_same_heights(charts: &Charts, note: &str) {
    let (left, right) = (ticks(charts, false).0, ticks(charts, true).0);
    assert_eq!((left.len(), left.len() > 2), (right.len(), true), "{note}");
    assert!(
        left.iter().zip(&right).all(|(a, b)| (a - b).abs() < 1e-9),
        "{note}: {left:?} {right:?}"
    );
}

#[test]
fn one_axis_covers_every_visible_series() {
    let both = chart("line", "");
    let [Some((lower, upper)), None] = axes(&both) else {
        panic!()
    };
    assert!(lower <= 1. && upper >= 400.);
    assert!(!ticks(&both, false).0.is_empty() && ticks(&both, true).0.is_empty());
    let shares = chart("line", r#", visible: ["b"]"#);
    assert!(axes(&shares)[0].unwrap().1 < 100.);
    assert_eq!(axes(&chart("percent", "")), [Some((0., 100.)), None]);
}

#[test]
fn a_scale_follows_everything_that_its_ticks_depend_on() {
    let of = |more: &str| scales(&chart("line", more));
    assert_eq!(of(""), of(""));
    for (one, other) in [
        ("", r#", visible: ["b"]"#),
        ("", ", range: [0, 0.4]"),
        (r#", currency: "TON""#, r#", currency: "XTR""#),
        (r#", currency: "TON""#, r#", currency: "TON", rate: 2"#),
    ] {
        assert_ne!(of(one), of(other), "{one} {other}");
    }
}

#[test]
fn two_axes_share_the_heights_of_their_ticks() {
    let dual = chart("line", ", dualAxis: true");
    let [Some((_, left)), Some((_, right))] = axes(&dual) else {
        panic!()
    };
    assert!(left >= 400. && (9. ..100.).contains(&right));
    assert_same_heights(&dual, "line");
}

#[test]
fn a_rate_repeats_the_ticks_of_the_left_axis_in_dollars() {
    let money = chart("line", r#", currency: "TON", rate: 0.013"#);
    assert_eq!(axes(&money)[1], None);
    assert_same_heights(&money, "TON");
    assert_ne!(ticks(&money, false).1, ticks(&money, true).1);
    for half in [r#", currency: "TON""#, ", rate: 0.013"] {
        assert!(ticks(&chart("line", half), true).0.is_empty(), "{half}");
    }
    let plain = ticks(&chart("line", r#", currency: "XTR", rate: 0.013"#), true).1;
    for kind in ["line", "step"] {
        let dual = chart(kind, r#", dualAxis: true, currency: "XTR", rate: 0.013"#);
        let [left, Some(right)] = axes(&dual) else {
            panic!()
        };
        assert_ne!(left, Some(right), "{kind}");
        assert_same_heights(&dual, kind);
        let (names, dollars) = (ticks(&dual, false).1, ticks(&dual, true).1);
        for (name, dollar) in names.iter().zip(&dollars) {
            let value = name.parse::<f64>().unwrap() * 0.013;
            let digits = if value > 1. { 1 } else { 3 };
            assert_eq!(*dollar, format!("~${value:.digits$}"), "{kind} {name}");
        }
        assert!(!plain.is_empty());
    }
}

fn strip(charts: &Charts, index: usize) -> StepFills {
    charts.part(index, |source, shown, frame| {
        StepFills::step_preview(source, shown, frame)
            .unwrap()
            .unwrap()
    })
}

fn dark(is_dark: bool) -> Surface {
    Surface {
        viewport: Size {
            width: 332.,
            height: 330.,
        },
        dark: is_dark,
        ..Surface::default()
    }
}

#[test]
fn the_grid_the_handles_and_the_tooltip_have_the_colours_of_the_theme() {
    for (is_dark, grid, base, frame, handle, card) in [
        (false, 0x182d3b1a, 0x182d3b59, 0xcad4deff, 0xfffffff0, 0.96),
        (true, 0x8596ab33, 0xbacce173, 0x354659ff, 0x00000057, 0.94),
    ] {
        let mut charts = Charts::open_on(
            dark(is_dark),
            &format!(
                "VStack {{ Chart(type: .line, x: [1, 2, 3, 4], series: {VIEWS}).frame(height: 275)
ChartPreview(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, style: .glass).frame(height: 48) }}"
            ),
        );
        charts.hover(20., 200.);
        let lines = charts.drawn(0, |list| {
            let lines = list
                .quads
                .iter()
                .filter(|quad| quad.shape.frame.width == 300.);
            let mut colors: Vec<_> = lines.map(|quad| quad.color).collect();
            assert_eq!(colors.pop(), Some(base), "{is_dark}");
            assert_eq!(
                list.quads.last().unwrap().color & 255,
                (card * 255_f64).round() as u32,
                "{is_dark}"
            );
            colors
        });
        assert!(
            lines.len() > 2 && lines.iter().all(|&color| color == grid),
            "{is_dark}"
        );
        let strip = strip(&charts, 1);
        let quads = strip.list().quads;
        assert_eq!(
            (quads[2].border, quads[2].border_color),
            (1.5, frame),
            "{is_dark}"
        );
        assert_eq!(
            quads[3..].iter().map(|quad| quad.color).collect::<Vec<_>>(),
            [handle; 2],
            "{is_dark}"
        );
    }
}

fn inks(charts: &Charts) -> Vec<u32> {
    let mut inks = charts.drawn(0, |list| {
        list.paths.iter().map(|path| path.color).collect::<Vec<_>>()
    });
    inks.dedup();
    inks
}

#[test]
fn series_without_a_colour_take_the_colours_of_the_list_in_turn() {
    let series: Vec<_> = (0..9)
        .map(|at| format!("[\"values\": [{at}, 1]]"))
        .collect();
    let charts = Charts::open(
        332.,
        275.,
        &format!(
            "Chart(type: .line, x: [1, 2], series: [{}])",
            series.join(", ")
        ),
    );
    let list = [
        0x3497edff, 0xf34c44ff, 0x4bd964ff, 0xfac737ff, 0xaf52deff, 0xff9500ff, 0x30b0c7ff,
        0xff2d55ff, 0x3497edff,
    ];
    assert_eq!(inks(&charts), list);
}

#[test]
fn a_series_takes_its_dark_colour_then_its_own_then_the_list() {
    for (colours, light, night) in [
        (
            r##""color": "#111111", "darkColor": "#eeeeee""##,
            0x111111ff,
            0xeeeeeeff,
        ),
        (r##""color": "#111111""##, 0x111111ff, 0x111111ff),
        (r##""darkColor": "#eeeeee""##, 0x3497edff, 0xeeeeeeff),
        (r#""color": "unknown""#, 0x3497edff, 0x3497edff),
    ] {
        for (is_dark, wanted) in [(false, light), (true, night)] {
            let source = format!(
                r#"Chart(type: .line, x: [1, 2], series: [["id": "a", {colours}, "values": [1, 2]]])"#
            );
            assert_eq!(
                inks(&Charts::open_on(dark(is_dark), &source)),
                [wanted],
                "{colours} {is_dark}"
            );
        }
    }
}

#[test]
fn toncoin_is_an_outline_with_a_stem_and_a_star_has_ten_corners() {
    let icons = |currency: &str| {
        let charts = chart("line", &format!(r#", currency: "{currency}""#));
        let count = ticks(&charts, false).0.len();
        let words = written(&charts, 0);
        let first = words.iter().find(|word| word.size == 11.).unwrap();
        let origin = (first.x - 11., first.y + (16. - 8.) / 2. - 0.5);
        charts.drawn(0, |list| {
            let icons: Vec<_> = list
                .paths
                .iter()
                .skip(2)
                .map(|path| {
                    let points = path.coordinates.slice(list.coordinates).unwrap();
                    let points: Vec<_> = points
                        .chunks(2)
                        .map(|at| (f64::from(at[0]), f64::from(at[1])))
                        .collect();
                    (
                        path.style,
                        path.color,
                        path.verbs.slice(list.verbs).unwrap().to_vec(),
                        points,
                    )
                })
                .collect();
            assert!(icons.len() <= count);
            (icons, origin)
        })
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-5;
    let (coins, (x, y)) = icons("TON");
    assert!(coins.len() > 2);
    let (style, _, verbs, points) = &coins[0];
    assert!(
        matches!(style, PathStyle::Stroke { width, .. } if *width == 1.1),
        "{style:?}"
    );
    assert_eq!(verbs, &[0, 1, 3, 1, 3, 1, 3, 4, 0, 1]);
    assert_eq!(verbs.iter().filter(|&&verb| verb == 0).count(), 2);
    for (point, wanted) in points[points.len() - 2..].iter().zip([(4., 1.), (4., 7.3)]) {
        assert!(
            near(point.0 - x, wanted.0) && near(point.1 - y, wanted.1),
            "{point:?} {x} {y}"
        );
    }
    let (stars, (x, y)) = icons("XTR");
    let (style, color, verbs, points) = &stars[0];
    assert!(matches!(style, PathStyle::Fill { .. }));
    assert_eq!(verbs, &[0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 4]);
    assert_eq!(
        (stars.len() > 2, *color, points.len()),
        (true, 0xffaa00ff, 10)
    );
    for (index, point) in points.iter().enumerate() {
        let radius = (point.0 - x - 4.2).hypot(point.1 - y - 4.2);
        assert!(
            near(radius, if index % 2 == 0 { 4. } else { 1.75 }),
            "{index} {radius}"
        );
    }
    assert!(near(points[0].1 - y, 0.2));
    assert!(icons("USD").0.is_empty() && icons("").0.is_empty());
}

#[test]
fn only_bars_steps_of_one_axis_and_shares_have_a_strong_grid() {
    const ONE: &str = r#"[["values": [100, 220, 180, 400]]]"#;
    for (kind, series, dual, strong) in [
        ("bars", ONE, false, true),
        ("bars", VIEWS, false, true),
        ("stacked_bars", VIEWS, false, true),
        ("percent", VIEWS, false, true),
        ("step", VIEWS, false, true),
        ("step", VIEWS, true, false),
        ("line", ONE, false, false),
        ("line", VIEWS, false, false),
    ] {
        for is_dark in [false, true] {
            let source = format!(
                "Chart(type: \"{kind}\", x: [1, 2, 3, 4], series: {series}, dualAxis: {dual})"
            );
            let charts = Charts::open_on(dark(is_dark), &source);
            let colors = charts.drawn(0, |list| {
                let lines = list
                    .quads
                    .iter()
                    .filter(|quad| quad.shape.frame.width == 300.);
                lines.map(|quad| quad.color).collect::<Vec<_>>()
            });
            let wanted = match (strong, is_dark) {
                (true, false) => (0x25252933, 0x25252933),
                (true, true) => (0xbacce173, 0xbacce173),
                (false, false) => (0x182d3b1a, 0x182d3b59),
                (false, true) => (0x8596ab33, 0xbacce173),
            };
            let (base, grid) = colors.split_last().unwrap();
            assert!(!grid.is_empty(), "{kind} {dual}");
            assert!(
                grid.iter().all(|color| (*color, *base) == wanted),
                "{kind} {dual} {is_dark} {colors:x?}"
            );
        }
    }
}

fn sharp(width: f64, height: f64) -> Surface {
    Surface {
        viewport: Size { width, height },
        grid: Grid {
            factor: 1.,
            backing: 2.,
        },
        ..Surface::default()
    }
}

#[test]
fn the_ticks_follow_the_height_and_the_currency() {
    let values = |count: f64| {
        (1..=10)
            .map(|at| f64::from(at) * 100. / (10. * count))
            .collect::<Vec<_>>()
    };
    let mut charts = Charts::open(
        332.,
        400.,
        &format!(
            r#"state height = 275.0
state currency = ""
state rate = null
VStack(spacing: 0) {{ Chart(type: .line, x: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], currency: currency, rate: rate,
    series: [["id": "a", "values": {:?}], ["id": "b", "values": {:?}]]).frame(height: height) }}"#,
            values(1.),
            values(2.)
        ),
    );
    let tall = ticks(&charts, false);
    let labels = |charts: &Charts| [ticks(charts, false).1, ticks(charts, true).1];
    assert_eq!(plot(&charts, 0).plot.height, 200.);
    charts.set(0, Input::Double(135.));
    assert_eq!(plot(&charts, 0).plot.height, 60.);
    assert!(ticks(&charts, false).0.len() < tall.0.len());
    charts.set(0, Input::Double(275.));
    charts.set(1, Input::Text("TON"));
    charts.set(2, Input::Double(2.));
    charts.settle();
    assert!(!labels(&charts)[1].is_empty());
    charts.set(1, Input::Text(""));
    charts.set(2, Input::Null);
    charts.settle();
    assert_eq!(labels(&charts), [tall.1.clone(), vec![]]);
    assert_eq!(ticks(&charts, false), tall);
}

fn below(source: &str) -> Charts {
    let source = format!("VStack(spacing: 0) {{ Rectangle().frame(height: 8)\n{source} }}");
    Charts::open_on(sharp(332., 255.), &source)
}

#[test]
fn grid_lines_lie_on_pixels_and_the_lowest_one_is_the_base() {
    let charts = below(
        "Chart(type: .percent, x: [1, 2], series: [[\"values\": [1, 2]], [\"values\": [3, 4]]], header: false).frame(height: 247)",
    );
    assert_eq!(plot(&charts, 0).plot, frame(16., 20., 300., 200.));
    let lines = charts.drawn(0, |list| {
        list.quads
            .iter()
            .map(|quad| quad.shape.frame)
            .collect::<Vec<_>>()
    });
    let y = [169.75, 119.75, 69.75, 19.75, 219.75];
    assert_eq!(lines, y.map(|y| frame(16., y, 300., 0.5)));
}

#[test]
fn labels_stand_above_their_line_and_under_their_day() {
    let days: Vec<_> = (0..5)
        .map(|at| 19_723. * DAY + 25. * DAY * f64::from(at))
        .collect();
    let charts = below(&format!(
        "Chart(type: .percent, x: {days:?}, series: [[\"values\": [1, 2, 3, 4, 5]]], header: false, range: [0.5, 1]).frame(height: 247)"
    ));
    let sized = |charts: &Charts, width: f64| {
        write(charts, 0, |_| Label {
            block: 0,
            width: width - 2.,
            height: 12.,
            ascent: 10.,
        })
    };
    let words = sized(&charts, 28.);
    let half = words.iter().find(|word| word.text == "50").unwrap();
    assert_eq!((half.x, half.y), (16.5, 101.5));
    let dates = plot(&charts, 0).horizontal;
    let middle = dates.iter().find(|(x, _)| *x == 166.).unwrap();
    let words = sized(&charts, 40.);
    let day = words.iter().find(|word| word.text == middle.1).unwrap();
    assert_eq!((day.x, day.y), (127.5, 226.5));

    let dual = below(&format!(
        "Chart(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, dualAxis: true, header: false).frame(height: 247)"
    ));
    let words = sized(&dual, 28.);
    let ticks = plot(&dual, 0).vertical;
    for is_right in [false, true] {
        assert!(ticks.iter().filter(|tick| tick.2 == is_right).count() > 2);
    }
    for (y, label, right, _) in ticks {
        let x = if right { 288.5 } else { 16.5 };
        let top = (8. + y - 18.5) as f32;
        let same = |word: &&Word| word.text == label && word.x == x;
        let word = words.iter().find(same).unwrap();
        assert_eq!(word.y as f32, top, "{label} {right}");
    }
}

#[test]
fn labels_that_move_out_of_the_plot_are_not_drawn() {
    let mut charts = Charts::open(
        332.,
        275.,
        "state values = [2, 3, 2]\nChart(type: .line, x: [1, 2, 3], series: [[\"values\": values]])",
    );
    charts.set(
        0,
        Input::List(&[Input::Int(100), Input::Int(110), Input::Int(130)]),
    );
    let mut hidden = 0;
    for _ in 0..20 {
        charts.wait(0.02);
        let chart = plot(&charts, 0);
        let (top, floor) = (
            chart.local_plot.y,
            chart.local_plot.y + chart.local_plot.height,
        );
        let inside = chart
            .vertical
            .iter()
            .filter(|tick| (top..=floor).contains(&tick.0))
            .count();
        hidden += chart.vertical.len() - inside;
        let words = written(&charts, 0);
        assert_eq!(
            words
                .iter()
                .filter(|word| word.size == 11. && word.y < floor)
                .count(),
            inside
        );
    }
    assert!(hidden > 0);
}

#[test]
fn labels_of_two_axes_have_the_colours_of_their_series() {
    let secondary = |charts: &Charts| {
        charts.part(0, |_, shown, _| {
            let [r, g, b, a] = shown
                .layout
                .theme
                .token("secondary")
                .map(|part| (part * 255.).round() as u32);
            r << 24 | g << 16 | b << 8 | a
        })
    };
    let one = r##"[["values": [100, 220], "color": "#111111"]]"##;
    let two =
        r##"[["values": [100, 220], "color": "#111111"], ["values": [1, 4], "color": "#222222"]]"##;
    for (series, dual, left, right) in [
        (two, false, None, None),
        (two, true, Some(0x111111ff), Some(0x222222ff)),
        (one, true, Some(0x111111ff), None),
    ] {
        let charts = Charts::open(
            332.,
            275.,
            &format!("Chart(type: .line, x: [1, 2], series: {series}, dualAxis: {dual})"),
        );
        let plain = secondary(&charts);
        let words = written(&charts, 0);
        let ticks = plot(&charts, 0).vertical;
        for (is_right, some) in [(false, true), (true, right.is_some())] {
            assert_eq!(
                ticks.iter().any(|tick| tick.2 == is_right),
                some,
                "{series} {dual} {is_right}"
            );
        }
        for (_, label, is_right, _) in ticks {
            let side = |word: &&Word| {
                (word.x > 166.) == is_right && word.text == label && word.size == 11.
            };
            let wanted = if is_right { right } else { left }.unwrap_or(plain);
            assert_eq!(
                words.iter().find(side).unwrap().color,
                wanted,
                "{label} {is_right}"
            );
        }
    }
    let empty = "Chart(type: .line, x: [1, 2], series: [], dualAxis: true)";
    let drawn = Charts::open(332., 275., empty).part(0, |source, _, frame| {
        source.stroke_chart(frame, 1., false).unwrap().is_some()
    });
    assert!(!drawn);
}

#[test]
fn lines_are_round_steps_have_corners_and_the_strip_is_thin() {
    for (kind, round, thin) in [("line", 1, 1.), ("area", 1, 1.), ("step", 0, 2.)] {
        let charts = Charts::open(
            332.,
            330.,
            &format!(
            "VStack {{ Chart(type: \"{kind}\", x: [1, 2, 3, 4], series: {VIEWS}).frame(height: 275)
ChartPreview(type: \"{kind}\", x: [1, 2, 3, 4], series: {VIEWS}).frame(height: 48) }}"
        ),
        );
        let strokes = |list: DisplayList<'_>| {
            list.paths
                .iter()
                .filter_map(|path| match path.style {
                    PathStyle::Stroke {
                        width, cap, join, ..
                    } => Some((width, cap, join)),
                    PathStyle::Fill { .. } => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(charts.drawn(0, strokes), [(2., round, round); 2], "{kind}");
        assert_eq!(
            strokes(strip(&charts, 1).list()),
            [(thin, round, round); 2],
            "{kind}"
        );
        let fills = charts.drawn(0, |list| {
            list.paths
                .iter()
                .filter(|path| path.gradient.is_some())
                .count()
        });
        assert_eq!(fills, if kind == "area" { 2 } else { 0 }, "{kind}");
        let alpha = charts.part(0, |source, _, _| source.area_fill_alpha());
        assert_eq!(alpha, (kind == "area").then_some(0.28), "{kind}");
    }
}

#[test]
fn a_label_leaves_room_around_its_text_and_for_the_icon() {
    let measured = |_: &str| Label {
        block: 0,
        width: 20.2,
        height: 13.1,
        ascent: 10.,
    };
    let dual = chart("line", r#", currency: "XTR", rate: 0.013"#);
    let words = write(&dual, 0, measured);
    let (y, label, ..) = plot(&dual, 0).vertical.swap_remove(0);
    let left = words.iter().find(|word| word.text == label).unwrap();
    assert_eq!(
        (left.x, left.y as f32),
        (16. + 11.5, (y - 19. + 0.5) as f32)
    );
    let dollars = ticks(&dual, true).1;
    let right = words.iter().find(|word| word.text == dollars[0]).unwrap();
    assert_eq!(right.x, 316. - 23. + 0.5);
    let star = dual.part(0, |source, shown, frame| {
        let drawing = StepFills::step_chart(source, shown, frame, |text, _, _| Ok(measured(text)));
        let drawing = drawing.unwrap().unwrap();
        let list = drawing.list();
        list.paths[2].coordinates.slice(list.coordinates).unwrap()[..2].to_vec()
    });
    let icon = (f64::from(star[0]) - 4.2, f64::from(star[1]) - 0.2);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
    assert!(
        near(icon.0, 16. + 0.5) && near(icon.1, y - 19. + 4.),
        "{star:?} {y}"
    );
    let plain = write(&chart("line", ""), 0, measured);
    assert_eq!(plain.iter().find(|word| word.size == 11.).unwrap().x, 16.5);
}

fn bones(charts: &Charts) -> usize {
    let shown = charts.page.snapshot().unwrap();
    let steps = &shown.display.drawing().unwrap().commands;
    steps
        .iter()
        .filter(|command| matches!(command.step, Step::Shade { .. }))
        .count()
}

#[test]
fn an_error_stands_before_the_loading_picture_and_both_before_the_plot() {
    for (loading, error, wanted) in [
        (false, "", ChartStage::Plot),
        (false, "Offline", ChartStage::Error("Offline".into())),
        (true, "Offline", ChartStage::Error("Offline".into())),
    ] {
        let mut charts = chart(
            "line",
            &format!(r#", loading: {loading}, error: "{error}""#),
        );
        let stage = charts.part(0, |source, _, _| {
            source.selection(&source.data(100).unwrap()).unwrap().stage
        });
        assert_eq!((stage, bones(&charts)), (wanted, 0), "{loading} {error}");
        charts.hover(166., 200.);
        let overlay = charts.part(0, |source, _, frame| {
            source
                .stroke_chart(frame, 1., false)
                .unwrap()
                .and_then(|chart| chart.overlay)
        });
        assert_eq!(overlay.is_some(), error.is_empty(), "{loading} {error}");
    }
    let loading = chart("line", ", loading: true");
    let shown = loading.page.snapshot().unwrap();
    let steps = &shown.display.drawing().unwrap().commands;
    let charts = steps
        .iter()
        .filter_map(|command| command.chart(shown.session, shown.layout).unwrap());
    assert_eq!((charts.count(), bones(&loading) > 16), (0, true));
    let place = |width: f64, size: (f64, f64)| {
        let label = Label {
            block: 0,
            width: size.0 - 2.,
            height: size.1 - 2.,
            ascent: 0.,
        };
        let drawing = StepFills::chart_error(frame(0., 0., width, 338.), label, 0);
        let word = drawing.list().text[0];
        (word.x, word.baseline)
    };
    assert_eq!(place(301., (60., 17.)), (120.5, 160.5));
    assert_eq!(place(301., (400., 18.)), (16.5, 160.5));
}

#[test]
fn the_plot_is_cut_beside_its_edge_points_and_above_its_top_line() {
    let charts = Charts::open(
        301.,
        338.,
        &format!("Chart(type: .line, x: [1, 2, 3, 4], series: {VIEWS})"),
    );
    assert_eq!(plot(&charts, 0).plot, frame(16., 40., 269., 263.));
    let clip = charts.drawn(0, |list| match list.layers[0] {
        Layer::Clip(clip) => clip,
        ref layer => panic!("{layer:?}"),
    });
    assert_eq!(clip, frame(0., 39., 301., 265.));
}

#[test]
fn the_button_back_is_a_pill_with_the_ink_of_its_style() {
    for (style, token, pill) in [
        ("", "text", true),
        (", style: .glass", "text", true),
        (", style: .classic", "accent", false),
    ] {
        let charts = Charts::open(
            332.,
            275.,
            &format!("Chart(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, zoomed: true{style})"),
        );
        let words = write(&charts, 0, |_| Label {
            block: 0,
            width: 53.,
            height: 11.,
            ascent: 8.,
        });
        let button = words.iter().find(|word| word.text == "‹ Zoom Out").unwrap();
        let ink = charts.part(0, |_, shown, _| shown.layout.theme.token(token));
        let ink = ink.map(|part| (part * 255.).round() as u32);
        assert_eq!(
            button.color,
            ink[0] << 24 | ink[1] << 16 | ink[2] << 8 | ink[3],
            "{style}"
        );
        assert_eq!(
            (button.size, button.weight, button.x, button.y),
            (12., 600., 22.5, 13.5),
            "{style}"
        );
        let label = |_: &str, _: f32, _: f32| {
            Ok(Label {
                block: 0,
                width: 53.,
                height: 11.,
                ascent: 8.,
            })
        };
        let shape = charts.part(0, |source, shown, place| {
            let drawing = StepFills::step_chart(source, shown, place, label)
                .unwrap()
                .unwrap();
            drawing
                .list()
                .quads
                .iter()
                .find(|quad| quad.shape.radii == [13.; 4])
                .map(|quad| quad.shape.frame)
        });
        assert_eq!(shape, pill.then_some(frame(12., 7., 75., 26.)), "{style}");
    }
    let charts = Charts::open(
        200.,
        275.,
        &format!("Chart(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, title: \"Sales\")"),
    );
    let title = write(&charts, 0, |_| Label {
        block: 0,
        width: 53.,
        height: 13.,
        ascent: 10.,
    });
    let title = title.iter().find(|word| word.text == "Sales").unwrap();
    assert_eq!(
        (title.x, title.y, title.size, title.weight),
        (72.5, 11.5, 14., 700.)
    );
}

#[test]
fn a_title_of_the_page_stands_before_the_day_of_a_pie() {
    for (more, wanted) in [
        (", title: \"Sales\"", "Sales"),
        ("", "Thursday, 1 January 1970"),
    ] {
        let source = format!(
            r#"Chart(type: .percent, x: [0, 10, 20], series: [["id": "a", "name": "A", "values": [1, 2, 3]]], zoomToPie: true{more})"#
        );
        let mut charts = Charts::open(332., 275., &source);
        charts.click(at(16., 140.));
        assert!(charts.part(0, |source, _, _| source.shows_pie()));
        assert_eq!(plot(&charts, 0).title, wanted, "{more}");
    }
    assert_eq!(plot(&chart("pie", ", title: \"Sales\""), 0).title, "Sales");
    assert_eq!(plot(&chart("pie", ""), 0).title, "");
}

#[test]
fn bars_and_steps_begin_one_step_before_the_first_day() {
    for (kind, leading) in [
        ("line", 0.),
        ("area", 0.),
        ("stacked_area", 0.),
        ("percent", 0.),
        ("bars", 3.),
        ("stacked_bars", 3.),
        ("step", 3.),
    ] {
        let source = format!(
            "Chart(type: \"{kind}\", x: [36000, 46800, 57600], series: [[\"values\": [1, 2, 3]]])"
        );
        let dates = plot(&Charts::open(332., 275., &source), 0).horizontal;
        let place = |value: f64| 16. + 300. * (value - 10. + leading) / (6. + leading);
        assert!(!dates.is_empty(), "{kind}");
        for (x, date) in dates {
            let value: f64 = date.split(':').next().unwrap().parse().unwrap();
            assert!((x - place(value)).abs() < 1e-9, "{kind} {date} {x}");
        }
    }
}

#[test]
fn a_chosen_part_has_its_frame_its_handles_and_a_shade_on_both_sides() {
    let strip = |style: &str, more: &str| {
        let charts = Charts::open(
            232.,
            48.,
            &format!(
                "ChartPreview(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, range: [0.25, 0.75], style: .{style}{more})"
            ),
        );
        let track = charts.part(0, |_, shown, _| shown.layout.theme.token("track"));
        let drawing = strip(&charts, 0);
        let list = drawing.list();
        (list.quads.to_vec(), list.shadows.to_vec(), track)
    };
    for (style, shade) in [("glass", 0.64), ("classic", 0.4)] {
        let (quads, shadows, track) = strip(style, "");
        let [left, right, chosen, first, last] = quads[..] else {
            panic!("{quads:?}")
        };
        assert_eq!(
            (left.shape.frame, right.shape.frame),
            (frame(16., 1., 60., 46.), frame(156., 1., 60., 46.)),
            "{style}"
        );
        let [r, g, b] = [0, 1, 2].map(|at| (track[at] * 255.).round() as u32);
        assert_eq!(
            left.color,
            r << 24 | g << 16 | b << 8 | (shade * 255_f64).round() as u32,
            "{style}"
        );
        assert_eq!(
            (chosen.shape.frame, chosen.border),
            (frame(66., 1., 100., 46.), 1.5),
            "{style}"
        );
        let look = (first.shape.radii[0], first.border, shadows.len());
        if style == "glass" {
            assert_eq!(
                (first.shape.frame, last.shape.frame),
                (frame(70., 5., 8., 38.), frame(154., 5., 8., 38.))
            );
            assert_eq!(
                (look, first.border_color, shadows[0].color),
                ((4., 0.5, 2), 0x0000001a, 0x0000002e)
            );
        } else {
            assert_eq!(
                (first.shape.frame, last.shape.frame),
                (frame(70., 16., 2., 16.), frame(160., 16., 2., 16.))
            );
            assert_eq!(look, (1., 0., 0));
        }
    }
    let surface = Surface {
        viewport: Size {
            width: 232.,
            height: 48.,
        },
        dark: true,
        ..Surface::default()
    };
    let charts = Charts::open_on(
        surface,
        &format!("ChartPreview(type: .line, x: [1, 2, 3, 4], series: {VIEWS}, style: .glass)"),
    );
    let drawing = self::strip(&charts, 0);
    let (handle, shadow) = (drawing.list().quads[3], drawing.list().shadows[0]);
    assert_eq!(
        (handle.border_color, shadow.color),
        (0xffffff33, 0x00000059)
    );
}

#[test]
fn lines_fade_with_their_weight_and_filled_kinds_stay_opaque() {
    for (kind, fades) in [
        ("line", true),
        ("area", true),
        ("step", true),
        ("bars", false),
        ("stacked_bars", false),
        ("stacked_area", false),
        ("percent", false),
    ] {
        let mut charts = Charts::open(
            332.,
            275.,
            &format!(
                "state visible = [\"a\", \"b\"]\nChart(type: \"{kind}\", x: [1, 2, 3, 4], series: {VIEWS}, visible: visible)"
            ),
        );
        charts.set(0, Input::List(&[Input::Text("a")]));
        charts.wait(0.02);
        charts.wait(0.05);
        let weight = charts.part(0, |source, _, _| source.motion.unwrap().weights[1]);
        assert!(weight > 0. && weight < 1., "{kind} {weight}");
        let inks = charts.drawn(0, |list| {
            let paths = list.paths.iter().map(|path| (path.color, path.gradient));
            let quads = list.quads.iter().map(|quad| (quad.color, None));
            let shares = paths.chain(quads).filter(|ink| ink.0 >> 8 == 0xf34c44);
            shares
                .map(|(color, fill)| {
                    let stops = fill.map(|fill| fill.stops.slice(list.stops).unwrap()[0].color);
                    (color & 255, stops.map(|stop| stop & 255))
                })
                .collect::<Vec<_>>()
        });
        let alpha = (255. * weight).round() as u32;
        let wanted = if fades { alpha } else { 255 };
        assert!(!inks.is_empty(), "{kind}");
        assert!(
            inks.iter().all(|ink| ink.0 == wanted),
            "{kind} {weight} {inks:?}"
        );
        let fills: Vec<_> = inks.iter().filter_map(|ink| ink.1).collect();
        assert_eq!(fills.len(), usize::from(kind == "area"), "{kind}");
        assert!(
            fills
                .iter()
                .all(|&fill| fill > 0 && f64::from(fill) <= (0.28 * f64::from(alpha)).round())
        );
    }
}

#[test]
fn area_fills_lie_below_all_lines() {
    let charts = Charts::open(
        240.,
        160.,
        r##"Chart(type: "area", x: [1704067200, 1704153600, 1704240000, 1704326400], header: false, animated: false,
    series: [["id": "a", "color": "#00FF00", "values": [53, 53, 53, 53]], ["id": "b", "color": "#FF0000", "values": [100, 100, 100, 100]]])"##,
    );
    let filled: Vec<_> = charts.drawn(0, |list| {
        let paths = list.commands.iter().filter_map(|command| match *command {
            loom_render::list::Command::Path(index) => Some(list.paths[index as usize]),
            _ => None,
        });
        paths.map(|path| (matches!(path.style, PathStyle::Fill { .. }), path.color)).collect()
    });
    let fills = filled.iter().filter(|path| path.0).count();
    assert!(fills >= 2 && filled.len() >= fills + 2, "{filled:?}");
    assert!(filled[..fills].iter().all(|path| path.0), "{filled:?}");
    assert_eq!(filled[fills - 1], (true, 0x00ff_00ff), "the fill of the first series lies over the others: {filled:?}");
    assert!(filled[fills..].contains(&(false, 0x00ff_00ff)), "{filled:?}");
}
