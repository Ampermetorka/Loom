use super::{
    ChartData, ChartKind, ChartMark, ChartPlot, ChartSelection, ChartSource, ChartStage, Value,
    Values, named, text,
};
use crate::model::Frame;
use crate::values::{Arena, Error, Result};
use loom_charts::{
    ChartOptions, ChartStrings, DateStyle, HitTest, PieCircle, Point, RangeTitle, Shape, TickLabel,
    Tooltip, VisualStyle, XFormat, XTicks, hit_pie, hit_test, range_title, resolved_x_format,
    vertical_ticks, x_label, x_tick_indices,
};

pub struct Sector {
    pub slice: loom_charts::PieSlice,
    pub angle: f64,
    pub series: usize,
    pub path: loom_vectors::path::Path,
    pub label: Option<(String, f64, [f64; 2])>,
}

impl Sector {
    fn new(area: Frame, slice: loom_charts::PieSlice, count: usize, pop: f64) -> Option<Self> {
        let radius = area.width.min(area.height) / 2.;
        let reach = radius - radius / 15.;
        let (start, end) = (slice.start_angle, slice.end_angle);
        let center = Point {
            x: area.x + area.width / 2.,
            y: area.y + area.height / 2.,
        };
        let place = PieCircle {
            center,
            radius,
            reach,
        }
        .place([start, end], slice.fraction, count, pop);
        let Point { x, y } = place.center;
        let path = super::super::outline::Traces::path(|pen| {
            pen.start([x, y]);
            pen.line([x + reach * start.cos(), y + reach * start.sin()]);
            super::super::infinite::sweep([x, y], reach, start, end, pen);
            pen.close();
        })?;
        let label = (place.font_size > 0.).then(|| {
            (
                format!("{}%", slice.percent),
                place.font_size,
                [place.label.x, place.label.y],
            )
        });
        Some(Self {
            slice,
            series: slice.series,
            angle: (start + end) / 2.,
            path,
            label,
        })
    }
}

pub struct ChartBullet {
    pub series: usize,
    pub frame: Frame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartTooltipInk {
    Text,
    SoftText,
    Secondary,
    Series(usize),
}

pub enum ChartTooltipMark {
    Text {
        text: String,
        bold: bool,
        ink: ChartTooltipInk,
        baseline: [f64; 2],
    },
    Currency {
        currency: String,
        ink: ChartTooltipInk,
        origin: [f64; 2],
    },
}

pub struct ChartTooltipPlan {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub corner_radius: f64,
    pub marks: Vec<ChartTooltipMark>,
}

pub struct ChartTooltipInfo {
    pub tooltip: Tooltip,
    pub title: String,
    pub anchor_x: f64,
    pub glass: bool,
}

impl ChartTooltipInfo {
    pub fn plan(
        &self,
        container_width: f64,
        scale: f64,
        text_width: impl FnMut(&str, bool) -> f64,
    ) -> ChartTooltipPlan {
        let drawing = loom_charts::TooltipDrawing::new(&self.tooltip, &self.title, self.glass, text_width);
        let origin_x = loom_charts::TooltipLayout::origin_x(
            self.anchor_x,
            drawing.layout.size.width,
            container_width,
        );
        let map_ink = |ink: loom_charts::Ink| match ink {
            loom_charts::Ink::Text => ChartTooltipInk::Text,
            loom_charts::Ink::SoftText => ChartTooltipInk::SoftText,
            loom_charts::Ink::Secondary => ChartTooltipInk::Secondary,
            loom_charts::Ink::Series(i) => ChartTooltipInk::Series(i),
        };
        let marks = drawing
            .marks
            .into_iter()
            .map(|mark| match mark {
                loom_charts::Mark::Text { text, bold, ink, baseline } => ChartTooltipMark::Text {
                    text,
                    bold,
                    ink: map_ink(ink),
                    baseline: [baseline.x, baseline.y],
                },
                loom_charts::Mark::Currency { currency, ink, origin } => ChartTooltipMark::Currency {
                    currency,
                    ink: map_ink(ink),
                    origin: [origin.x, origin.y],
                },
            })
            .collect();
        ChartTooltipPlan {
            x: (origin_x * scale).floor() / scale,
            width: drawing.layout.size.width,
            height: drawing.layout.size.height,
            corner_radius: drawing.layout.corner_radius,
            marks,
        }
    }
}

pub struct ChartOverlay {
    pub crosshair: Option<Frame>,
    pub bullets: Vec<ChartBullet>,
    pub tooltip: Option<ChartTooltipInfo>,
}

pub struct StepChart {
    pub sectors: Vec<Sector>,
    pub title: String,
    pub zoom: Option<(String, bool)>,
    pub plot: Frame,
    pub local_plot: Frame,
    pub colors: Vec<String>,
    pub bands: Vec<(usize, Vec<loom_charts::Point>)>,
    pub strokes: Vec<(usize, Vec<loom_charts::Point>)>,
    pub bars: Vec<(usize, Vec<loom_charts::Rect>)>,
    pub highlights: Vec<(usize, Vec<loom_charts::Rect>)>,
    pub dual_axis: bool,
    pub currency: String,
    pub horizontal: Vec<(f64, String)>,
    pub vertical: Vec<(f64, String, bool, Option<usize>)>,
    pub overlay: Option<ChartOverlay>,
}

struct Date {
    year: i64,
    month: &'static str,
    day: i64,
    weekday: &'static str,
    hour: i64,
    minute: i64,
}

impl Date {
    fn read(values: Values<'_>, seconds: f64) -> Option<Self> {
        let mut arena = Arena::default();
        let constants = values.constants;
        let parts = crate::builtins::format_host::finish(
            constants,
            &mut arena,
            81,
            &[Value::Double(seconds)],
            &[Value::Int(0)],
        )
        .ok()?;
        let values = Values {
            constants,
            arena: &arena,
        };
        let get = |key| values.integer(named(values, parts, key).ok()??);
        let months = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let weekdays = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        Some(Self {
            year: get("year")?,
            month: months.get((get("month")? - 1) as usize)?,
            day: get("day")?,
            weekday: weekdays.get((get("weekday")? - 1) as usize)?,
            hour: get("hour")?,
            minute: get("minute")?,
        })
    }

    fn format(&self, style: DateStyle) -> String {
        match style {
            DateStyle::Time => format!("{:02}:{:02}", self.hour, self.minute),
            DateStyle::MonthDay => format!("{} {}", self.day, &self.month[..3]),
            DateStyle::Medium => format!("{} {} {}", self.day, &self.month[..3], self.year),
            DateStyle::Full => format!(
                "{}, {} {} {}",
                self.weekday, self.day, self.month, self.year
            ),
        }
    }
}

fn number(value: f64, digits: usize, grouped: bool) -> String {
    let mut result = format!("{value:.precision$}", precision = digits.min(12));
    let mut index = result.find('.').unwrap_or(result.len());
    if index < result.len() {
        while result.ends_with('0') {
            result.pop();
        }
        if result.ends_with('.') {
            result.pop();
        }
    }
    if grouped {
        while index > 3 + usize::from(value < 0.) {
            index -= 3;
            result.insert(index, ' ');
        }
    }
    result
}

fn tick_text(label: TickLabel, digits: usize, grouped: bool) -> String {
    match label {
        TickLabel::Text(text) => text,
        TickLabel::Decimal { value, suffix } => number(value, digits, grouped) + suffix,
    }
}

impl ChartSource<'_> {
    pub(super) fn option_value(&self, key: &str) -> Result<Option<Value>> {
        let mut base = self.options;
        for _ in 0..crate::values::VALUE_DEPTH {
            if !matches!(base, Value::Record(_)) {
                break;
            }
            if let Some(value) = named(self.values, base, key)? {
                return Ok(Some(value));
            }
            base = named(self.values, base, "_base")?.unwrap_or(Value::Null);
        }
        Ok(None)
    }

    fn option(&self, key: &str) -> Result<Option<&str>> {
        text(self.values, self.option_value(key)?.unwrap_or(Value::Null))
    }

    fn glass(&self) -> Result<bool> {
        Ok(VisualStyle::parse(self.option("style")?.unwrap_or("")).is_glass())
    }

    fn chart_options(&self, settings: &super::ChartSettings, currency: &str, rate: Option<f64>) -> Result<ChartOptions> {
        let mut strings = ChartStrings::default();
        if let Some(record) = self.option_value("strings")? {
            let read = |key: &str, slot: &mut String| -> Result<()> {
                if let Some(value) = named(self.values, record, key)?
                    && let Some(raw) = text(self.values, value)?
                    && !raw.is_empty()
                {
                    *slot = raw.to_owned();
                }
                Ok(())
            };
            read("total", &mut strings.total)?;
            read("revenueTon", &mut strings.revenue_ton)?;
            read("revenueXtr", &mut strings.revenue_xtr)?;
            read("revenueUsd", &mut strings.revenue_usd)?;
        }
        Ok(ChartOptions {
            x_format: XFormat::parse(self.option("xFormat")?.unwrap_or("")),
            dual_axis: settings.dual_axis,
            zoomable: settings.zoomable,
            zoom_to_pie: settings.zoom_to_pie,
            currency: currency.to_owned(),
            rate: rate.unwrap_or(0.),
            strings,
        })
    }

    pub(crate) fn zoom_label(&self) -> Result<Option<(String, bool)>> {
        self.zoom_label_with_pie(self.pie_zoom.is_some())
    }

    pub(crate) fn zoom_label_with_pie(&self, shows_pie: bool) -> Result<Option<(String, bool)>> {
        let zoomed = self.option_value("zoomed")?.unwrap_or(Value::Null);
        if !shows_pie && !self.values.truth(zoomed)? {
            return Ok(None);
        }
        let strings = self.option_value("strings")?.unwrap_or(Value::Null);
        let label = named(self.values, strings, "zoomOut")?.unwrap_or(Value::Null);
        let label = text(self.values, label)?
            .filter(|s| !s.is_empty())
            .unwrap_or("Zoom Out");
        Ok(Some((format!("‹ {label}"), self.glass()?)))
    }

    pub fn area_fill_alpha(&self) -> Option<f64> {
        (self.kind == ChartKind::Area).then_some(loom_charts::PlotPlan::FILL_ALPHA)
    }

    pub fn mitered_stroke(&self) -> bool {
        self.kind == ChartKind::Step
    }

    pub fn uses_bar_grid(&self, dual_axis: bool) -> bool {
        matches!(
            self.kind,
            ChartKind::Bars | ChartKind::StackedBars | ChartKind::Percent
        ) || (self.kind == ChartKind::Step && !dual_axis)
    }

    pub(super) fn hovered_sample(
        &self,
        data: &ChartData,
        selection: &ChartSelection,
        plot: Frame,
    ) -> Option<usize> {
        let [x, y] = self.hovered?;
        if x < plot.x - 8. || x > plot.x + plot.width + 8. || y < plot.y || y > plot.y + plot.height
        {
            return None;
        }
        let hit = hit_test(
            data.x(),
            HitTest {
                range: selection.range,
                normalized_x: (x - plot.x) / plot.width,
                step_interval: data.step_interval(),
                midpoint: self.kind.is_bar() || self.kind == ChartKind::Step && selection.dual_axis,
                leading_interval: data.leading_interval(self.kind),
            },
        );
        hit.map(|hit| hit.index).filter(|index| *index < data.len())
    }

    pub fn step_chart(&self, bounds: Frame, scale: f64, dark: bool) -> Result<Option<StepChart>> {
        if self.kind != ChartKind::Step {
            return Ok(None);
        }
        self.stroke_chart(bounds, scale, dark)
    }

    pub(super) fn pie_day(
        &self,
        data: loom_charts::ChartData,
    ) -> (loom_charts::ChartData, Option<usize>) {
        let Some((window, range)) = &self.pie_zoom else {
            return (data, None);
        };
        let days = slice_data(&data, window.clone());
        let center = (range.lower + range.upper) * 0.5;
        let day = crate::controls::charts::PieZoom::paged_index(center, days.len());
        (days, Some(day))
    }

    pub(super) fn x_format(&self, data: &ChartData) -> Result<XFormat> {
        let format = XFormat::parse(self.option("xFormat")?.unwrap_or(""));
        Ok(resolved_x_format(format, data.x(), data.step_interval()))
    }

    pub(super) fn titled_days(
        &self,
        data: &ChartData,
        selection: &ChartSelection,
        format: XFormat,
        opened: Option<usize>,
    ) -> Result<Option<RangeTitle>> {
        if !selection.header || self.option("title")?.is_some_and(|title| !title.is_empty()) {
            return Ok(None);
        }
        if let Some(&day) = opened.and_then(|day| data.x().get(day)) {
            return Ok(Some(RangeTitle { from: day, to: day }));
        }
        let kind = if self.shows_pie() {
            ChartKind::Pie
        } else {
            self.kind
        };
        Ok(range_title(
            data.x(),
            selection.range,
            format,
            data.step_interval(),
            kind,
            selection.dual_axis,
        ))
    }

    pub(super) fn tick_days(
        &self,
        data: &ChartData,
        selection: &ChartSelection,
        format: XFormat,
        width: f64,
    ) -> Vec<usize> {
        let mut days = Vec::new();
        let plan = XTicks {
            plot_width: width,
            side_inset: 16.,
            format,
            step_interval: data.step_interval(),
            range: selection.range,
            kind: self.kind,
        };
        x_tick_indices(data.x(), plan, &mut days);
        days
    }

    fn date(&self, seconds: f64, style: DateStyle) -> String {
        if let Some(text) = self.labels.and_then(|labels| labels.date(seconds, style)) {
            return text.to_owned();
        }
        Date::read(self.values, seconds).map_or_else(String::new, |date| date.format(style))
    }

    fn pointed(&self, mut tooltip: Tooltip, currency: &str) -> Tooltip {
        if let Some(point) = self.labels.and_then(|labels| labels.point()) {
            for row in &mut tooltip.rows {
                if currency.is_empty() || !row.currency.is_empty() {
                    row.value = row.value.replace('.', point);
                }
            }
        }
        tooltip
    }

    pub fn stroke_chart(&self, bounds: Frame, scale: f64, dark: bool) -> Result<Option<StepChart>> {
        if bounds.width <= 32. {
            return Ok(None);
        }
        let full_data = self.data(1 << 20)?;
        let settings = self.settings()?;
        let selection = self.selection(&full_data)?;
        if selection.stage != ChartStage::Plot || full_data.is_empty() {
            return Ok(None);
        }
        let effective_kind = self.shown_kind();
        let (data, selected_pie) = self.pie_day(full_data);
        let format = self.x_format(&data)?;
        let mut title = self.option("title")?.unwrap_or("").to_owned();
        if !selection.header {
            title.clear();
        }
        if let Some(RangeTitle { from, to }) =
            self.titled_days(&data, &selection, format, selected_pie)?
        {
            let [first, last] = [from, to].map(|day| self.date(day, DateStyle::Medium));
            title = if first == last {
                self.date(from, DateStyle::Full)
            } else {
                format!("{first} - {last}")
            };
        }
        let colors = self.series_colors(dark)?;
        let mut bands = Vec::new();
        let mut strokes = Vec::new();
        let mut bars = Vec::new();
        let mut highlights = Vec::new();
        let mut pie_slices = Vec::new();
        let mut plot = Frame::default();
        let local_plot = self.plot_frame(Frame { x: 0., y: 0., ..bounds }, selection.header);
        let mut hovered = None;
        if effective_kind == ChartKind::Pie {
            plot = self.plot_frame(bounds, selection.header);
            pie_slices = selection.pie(&data, Some(&selection.weights), selected_pie);
        } else {
            hovered = self.hovered_sample(&data, &selection, local_plot);
            ChartPlot {
                shown: self.shown,
                hovered,
                ..Default::default()
            }
            .draw(&data, effective_kind, &selection, bounds, scale, |area, mark| {
                plot = area;
                if let ChartMark::Pie(slice) = mark {
                    pie_slices.push(slice);
                }
                if let ChartMark::Series(series) = mark {
                    match series.shape {
                        Shape::Line { points, .. } => strokes.push((series.series, points.to_vec())),
                        Shape::Band { points } => bands.push((series.series, points.to_vec())),
                        Shape::Bars { rects, highlight } => {
                            bars.push((series.series, rects.to_vec()));
                            highlights.extend(highlight.map(|rect| (series.series, vec![rect])));
                        }
                    }
                }
            })
            .map_err(|_| Error::InvalidReference)?;
        }
        if plot.width <= 0. {
            plot = self.plot_frame(bounds, selection.header);
        }
        let currency = self.option("currency")?.unwrap_or("");
        let rate = self
            .option_value("rate")?
            .and_then(|v| self.values.double(v))
            .filter(|r| r.is_finite() && *r > 0.);
        let chart_options = self.chart_options(&settings, currency, rate)?;
        let glass = self.glass()?;
        if effective_kind == ChartKind::Pie {
            let hovered_slice = self.hovered.and_then(|[hx, hy]| {
                let point = Point { x: hx - local_plot.x, y: hy - local_plot.y };
                let center = Point { x: plot.width / 2., y: plot.height / 2. };
                hit_pie(point, center, plot.width.min(plot.height) / 2., &pie_slices)
            });
            let slice_count = pie_slices.len();
            let mut sectors = Vec::with_capacity(slice_count);
            for (index, &slice) in pie_slices.iter().enumerate() {
                let pop = self.motion.and_then(|motion| motion.pops.get(slice.series)).copied()
                    .unwrap_or_else(|| f64::from(hovered_slice == Some(index)));
                if let Some(sector) = Sector::new(plot, slice, slice_count, pop) {
                    sectors.push(sector);
                }
            }
            let zoomed = settings.zoomed || self.zoomed_to_pie();
            let overlay = hovered_slice.and_then(|index| {
                let slice = pie_slices.get(index)?;
                let tooltip = Tooltip::pie(&data, &chart_options, zoomed, slice.series, slice.sum)?;
                Some(ChartOverlay {
                    crosshair: None,
                    bullets: Vec::new(),
                    tooltip: Some(ChartTooltipInfo {
                        tooltip: self.pointed(tooltip, currency),
                        title: String::new(),
                        anchor_x: plot.width / 4.,
                        glass,
                    }),
                })
            });
            return Ok(Some(StepChart {
                sectors,
                title,
                zoom: if selection.header {
                    self.zoom_label()?
                } else {
                    None
                },
                plot,
                local_plot,
                colors,
                bands,
                strokes,
                bars,
                highlights,
                dual_axis: selection.dual_axis,
                currency: currency.to_owned(),
                horizontal: Vec::new(),
                vertical: Vec::new(),
                overlay,
            }));
        }
        let mut chart = StepChart {
            sectors: Vec::new(),
            title,
            zoom: if selection.header {
                self.zoom_label()?
            } else {
                None
            },
            plot,
            local_plot,
            colors,
            bands,
            strokes,
            bars,
            highlights,
            dual_axis: selection.dual_axis,
            currency: currency.to_owned(),
            horizontal: Vec::new(),
            vertical: Vec::new(),
            overlay: None,
        };
        let start = data.x_min() - data.leading_interval(self.kind);
        let span = (data.x_max() - start).max(1e-9);
        let low = start + selection.range.lower * span;
        let width = (start + selection.range.upper * span - low).max(1e-9);
        for index in self.tick_days(&data, &selection, format, plot.width) {
            let x = data.x()[index];
            let label = x_label(x, format).text(|day, style| self.date(day, style));
            chart.horizontal.push((plot.x + (x - low) / width * plot.width, label));
        }
        let (left, right) = selection
            .y_range(&data, self.kind, None)
            .map_err(|_| Error::InvalidReference)?;
        let visible = std::array::from_fn(|i| selection.visible.get(i).copied().unwrap_or(true));
        let (left, right) = super::scale_motion::scales(
            left,
            right,
            plot.height,
            visible,
            self.kind == ChartKind::Percent,
        );
        let mut push_ticks = |ticks: loom_charts::YTicks, is_right: bool| {
            let index = usize::from(is_right);
            for tick in ticks.ticks {
                let decimal = matches!(tick.label, TickLabel::Decimal { .. });
                let mut label = tick_text(tick.label, ticks.fraction_digits, ticks.groups_digits);
                if decimal && let Some(point) = self.labels.and_then(|labels| labels.point()) {
                    label = label.replace('.', point);
                }
                let y = local_plot.y + plot.height - tick.normalized_y * plot.height;
                chart.vertical.push((
                    y,
                    label,
                    is_right,
                    (selection.dual_axis && index < chart.colors.len()).then_some(index),
                ));
            }
        };
        let shown_left = self.shown.map_or_else(|| left.range(), |range| range.left);
        let shown_right = right.map(|s| {
            self.shown
                .and_then(|range| range.right)
                .unwrap_or_else(|| s.range())
        });
        push_ticks(vertical_ticks(left, shown_left, currency, None), false);
        if !currency.is_empty() && rate.is_some() {
            push_ticks(vertical_ticks(left, shown_left, currency, rate), true);
        } else if let Some(s) = right {
            push_ticks(vertical_ticks(s, shown_right.unwrap_or_else(|| s.range()), "", None), true);
        }
        if let Some(index) = hovered {
            let end = data.x()[index];
            let vis_hi = start + selection.range.upper * span;
            let mut x_value = end;
            let mut visible_point = true;
            if self.kind == ChartKind::Step {
                let prev = if index == 0 { start } else { data.x()[index - 1] };
                if prev > vis_hi {
                    visible_point = false;
                } else if end < low
                    && (selection.dual_axis
                        || index + 1 >= data.len()
                        || low - end > data.x()[index + 1] - low)
                {
                    visible_point = false;
                } else {
                    let anchor = if selection.dual_axis { prev + (end - prev) * 0.5 } else { end };
                    x_value = anchor.clamp(low, vis_hi);
                }
            }
            if visible_point {
                let px = (x_value - low) / width * plot.width;
                let line_x = if self.kind == ChartKind::Step {
                    px.floor().min((plot.width - 1.).max(0.))
                } else {
                    px.floor()
                };
                let crosshair = (!self.kind.is_bar()).then_some(Frame {
                    x: line_x,
                    y: 0.,
                    width: 1.,
                    height: plot.height,
                });
                let mut bullets = Vec::new();
                if matches!(self.kind, ChartKind::Line | ChartKind::Area | ChartKind::Step) {
                    for (series_index, series) in data.series().iter().enumerate() {
                        if !selection.visible.get(series_index).copied().unwrap_or(true) {
                            continue;
                        }
                        let Some(&val) = series.values().get(index) else {
                            continue;
                        };
                        let y_range = if selection.dual_axis && series_index == 1 {
                            shown_right.unwrap_or(shown_left)
                        } else {
                            shown_left
                        };
                        let denom = (y_range.upper - y_range.lower).max(1e-9);
                        let py = plot.height - (val - y_range.lower) / denom * plot.height;
                        bullets.push(ChartBullet {
                            series: series_index,
                            frame: Frame {
                                x: px - 4.,
                                y: py - 4.,
                                width: 8.,
                                height: 8.,
                            },
                        });
                    }
                }
                let tooltip = Tooltip::new(
                    &data,
                    self.kind,
                    &chart_options,
                    &selection.visible,
                    settings.zoomed,
                    index,
                )
                .map(|tip| {
                    let title = tip.title.text(|day, style| self.date(day, style));
                    ChartTooltipInfo {
                        tooltip: self.pointed(tip, currency),
                        title,
                        anchor_x: local_plot.x + px,
                        glass,
                    }
                });
                chart.overlay = Some(ChartOverlay {
                    crosshair,
                    bullets,
                    tooltip,
                });
            }
        }
        Ok(Some(chart))
    }
}

fn slice_data(data: &loom_charts::ChartData, window: std::ops::Range<usize>) -> loom_charts::ChartData {
    let start = window.start.min(data.len());
    let end = window.end.min(data.len());
    let x = data.x()[start..end].to_vec();
    let series = data
        .series()
        .iter()
        .map(|s| {
            let s_start = start.min(s.values().len());
            let s_end = end.min(s.values().len());
            (s.name().to_owned(), s.values()[s_start..s_end].to_vec())
        })
        .collect();
    loom_charts::ChartData::from_samples(x, series)
}

pub struct StepPreview {
    pub colors: Vec<String>,
    pub bands: Vec<(usize, Vec<loom_charts::Point>)>,
    pub strokes: Vec<(usize, Vec<loom_charts::Point>)>,
    pub bars: Vec<(usize, Vec<loom_charts::Rect>)>,
    pub lower: f64,
    pub upper: f64,
    pub glass: bool,
}

pub struct LegendChip {
    pub title: String,
    pub color: String,
    pub active: bool,
    pub shift: f64,
}

pub struct ChartLegend {
    pub chips: Vec<LegendChip>,
    pub glass: bool,
}

impl ChartSource<'_> {
    pub fn chart_legend(&self, dark: bool) -> Result<Option<ChartLegend>> {
        let mut styles = Vec::new();
        for index in 0..self.series.len() {
            if let Some(style) = self.series_style(index)? {
                styles.push(style);
            }
        }
        if styles.len() < 2 {
            return Ok(None);
        }
        let ids: Vec<_> = styles.iter().map(|s| s.id.as_str()).collect();
        let visible = self.visibility(&ids)?;
        let mut chips = Vec::with_capacity(styles.len());
        for (index, (style, active)) in styles.into_iter().zip(visible).enumerate() {
            let color = if dark && style.dark_color != Value::Null {
                style.dark_color
            } else {
                style.color
            };
            let shift = self
                .chip_shake
                .filter(|(shaken, _)| *shaken == index)
                .map_or(0., |(_, offset)| offset);
            chips.push(LegendChip {
                title: style.name,
                color: text(self.values, color)?.unwrap_or("").to_owned(),
                active,
                shift,
            });
        }
        Ok(Some(ChartLegend {
            chips,
            glass: self.glass()?,
        }))
    }

    fn series_colors(&self, dark: bool) -> Result<Vec<String>> {
        let mut colors = Vec::new();
        for index in 0..self.series.len() {
            if let Some(style) = self.series_style(index)? {
                let color = if dark && style.dark_color != Value::Null {
                    style.dark_color
                } else {
                    style.color
                };
                colors.push(text(self.values, color)?.unwrap_or("").to_owned());
            }
        }

        Ok(colors)
    }

    pub fn step_preview(&self, area: Frame, scale: f64, dark: bool) -> Result<Option<StepPreview>> {
        if self.kind != ChartKind::Step {
            return Ok(None);
        }
        self.stroke_preview(area, scale, dark)
    }

    pub fn stroke_preview(&self, area: Frame, scale: f64, dark: bool) -> Result<Option<StepPreview>> {
        use loom_charts::{PlotInput, PlotLayout, Size, Span, y_range};
        if area.width <= 1. || area.height <= 1. {
            return Ok(None);
        }
        let full_data = self.data(1 << 20)?;
        let selection = self.selection(&full_data)?;
        if selection.stage != ChartStage::Plot || full_data.is_empty() {
            return Ok(None);
        }
        let (data, preview_kind, range) = if let Some((window, zoom_range)) = &self.pie_zoom {
            (slice_data(&full_data, window.clone()), ChartKind::StackedBars, *zoom_range)
        } else {
            let kind = match self.kind {
                ChartKind::Bars => ChartKind::StackedBars,
                ChartKind::Pie => ChartKind::Percent,
                kind => kind,
            };
            (full_data, kind, selection.range)
        };
        let colors = self.series_colors(dark)?;
        let weights: Vec<_> = selection.visible.iter().map(|&v| f64::from(v)).collect();
        let (left, right) = y_range(
            &data,
            preview_kind,
            &selection.visible,
            Some(&weights),
            0..data.len(),
            selection.dual_axis,
        )
        .map_err(|_| Error::InvalidReference)?;
        let mut bands = Vec::new();
        let mut strokes = Vec::new();
        let mut bars = Vec::new();
        let input = PlotInput {
            data: &data,
            kind: preview_kind,
            size: Size {
                width: area.width,
                height: area.height,
            },
            scale,
            range: Span::new(0., 1.),
            left,
            right,
            weights: &weights,
            hovered: None,
            preview: true,
        };
        PlotLayout::default()
            .paths(&input, |path| match path.shape {
                Shape::Line { points, .. } => strokes.push((path.series, points.to_vec())),
                Shape::Band { points } => bands.push((path.series, points.to_vec())),
                Shape::Bars { rects, .. } => bars.push((path.series, rects.to_vec())),
            })
            .map_err(|_| Error::InvalidReference)?;
        let glass = self.glass()?;
        Ok(Some(StepPreview {
            colors,
            bands,
            strokes,
            bars,
            lower: range.lower,
            upper: range.upper,
            glass,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Sector, number, tick_text};
    use loom_charts::{
        ChartData, ChartKind, PieSlice, Series, Span, VerticalScale, pie_slices, vertical_scale,
        vertical_ticks, y_range,
    };

    #[test]
    fn a_slice_and_its_label_have_their_places() {
        let area = super::Frame {
            x: 16.,
            y: 40.,
            width: 300.,
            height: 150.,
        };
        let near = |[x, y]: [f64; 2], distance: f64| {
            let side = distance * std::f64::consts::FRAC_1_SQRT_2;
            (x - 166. - side).abs() < 1e-9 && (y - 115. - side).abs() < 1e-9
        };
        let sector = |fraction, count, pop| {
            let slice = loom_charts::PieSlice {
                fraction,
                end_angle: std::f64::consts::FRAC_PI_2,
                percent: 25,
                ..Default::default()
            };
            super::Sector::new(area, slice, count, pop).unwrap()
        };
        for (fraction, size, distance) in [(0.25, 11., 35.), (0.02, 6., 64.4)] {
            for (count, pop, shift) in [(2, 0., 0.), (2, 1., 5.), (1, 1., 0.)] {
                let shown = sector(fraction, count, pop);
                let (text, font, place) = shown.label.unwrap();
                assert_eq!((text.as_str(), font), ("25%", size));
                assert_eq!(shown.angle, std::f64::consts::FRAC_PI_4);
                assert!(near(shown.path.points[0], shift), "{count} {pop}");
                assert!(near(place, shift + distance), "{count} {pop} {place:?}");
            }
        }
        assert!(sector(0.014, 2, 1.).label.is_none());
    }

    #[test]
    fn grouped_axis_numbers_use_space_separators() {
        assert_eq!(number(5000., 2, true), "5 000");
        assert_eq!(number(-1234567.5, 2, true), "-1 234 567.5");
        assert_eq!(number(5000., 2, false), "5000");
    }

    fn scale(lower: f64, upper: f64, height: f64) -> VerticalScale {
        vertical_scale(Span::new(lower, upper), height, false)
    }

    fn labels(scale: VerticalScale, currency: &str, rate: Option<f64>) -> Vec<String> {
        let ticks = vertical_ticks(scale, scale.range(), currency, rate);
        let (digits, grouped) = (ticks.fraction_digits, ticks.groups_digits);
        ticks
            .ticks
            .into_iter()
            .map(|tick| tick_text(tick.label, digits, grouped))
            .collect()
    }

    #[test]
    fn narrow_ranges_keep_short_labels_distinct() {
        for (lower, upper, height, expected) in [
            (
                1_000_000.,
                1_001_000.,
                350.,
                &["1M", "1.0002M", "1.0004M", "1.0006M", "1.0008M"][..],
            ),
            (
                1_000_000.,
                1_001_000.,
                300.,
                &["1M", "1.00025M", "1.0005M", "1.00075M"],
            ),
            (
                999_998.,
                1_000_002.,
                171.,
                &["999.998K", "999.999K", "1M", "1.000001M"],
            ),
            (
                -10_010.,
                -10_000.,
                350.,
                &["-10.01K", "-10.008K", "-10.006K", "-10.004K", "-10.002K"],
            ),
        ] {
            assert_eq!(labels(scale(lower, upper, height), "", None), expected);
        }
    }

    #[test]
    fn labels_that_are_already_distinct_stay_short() {
        let scale = scale(123_450_000., 123_570_000., 350.);
        let ticks = vertical_ticks(scale, scale.range(), "", None).ticks;
        let values: Vec<_> = ticks.iter().map(|tick| tick.value).collect();
        assert_eq!(
            values,
            [
                123_450_000.,
                123_475_000.,
                123_500_000.,
                123_525_000.,
                123_550_000.
            ]
        );
        let labels = labels(scale, "", None);
        let distinct: std::collections::HashSet<_> = labels.iter().collect();
        assert_eq!((labels.len(), distinct.len()), (5, 5), "{labels:?}");
        assert_eq!(
            labels.iter().map(String::len).max(),
            Some("123.45M".len()),
            "{labels:?}"
        );
    }

    #[test]
    fn labels_have_the_unit_of_their_axis() {
        let percent = vertical_scale(Span::new(0., 100.), 175., true);
        assert_eq!(labels(percent, "", None), ["0", "25", "50", "75", "100"]);
        for (lower, upper, height, currency, expected) in [
            (-25_000., 0., 175., "", &["-30K", "-20K", "-10K"][..]),
            (-2_500_000., 0., 175., "", &["-3M", "-2M", "-1M"]),
            (0., 25_000., 175., "", &["0", "10K", "20K"]),
            (0., 2_500_000., 175., "", &["0", "1M", "2M"]),
            (0., 5., 85., "", &["0", "2.5"]),
            (0., 25_000., 175., "XTR", &["0", "10 000", "20 000"]),
            (0., 5e9, 175., "TON", &["0", "2", "4"]),
            (0., 3e9, 350., "TON", &["0", "0.5", "1", "1.5", "2", "2.5"]),
            (0., 25e12, 175., "TON", &["0", "10000", "20000"]),
        ] {
            assert_eq!(
                labels(scale(lower, upper, height), currency, None),
                expected
            );
        }
    }

    #[test]
    fn converted_labels_are_dollars() {
        for (upper, currency, rate, expected) in [
            (5e9, "TON", 5.2, ["~$0.000", "~$10.4", "~$20.8"]),
            (25_000., "XTR", 0.013, ["~$0.000", "~$130.0", "~$260.0"]),
            (25., "XTR", 0.013, ["~$0.000", "~$0.130", "~$0.260"]),
            (25_000., "", 0.5, ["~$0.000", "~$5000.0", "~$10000.0"]),
        ] {
            assert_eq!(
                labels(scale(0., upper, 175.), currency, Some(rate)),
                expected
            );
        }
    }

    #[test]
    fn sectors_keep_their_series_and_only_the_raised_one_moves() {
        let mut left = vec![10.; 9];
        left[4] = 90.;
        let series = vec![
            Series::new("Joined", vec![30.; 9]),
            Series::new("Left", left),
        ];
        let data = ChartData::new((1..=9).map(f64::from).collect(), series);
        let slices = pie_slices(&data, &[true, true], None, Span::new(0., 1.), None);
        let area = Frame {
            x: 16.,
            y: 40.,
            width: 300.,
            height: 150.,
        };
        assert_eq!(
            slices.iter().map(|slice| slice.series).collect::<Vec<_>>(),
            [0, 1]
        );
        let sector = |slice, pop| Sector::new(area, slice, slices.len(), pop).unwrap();
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
        for (&slice, pop) in slices.iter().zip([1., 0.]) {
            let shown = sector(slice, pop);
            let (start, end) = (slice.start_angle, slice.end_angle);
            assert_eq!(
                (shown.series, shown.angle),
                (slice.series, (start + end) / 2.)
            );
            let points = &shown.path.points;
            let center = points[0];
            for (edge, angle) in [(points[1], start), (points[points.len() - 1], end)] {
                let (sin, cos) = angle.sin_cos();
                assert!(near(edge, [center[0] + 70. * cos, center[1] + 70. * sin]));
            }
            let away = (center[0] - 166.).hypot(center[1] - 115.);
            assert!((away - 5. * pop).abs() < 1e-9, "{away}");
        }
        let label = |pop| sector(slices[0], pop).label.unwrap();
        let ((text, size, still), (_, _, raised)) = (label(0.), label(1.));
        assert_eq!((text.as_str(), size), ("61%", 11.));
        assert!(((raised[0] - still[0]).hypot(raised[1] - still[1]) - 5.).abs() < 1e-9);
        assert!(((still[0] - 166.).hypot(still[1] - 115.) - 35.).abs() < 1e-9);
    }

    fn square(side: f64) -> Frame {
        Frame {
            x: 0.,
            y: 0.,
            width: side,
            height: side,
        }
    }

    #[test]
    fn a_whole_slice_is_labelled_and_a_thin_one_is_not() {
        let data = ChartData::new(vec![0.], vec![Series::new("", vec![1.]); 2]);
        let slices = pie_slices(&data, &[false, true], None, Span::new(0., 1.), None);
        let whole = Sector::new(square(200.), slices[0], slices.len(), 0.).unwrap();
        assert_eq!((slices.len(), whole.series), (1, 1));
        assert_eq!(whole.label.unwrap().0, "100%");
        let sliver = PieSlice {
            sum: 1.,
            fraction: 0.01,
            end_angle: 0.06,
            percent: 1,
            ..PieSlice::default()
        };
        let thin = Sector::new(square(100.), sliver, 1, 0.).unwrap();
        assert!(thin.label.is_none());
    }

    #[test]
    fn a_pie_fills_the_shorter_side_and_leaves_room_for_the_raised_slice() {
        let half = PieSlice {
            fraction: 0.5,
            end_angle: std::f64::consts::PI,
            percent: 50,
            ..PieSlice::default()
        };
        let area = Frame {
            width: 400.,
            ..square(300.)
        };
        let points = |pop| Sector::new(area, half, 2, pop).unwrap().path.points;
        assert_eq!(points(0.)[..2], [[200., 150.], [340., 150.]]);
        let [x, y] = points(1.)[0];
        assert!((x - 200.).abs() < 1e-9 && (y - 160.).abs() < 1e-9);
    }

    fn flat_scale(row: [f64; 3], kind: ChartKind, visible: &[bool], height: f64) -> VerticalScale {
        let series = visible
            .iter()
            .map(|_| Series::new("", row.to_vec()))
            .collect();
        let data = ChartData::new(vec![0., 1., 2.], series);
        let (range, _) = y_range(&data, kind, visible, None, 0..3, false).unwrap();
        vertical_scale(range, height, false)
    }

    #[test]
    fn a_chart_without_positive_values_has_readable_labels() {
        use ChartKind::{Area, Bars, Line, StackedArea, StackedBars, Step};
        for row in [[0., 0., 0.], [-4., 0., -2.]] {
            for kind in [Bars, StackedBars, StackedArea, Step] {
                for visible in [[true, true], [true, false], [false, false]] {
                    let scale = flat_scale(row, kind, &visible, 180.);
                    assert_eq!(
                        labels(scale, "", None),
                        ["0", "0.25", "0.5", "0.75"],
                        "{kind:?} {visible:?}"
                    );
                }
            }
        }
        for kind in [Line, Area, Bars, StackedBars, StackedArea, Step] {
            let scale = flat_scale([0., 0., 0.], kind, &[true], 175.);
            assert_eq!(labels(scale, "TON", None), ["0"], "{kind:?}");
            assert_eq!(labels(scale, "TON", Some(5.2)), ["~$0.000"], "{kind:?}");
        }
    }
}
