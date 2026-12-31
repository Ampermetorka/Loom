use super::*;

const FIRST: [f64; 3] = [1., 2., 3.];
const SECOND: [f64; 3] = [40., 20., 30.];
const SUMS: [f64; 3] = [41., 22., 33.];
const NONE: [f64; 3] = [0.; 3];
const WHOLE: [f64; 2] = [0., 100.];

#[derive(Clone)]
struct Inputs {
    width: f64,
    height: f64,
    scale: f64,
    dark: bool,
    kind: &'static str,
    rows: Vec<Vec<i64>>,
    dual: bool,
    visible: Vec<bool>,
}

fn inputs(kind: &'static str) -> Inputs {
    Inputs {
        width: 300.,
        height: 46.,
        scale: 2.,
        dark: false,
        kind,
        rows: vec![vec![1, 2, 3], vec![40, 20, 30]],
        dual: false,
        visible: vec![true, true],
    }
}

impl Inputs {
    fn surface(&self) -> Surface {
        Surface {
            viewport: Size {
                width: self.width + 32.,
                height: self.height + 2.,
            },
            grid: Grid {
                factor: 1.,
                backing: self.scale,
            },
            dark: self.dark,
            ..Surface::default()
        }
    }

    fn series(&self) -> String {
        let rows = self.rows.iter().enumerate();
        let rows = rows.map(|(id, values)| format!(r#"["id": "{id}", "values": {values:?}]"#));
        format!("[{}]", rows.collect::<Vec<_>>().join(", "))
    }

    fn days(&self) -> Vec<i64> {
        (0..self.rows.first().map_or(0, |row| row.len() as i64)).collect()
    }

    fn open_with(&self, more: &str) -> Charts {
        let Self {
            kind,
            dual,
            visible,
            ..
        } = self;
        let source = format!(
            r#"state kind = "{kind}"
state series = {}
state x = {:?}
state dual = {dual}
state visible = {visible:?}
ChartPreview(type: kind, x: x, series: series, dualAxis: dual, visible: visible{more})"#,
            self.series(),
            self.days()
        );
        Charts::open_on(self.surface(), &source)
    }

    fn open(&self) -> Charts {
        self.open_with("")
    }

    fn give(&self, charts: &mut Charts) {
        let list = |values: &[i64]| values.iter().copied().map(Input::Int).collect::<Vec<_>>();
        let ids: Vec<_> = (0..self.rows.len()).map(|id| id.to_string()).collect();
        let values: Vec<_> = self.rows.iter().map(|row| list(row)).collect();
        let days = list(&self.days());
        let rows: Vec<_> = ids
            .iter()
            .zip(&values)
            .map(|(id, values)| [("id", Input::Text(id)), ("values", Input::List(values))])
            .collect();
        let rows: Vec<_> = rows.iter().map(|row| Input::Record(row)).collect();
        let visible: Vec<_> = self.visible.iter().copied().map(Input::Bool).collect();
        charts.surface = Surface {
            now: charts.surface.now,
            accessibility: true,
            ..self.surface()
        };
        for (slot, value) in [
            Input::Text(self.kind),
            Input::List(&rows),
            Input::List(&days),
            Input::Bool(self.dual),
            Input::List(&visible),
        ]
        .into_iter()
        .enumerate()
        {
            charts.set(slot as u32, value);
        }
        charts.settle();
    }
}

fn picture(charts: &Charts) -> Option<String> {
    charts.part(0, |source, shown, frame| {
        let drawing = StepFills::step_preview(source, shown, frame).unwrap()?;
        Some(format!("{:?}", drawing.list()))
    })
}

fn plots(charts: &Charts) -> bool {
    charts.part(0, |source, shown, frame| {
        let drawing = StepFills::step_preview(source, shown, frame).unwrap();
        drawing.is_some_and(|drawing| !drawing.list().paths.is_empty())
    })
}

type Shapes = Vec<(usize, Vec<[f64; 2]>)>;

fn round(value: f64) -> f64 {
    (value * 1e9).round() / 1e9
}

fn miniature(charts: &Charts, index: usize) -> (&'static str, Shapes) {
    charts.part(index, |source, shown, place| {
        let area = frame(
            place.x + 16.,
            place.y + 1.,
            place.width - 32.,
            place.height - 2.,
        );
        let scale = shown.layout.layout.scale.max(1.);
        let drawing = source.stroke_preview(area, scale, false).unwrap().unwrap();
        let paths = [("lines", &drawing.strokes), ("bands", &drawing.bands)];
        let mut shapes: Vec<(_, Shapes)> = Vec::new();
        for (name, paths) in paths {
            let paths = paths.iter().map(|(series, points)| {
                let points = points.iter().map(|point| [round(point.x), round(point.y)]);
                (*series, points.collect())
            });
            shapes.push((name, paths.collect()));
        }
        let bars = drawing.bars.iter().map(|(series, bars)| {
            let sides = bars
                .iter()
                .flat_map(|bar| [bar.y, bar.y + bar.height].map(|y| [round(bar.x), round(y)]));
            (*series, sides.collect())
        });
        shapes.push(("bars", bars.collect()));
        shapes.retain(|(_, shapes)| !shapes.is_empty());
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        shapes.remove(0)
    })
}

fn spot(x: f64, value: f64, [lower, upper]: [f64; 2]) -> [f64; 2] {
    [x, round(46. * (1. - (value - lower) / (upper - lower)))]
}

fn line(values: [f64; 3], scale: [f64; 2]) -> Vec<[f64; 2]> {
    let xs = [0., 150., 300.];
    [0, 1, 2].map(|at| spot(xs[at], values[at], scale)).into()
}

fn steps(values: [f64; 3], scale: [f64; 2]) -> Vec<[f64; 2]> {
    let xs = [0., 100., 200., 300.];
    [0, 1, 2]
        .map(|at| [xs[at], xs[at + 1]].map(|x| spot(x, values[at], scale)))
        .concat()
}

fn band(below: [f64; 3], above: [f64; 3], scale: [f64; 2]) -> Vec<[f64; 2]> {
    let back = line(below, scale).into_iter().rev();
    line(above, scale).into_iter().chain(back).collect()
}

fn bars(below: [f64; 3], above: [f64; 3], scale: [f64; 2]) -> Vec<[f64; 2]> {
    let xs = [0., 100., 200.];
    [0, 1, 2]
        .map(|at| [above[at], below[at]].map(|value| spot(xs[at], value, scale)))
        .concat()
}

fn two(first: Vec<[f64; 2]>, second: Vec<[f64; 2]>) -> Shapes {
    vec![(0, first), (1, second)]
}

#[test]
fn each_kind_has_its_miniature() {
    let all = [0., 41.];
    let shares = [0, 1, 2].map(|at| FIRST[at] / SUMS[at] * 100.);
    let lines = |scale| ("lines", two(line(FIRST, scale), line(SECOND, scale)));
    let stacks = ("bars", two(bars(NONE, FIRST, all), bars(FIRST, SUMS, all)));
    let percent = (
        "bands",
        two(band(NONE, shares, WHOLE), band(shares, [100.; 3], WHOLE)),
    );
    let step = [0., 40.];
    for (kind, wanted) in [
        ("line", lines([1., 40.])),
        ("area", lines([0., 40.])),
        (
            "stacked_area",
            ("bands", two(band(NONE, FIRST, all), band(FIRST, SUMS, all))),
        ),
        ("bars", stacks.clone()),
        ("stacked_bars", stacks),
        ("percent", percent.clone()),
        (
            "step",
            ("lines", two(steps(FIRST, step), steps(SECOND, step))),
        ),
        ("pie", percent),
    ] {
        assert_eq!(miniature(&inputs(kind).open(), 0), wanted, "{kind}");
    }
}

#[test]
fn a_chart_opened_as_a_pie_shows_bars() {
    let opened = |series: &str| {
        let mut charts = Charts::open(
            332.,
            320.,
            &format!(
                "VStack {{\nChart(type: .percent, x: [0, 1, 2], series: {series}, zoomToPie: true).frame(height: 250)\nChartPreview(type: .percent, x: [0, 1, 2], series: {series}).frame(height: 48)\n}}"
            ),
        );
        let top = charts.part(0, |_, _, frame| frame.y);
        charts.click(at(166., top + 150.));
        miniature(&charts, 1)
    };
    let all = [0., 41.];
    assert_eq!(
        opened(&inputs("percent").series()),
        ("bars", two(bars(NONE, FIRST, all), bars(FIRST, SUMS, all)))
    );
    let one = ("bars", vec![(0, bars(NONE, FIRST, [0., 3.]))]);
    assert_eq!(opened(r#"[["id": "0", "values": [1, 2, 3]]]"#), one);
    let single = Inputs {
        rows: vec![vec![1, 2, 3]],
        visible: vec![],
        ..inputs("bars")
    };
    assert_eq!(miniature(&single.open(), 0), one);
}

#[test]
fn a_hidden_series_is_neither_drawn_nor_measured() {
    let seen = |kind, visible: &[bool]| {
        let inputs = Inputs {
            visible: visible.into(),
            ..inputs(kind)
        };
        miniature(&inputs.open(), 0)
    };
    assert_eq!(
        seen("line", &[true, false]),
        ("lines", vec![(0, line(FIRST, [1., 3.]))])
    );
    assert_eq!(
        seen("bars", &[false, true]),
        ("bars", vec![(1, bars(NONE, SECOND, [0., 40.]))])
    );
    assert_eq!(
        seen("line", &[false]),
        ("lines", vec![(1, line(SECOND, [20., 40.]))])
    );
    let three = Inputs {
        rows: vec![vec![1, 2, 3], vec![40, 20, 30], vec![3, 2, 1]],
        visible: vec![true, false],
        ..inputs("pie")
    };
    let shares = [25., 50., 75.];
    let (low, high) = (band(NONE, shares, WHOLE), band(shares, [100.; 3], WHOLE));
    assert_eq!(
        miniature(&three.open(), 0),
        ("bands", vec![(0, low), (2, high)])
    );
}

#[test]
fn two_axes_have_two_scales() {
    let seen = |kind| {
        let inputs = Inputs {
            dual: true,
            ..inputs(kind)
        };
        miniature(&inputs.open(), 0)
    };
    assert_eq!(
        seen("line"),
        (
            "lines",
            two(line(FIRST, [1., 3.]), line(SECOND, [20., 40.]))
        )
    );
    assert_eq!(
        seen("step"),
        (
            "lines",
            two(steps(FIRST, [0., 3.]), steps(SECOND, [0., 40.]))
        )
    );
}

#[test]
fn a_chosen_part_does_not_cut_the_strip() {
    let inputs = Inputs {
        scale: 1.5,
        ..inputs("line")
    };
    let charts = inputs.open_with(", range: [0.25, 0.75]");
    let scale = [1., 40.];
    assert_eq!(
        miniature(&charts, 0),
        ("lines", two(line(FIRST, scale), line(SECOND, scale)))
    );
    charts.part(0, |source, shown, _| {
        assert_eq!(shown.layout.layout.scale, 1.5);
        let range = source.target_range().unwrap();
        assert_eq!([range.lower, range.upper], [0.25, 0.75]);
    });
}

#[test]
fn every_change_is_drawn() {
    let changes: [fn(&mut Inputs); 9] = [
        |inputs| inputs.width = 301.,
        |inputs| inputs.height = 47.,
        |inputs| inputs.rows = vec![vec![7, 8, 9], vec![40, 20, 30]],
        |inputs| inputs.kind = "area",
        |inputs| inputs.dual = true,
        |inputs| inputs.visible = vec![true, false],
        |inputs| inputs.dark = true,
        |inputs| inputs.rows = vec![vec![1, 2, 3, 4], vec![40, 20, 30, 10]],
        |inputs| {
            inputs.rows = vec![vec![1, 2, 3, 4], vec![40, 20, 30, 10], vec![5, 6, 7, 8]];
        },
    ];
    let mut inputs = inputs("line");
    let mut charts = inputs.open();
    for (index, change) in changes.iter().enumerate() {
        let before = picture(&charts);
        change(&mut inputs);
        inputs.give(&mut charts);
        let now = picture(&charts);
        assert_eq!(now, picture(&inputs.open()), "change {index}");
        assert_ne!(now, before, "change {index}");
    }
    let before = picture(&charts);
    inputs.scale = 1.;
    inputs.give(&mut charts);
    assert_eq!(picture(&charts), before);
    charts.set(2, Input::List(&[3, 2, 1, 0].map(Input::Int)));
    charts.settle();
    inputs.rows.iter_mut().for_each(|row| row.reverse());
    assert_eq!(picture(&charts), picture(&inputs.open()));
    assert_ne!(picture(&charts), before);
}

#[test]
fn a_strip_without_data_or_room_has_no_plot_until_it_has_them() {
    let changes: [fn(&mut Inputs); 3] = [
        |inputs| inputs.rows = vec![],
        |inputs| inputs.width = 1.,
        |inputs| inputs.height = 1.,
    ];
    let whole = inputs("line");
    for (index, change) in changes.iter().enumerate() {
        let mut charts = whole.open();
        let before = picture(&charts);
        assert!(plots(&charts));
        let mut inputs = whole.clone();
        change(&mut inputs);
        inputs.give(&mut charts);
        assert!(!plots(&charts), "change {index}");
        whole.give(&mut charts);
        assert_eq!(picture(&charts), before, "change {index}");
    }
    for (width, height, rows, drawn) in [
        (1.5, 1.5, 2, true),
        (100., 40., 0, false),
        (1., 40., 2, false),
        (100., 40., 2, true),
    ] {
        let mut inputs = Inputs {
            width,
            height,
            ..inputs("line")
        };
        inputs.rows.truncate(rows);
        assert_eq!(plots(&inputs.open()), drawn, "{width} {height} {rows}");
    }
}

#[test]
fn glass_handles_have_a_border_and_a_shadow_and_flat_ones_have_none() {
    for (style, dark, wanted, shadow) in [
        ("glass", true, (4., 0.5, 0xffffff33), Some(0x00000059)),
        ("glass", false, (4., 0.5, 0x0000001a), Some(0x0000002e)),
        ("classic", false, (1., 0., 0), None),
    ] {
        let inputs = Inputs {
            dark,
            ..inputs("line")
        };
        let charts = inputs.open_with(&format!(", style: .{style}"));
        charts.part(0, |source, shown, frame| {
            let drawing = StepFills::step_preview(source, shown, frame)
                .unwrap()
                .unwrap();
            let list = drawing.list();
            for handle in &list.quads[3..] {
                let look = (handle.shape.radii[0], handle.border, handle.border_color);
                assert_eq!(look, wanted, "{style} {dark}");
            }
            assert_eq!(list.quads.len(), 5);
            let shadows: Vec<_> = list.shadows.iter().map(|shadow| shadow.color).collect();
            let two: Vec<_> = shadow.into_iter().flat_map(|color| [color; 2]).collect();
            assert_eq!(shadows, two, "{style} {dark}");
        });
    }
}

#[test]
fn a_grouped_bar_preview_fits_the_visible_stack() {
    let seen = |kind, visible: &[bool]| {
        let inputs = Inputs {
            rows: vec![vec![10, 50, 20], vec![20, 40, 10], vec![30, 25, 30]],
            visible: visible.into(),
            ..inputs(kind)
        };
        miniature(&inputs.open(), 0)
    };
    let (all, filtered) = ([true; 3], [true, false, true]);
    for visible in [all, filtered] {
        assert_eq!(seen("bars", &visible), seen("stacked_bars", &visible), "{visible:?}");
    }
    assert_ne!(seen("bars", &filtered), seen("bars", &all));
}
