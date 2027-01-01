#![forbid(unsafe_code)]
use std::sync::Arc;

use loom_runtime::{
    access::{AccessHost, OfferedAction, Role, offered_actions},
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
    },
    environment::{Environment, Translations},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{AccessAction, Page, Surface},
    session::{Event, Input},
};

const BOUND: &str = include_str!("fixtures/chart-input.txt");
const FREE: &str = include_str!("fixtures/chart-input-free.txt");
const KIND: usize = 2;
const OPTIONS: usize = 3;
const RANGE: usize = 4;
const VISIBLE: usize = 5;
const BUSY: usize = 6;
const PERIODS: [&str; 3] = ["Shorter Period", "Longer Period", "Reset Range"];

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn segment_width(&mut self, label: &str, _: f32) -> Option<f64> {
        Some(label.chars().count() as f64 * 8.)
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
    fn open(source: &str) -> Self {
        Self::open_in(source, &[])
    }

    fn open_in(source: &str, names: &[(&str, &str)]) -> Self {
        let hex = source.trim_end();
        let data: Vec<_> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let viewport = Size { width: 400., height: 340. };
        let surface = Surface { viewport, accessibility: true, ..Surface::default() };
        let environment = Environment::default().with_translations(Arc::new(Translations::new(names.iter().copied()).unwrap()));
        let page = Page::open_owned_with_environment(&data, Trust::App, &[], &[], environment, surface, &mut Host).unwrap();
        Self { page, surface }
    }

    fn set(&mut self, slot: usize, value: Input<'_>) {
        self.page.step(&[Event::Set(SlotId(slot as u32), value)], &[], self.surface, &mut Host).unwrap();
    }

    fn row(&self, role: Role) -> usize {
        self.page.snapshot().unwrap().access.iter().position(|node| node.role == role).unwrap()
    }

    fn said(&self, role: Role) -> String {
        let row = &self.page.snapshot().unwrap().access[self.row(role)];
        format!("{}: {}", row.label, row.value.as_deref().unwrap_or_default())
    }

    fn offered(&self, role: Role) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let offered = offered_actions(shown.session, shown.layout, shown.access[self.row(role)].instance).unwrap();
        for (at, OfferedAction { action, .. }) in offered.iter().enumerate() {
            assert_eq!(*action, AccessAction::Chart(at as u32));
        }
        offered.into_iter().map(|offered| offered.name).collect()
    }

    fn act(&mut self, role: Role, index: u32) -> bool {
        let revision = self.page.snapshot().unwrap().revision;
        let row = self.row(role) as u32;
        self.page.accessibility_action(revision, row, AccessAction::Chart(index), Tap::default(), &mut Host).unwrap()
    }

    fn range(&self) -> [f64; 2] {
        let shown = self.page.snapshot().unwrap();
        let values = shown.session.values();
        let Value::List(range) = shown.session.state()[RANGE] else { panic!() };
        let bounds: Vec<_> = values.list(range).unwrap().iter().map(|&bound| values.double(bound).unwrap()).collect();
        [bounds[0], bounds[1]]
    }

    fn visible(&self) -> Vec<String> {
        let shown = self.page.snapshot().unwrap();
        let values = shown.session.values();
        let Value::List(ids) = shown.session.state()[VISIBLE] else { panic!() };
        values.list(ids).unwrap().iter().map(|&id| values.text(id).unwrap()).collect()
    }
}

#[test]
fn a_chart_is_told_with_its_kind_and_the_number_of_its_series() {
    let mut charts = Charts::open(BOUND);
    assert_eq!(charts.said(Role::Image), "Chart: line, 2 series");
    assert!(charts.offered(Role::Image).is_empty());
    charts.set(KIND, Input::Text("stacked_bars"));
    charts.set(OPTIONS, Input::Record(&[("title", Input::Text("Growth"))]));
    assert_eq!(charts.said(Role::Image), "Growth: stackedBars, 2 series");
    for (key, value, said) in [("loading", Input::Bool(true), "Loading"), ("error", Input::Text("No data"), "No data")] {
        charts.set(OPTIONS, Input::Record(&[(key, value)]));
        assert_eq!(charts.said(Role::Image), format!("Chart: {said}"));
    }
}

#[test]
fn a_loading_chart_is_told_in_the_readers_language() {
    let mut charts = Charts::open_in(BOUND, &[("VoiceOver.Common.Loading", "Lädt")]);
    charts.set(OPTIONS, Input::Record(&[("loading", Input::Bool(true))]));
    assert_eq!(charts.said(Role::Image), "Chart: Lädt");
}

#[test]
fn the_range_is_made_shorter_longer_and_whole() {
    let mut charts = Charts::open(BOUND);
    assert_eq!(charts.offered(Role::Slider), PERIODS);
    let near = |range: [f64; 2], wanted: [f64; 2]| range.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-9);
    for (index, wanted, said) in [
        (0, [0.15, 0.85], "15%–85%"),
        (0, [0.255, 0.745], "26%–74%"),
        (1, [0.15, 0.85], "15%–85%"),
        (2, [0., 1.], "0%–100%"),
    ] {
        assert!(charts.act(Role::Slider, index));
        assert!(near(charts.range(), wanted), "{:?}", charts.range());
        assert_eq!(charts.said(Role::Slider), format!("Chart range: {said}"));
    }
    assert!(!charts.act(Role::Slider, 3));
    charts.set(RANGE, Input::List(&[Input::Double(0.5), Input::Double(0.5)]));
    assert_eq!(charts.said(Role::Slider), "Chart range: 50%–60%");
}

#[test]
fn the_spoken_preview_uses_the_same_minimum_period_as_the_drawn_chart() {
    let mut charts = Charts::open(BOUND);
    for (low, high, period) in [(0.98, 1., "90%–100%"), (0.5, 0.5, "50%–60%"), (0.2, 0.8, "20%–80%")] {
        charts.set(RANGE, Input::List(&[Input::Double(low), Input::Double(high)]));
        assert_eq!(charts.said(Role::Slider), format!("Chart range: {period}"));
        let rows = charts.page.spoken_nodes(&Host).unwrap();
        let preview = rows.iter().find(|row| row.role == Role::Slider).unwrap();
        assert_eq!(preview.value.as_deref(), Some(period));
    }
}

#[test]
fn a_zoomed_pie_is_stepped_by_pages_in_the_readers_language() {
    let mut charts = Charts::open_in(BOUND, &[("VoiceOver.Common.Next", "Weiter")]);
    charts.set(OPTIONS, Input::Record(&[("zoomToPie", Input::Bool(true))]));
    charts.set(KIND, Input::Text("percent"));
    assert_eq!(charts.offered(Role::Slider), PERIODS);
    let input = TimedInput { time: 0., event: Touch::ClickPress { point: Point { x: 200., y: 100. }, clicks: 1 } };
    let release = TimedInput { time: 0., event: Touch::Release { point: Point { x: 200., y: 100. }, window_local: None, cancelled: false } };
    charts.page.step_inputs(&[], &[input, release], charts.surface, &mut Host, |_, _, _| Tap::default()).unwrap();
    assert_eq!(charts.offered(Role::Slider), ["Previous", "Weiter"]);
    let shown = charts.said(Role::Slider);
    assert!(charts.act(Role::Slider, 1));
    assert_ne!(charts.said(Role::Slider), shown);
    assert!(charts.act(Role::Slider, 0));
    assert_eq!(charts.said(Role::Slider), shown);
    assert!(!charts.act(Role::Slider, 2));
}

#[test]
fn the_legend_tells_the_shown_series_and_hides_all_but_the_last() {
    let mut charts = Charts::open(BOUND);
    assert_eq!(charts.offered(Role::Group), ["Joined", "Left"]);
    assert_eq!(charts.said(Role::Group), "Chart series: Joined, Left");
    assert!(charts.act(Role::Group, 0));
    assert_eq!((charts.visible(), charts.said(Role::Group)), (vec!["y1".into()], "Chart series: Left".into()));
    let rows = charts.page.spoken_nodes(&Host).unwrap();
    assert_eq!(rows.iter().find(|row| row.role == Role::Group).unwrap().value.as_deref(), Some("Left"));
    assert!(!charts.act(Role::Group, 1));
    assert_eq!(charts.visible(), ["y1"]);
    assert_eq!(charts.offered(Role::Group), ["Joined", "Left"]);
    assert!(charts.act(Role::Group, 0));
    assert_eq!(charts.visible(), ["y0", "y1"]);
    assert!(!charts.act(Role::Group, 2) && !charts.act(Role::Image, 0));
}

#[test]
fn a_page_that_binds_nothing_keeps_the_choice_and_tells_it() {
    let mut charts = Charts::open(FREE);
    assert!(charts.act(Role::Slider, 0) && charts.act(Role::Group, 1));
    assert_eq!(charts.said(Role::Slider), "Chart range: 15%–85%");
    assert_eq!(charts.said(Role::Group), "Chart series: Joined");
    let rows = charts.page.spoken_nodes(&Host).unwrap();
    assert_eq!(rows.iter().find(|row| row.role == Role::Group).unwrap().value.as_deref(), Some("Joined"));
}

#[test]
fn a_range_chosen_with_the_pointer_is_told_too() {
    let mut charts = Charts::open(FREE);
    let input = TimedInput { time: 0., event: Touch::ClickPress { point: Point { x: 200., y: 274. }, clicks: 2 } };
    charts.act(Role::Slider, 0);
    charts.page.step_inputs(&[], &[input], charts.surface, &mut Host, |_, _, _| Tap::default()).unwrap();
    assert_eq!(charts.said(Role::Slider), "Chart range: 0%–100%");
}

#[test]
fn a_disabled_strip_offers_no_steps() {
    let mut charts = Charts::open(BOUND);
    charts.set(BUSY, Input::Bool(true));
    assert!(charts.offered(Role::Slider).is_empty());
    assert!(!charts.act(Role::Slider, 0));
    assert_eq!(charts.range(), [0., 1.]);
}
