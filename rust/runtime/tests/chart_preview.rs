#![forbid(unsafe_code)]
use loom_charts::{ChartKind, Shape, y_range};
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        batch::{Input as Touch, TimedInput},
    },
    display::{ChartMark, ChartPlot, ChartSource},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{Frame, SlotId, Trust},
    page::{Page, Surface},
    session::{Event, Input},
};

const PAGE: &str = include_str!("fixtures/chart-preview.txt");
const COUNT: SlotId = SlotId(0);
const KIND: SlotId = SlotId(1);
const VISIBLE: SlotId = SlotId(2);
const SMALL: Frame = Frame { x: 0., y: 0., width: 300., height: 46. };
const PLOT: Frame = Frame { x: 0., y: 0., width: 332., height: 250. };

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn segment_width(&mut self, label: &str, _: f32) -> Option<f64> {
        Some(label.chars().count() as f64 * 8.)
    }

    fn weighted_width(&mut self, text: &str, _: f32, _: &str) -> Option<f64> {
        Some(text.chars().count() as f64 * 8.)
    }

    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

struct Charts {
    page: Page<'static>,
    surface: Surface,
}

impl Charts {
    fn open(kind: &str, count: i64) -> Self {
        let hex = PAGE.trim_end();
        let data: Vec<_> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let viewport = Size { width: 332., height: 298. };
        let surface = Surface { viewport, accessibility: true, ..Surface::default() };
        let page = Page::open_owned(&data, Trust::App, &[], &[], surface, &mut Host).unwrap();
        let mut charts = Self { page, surface };
        charts.set(KIND, Input::Text(kind));
        charts.set(COUNT, Input::Int(count));
        charts
    }

    fn set(&mut self, slot: SlotId, value: Input<'_>) {
        self.page.step(&[Event::Set(slot, value)], &[], self.surface, &mut Host).unwrap();
    }

    fn touch(&mut self, event: Touch<'_>) {
        let input = TimedInput { time: self.surface.now, event };
        self.page.step_inputs(&[], &[input], self.surface, &mut Host, |_, _, _| Default::default()).unwrap();
    }

    fn click(&mut self, point: Point) {
        self.touch(Touch::ClickPress { point, clicks: 1 });
        self.touch(Touch::Release { point, window_local: None, cancelled: false });
        self.surface.now += 1.;
        self.page.step(&[], &[], self.surface, &mut Host).unwrap();
    }

    fn source<T>(&self, read: impl FnOnce(ChartSource<'_>) -> T) -> T {
        let shown = self.page.snapshot().unwrap();
        let scene = shown.display.drawing().unwrap();
        read(scene.commands.iter().find_map(|c| c.chart(shown.session, shown.layout).unwrap()).unwrap())
    }

    fn columns(&self, scale: f64) -> (usize, usize) {
        self.source(|chart| {
            let data = chart.data(1 << 20).unwrap();
            let selection = chart.selection(&data).unwrap();
            let mut plot = 0;
            ChartPlot::default()
                .draw(&data, ChartKind::StackedBars, &selection, PLOT, scale, |_, mark| {
                    if let ChartMark::Series(path) = mark
                        && path.series == 0
                        && let Shape::Bars { rects, .. } = path.shape
                    {
                        plot = rects.len();
                    }
                })
                .unwrap();
            let strip = chart.stroke_preview(SMALL, scale, false).unwrap().unwrap();
            (plot, strip.bars[0].1.len())
        })
    }

    fn strip(&self) -> (Vec<usize>, Vec<usize>, usize) {
        self.source(|chart| {
            let strip = chart.stroke_preview(SMALL, 1., false).unwrap().unwrap();
            let lines: Vec<_> = strip.bands.iter().chain(&strip.strokes).collect();
            let points = strip.bars.first().map_or_else(|| lines.first().map_or(0, |b| b.1.len()), |b| b.1.len());
            (strip.bars.iter().map(|b| b.0).collect(), lines.iter().map(|b| b.0).collect(), points)
        })
    }
}

#[test]
fn charts_draw_one_column_for_each_pixel_of_the_window() {
    let charts = Charts::open("stackedBars", 1000);
    for (scale, most) in [(1., 300), (2., 600), (3., 900)] {
        let (plot, strip) = charts.columns(scale);
        for count in [plot, strip] {
            assert!(count <= most + 1 && count > most / 3, "scale {scale}: {count}");
        }
    }
    assert!(charts.columns(2.).1 > charts.columns(1.).1);
}

#[test]
fn a_hidden_series_leaves_the_miniature() {
    let mut charts = Charts::open("line", 10);
    let scale = |charts: &Charts| {
        charts.source(|chart| {
            let data = chart.data(1 << 20).unwrap();
            let visible = chart.selection(&data).unwrap().visible;
            let weights: Vec<_> = visible.iter().map(|&v| f64::from(v)).collect();
            let (left, _) = y_range(&data, ChartKind::Line, &visible, Some(&weights), 0..data.len(), false).unwrap();
            (left.lower, left.upper)
        })
    };
    assert_eq!(charts.strip().1, [0, 1]);
    assert_eq!(scale(&charts), (1., 20.));
    charts.set(VISIBLE, Input::List(&[Input::Text("y0")]));
    assert_eq!(charts.strip().1, [0]);
    assert_eq!(scale(&charts), (1., 7.));
}

#[test]
fn the_miniature_of_a_pie_shows_the_days_around_it_and_then_all_again() {
    let mut charts = Charts::open("percent", 30);
    let (bars, bands, all) = charts.strip();
    assert!(bars.is_empty() && !bands.is_empty());
    assert_eq!(all, 60);
    charts.click(Point { x: 120., y: 120. });
    let (bars, bands, days) = charts.strip();
    assert!(!bars.is_empty() && bands.is_empty());
    assert!(days > 0 && days < 30, "{days}");
    charts.click(Point { x: 24., y: 20. });
    let (bars, bands, days) = charts.strip();
    assert!(bars.is_empty() && !bands.is_empty());
    assert_eq!(days, 60);
}

#[test]
fn a_preview_without_data_or_room_draws_nothing() {
    let mut charts = Charts::open("line", 10);
    let tiny = Frame { x: 0., y: 0., width: 1., height: 46. };
    assert!(charts.source(|chart| chart.stroke_preview(tiny, 1., false).unwrap().is_none()));
    assert!(charts.source(|chart| chart.stroke_preview(SMALL, 1., false).unwrap().is_some()));
    charts.set(COUNT, Input::Int(0));
    assert!(charts.source(|chart| chart.stroke_preview(SMALL, 1., false).unwrap().is_none()));
}

#[test]
fn no_tooltip_stands_when_no_series_is_shown() {
    let mut charts = Charts::open("line", 10);
    charts.set(VISIBLE, Input::List(&[Input::Bool(false), Input::Bool(false)]));
    charts.touch(Touch::Hover { point: Point { x: 150., y: 90. }, leave_local: None, content_changed: false });
    charts.source(|chart| {
        let overlay = chart.stroke_chart(PLOT, 2., false).unwrap().unwrap().overlay.unwrap();
        assert!(overlay.crosshair.is_some() && overlay.tooltip.is_none());
    });
}
