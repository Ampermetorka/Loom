use crate::data::{ChartData, Series};
use crate::number::{currency_detail, detail_number, max, min, usd};
use crate::plot::{Point, Size};
use crate::ticks::{Label, detail_date, resolved_x_format, x_label};
use crate::types::{ChartKind, ChartOptions, XFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Series(usize),
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipRow {
    pub share: String,
    pub label: String,
    pub value: String,
    pub tone: Tone,
    pub currency: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tooltip {
    pub title: Label,
    pub rows: Vec<TooltipRow>,
    pub shows_arrow: bool,
    pub shows_shares: bool,
}

fn row(label: &str, value: String, tone: Tone) -> TooltipRow {
    TooltipRow { share: String::new(), label: label.into(), value, tone, currency: String::new() }
}

impl Tooltip {
    pub fn new(
        data: &ChartData,
        kind: ChartKind,
        options: &ChartOptions,
        visible: &[bool],
        zoomed: bool,
        index: usize,
    ) -> Option<Self> {
        let x = *data.x().get(index)?;
        let rows = rows(data, kind, options, visible, index);
        if rows.is_empty() {
            return None;
        }
        let format = if kind == ChartKind::Step && !options.dual_axis {
            resolved_x_format(options.x_format, data.x(), data.step_interval())
        } else {
            options.x_format
        };
        Some(Self {
            title: if format == XFormat::TimeOfDay { x_label(x, format) } else { detail_date(x, zoomed) },
            rows,
            shows_arrow: !zoomed && (options.zoomable || (kind == ChartKind::Percent && options.zoom_to_pie)),
            shows_shares: kind == ChartKind::Percent,
        })
    }

    pub fn pie(data: &ChartData, options: &ChartOptions, zoomed: bool, index: usize, sum: f64) -> Option<Self> {
        let value = currency_detail(sum, &options.currency);
        let row = row(data.series().get(index)?.name(), value, Tone::Series(index));
        Some(Self {
            title: Label::Text(String::new()),
            rows: vec![TooltipRow { currency: options.currency.clone(), ..row }],
            shows_arrow: !zoomed && options.zoomable,
            shows_shares: false,
        })
    }
}

fn rows(data: &ChartData, kind: ChartKind, options: &ChartOptions, visible: &[bool], index: usize) -> Vec<TooltipRow> {
    let strings = &options.strings;
    let sample = |series: &Series| series.values().get(index).copied().unwrap_or(0.0);
    if let (false, Some(first)) = (options.currency.is_empty(), data.series().first()) {
        let amount = sample(first);
        let label = if options.currency == "TON" { &strings.revenue_ton } else { &strings.revenue_xtr };
        let row_of_first = row(label, currency_detail(amount, &options.currency), Tone::Series(0));
        let mut rows = vec![TooltipRow { currency: options.currency.clone(), ..row_of_first }];
        if options.rate > 0.0 {
            rows.push(row(&strings.revenue_usd, usd(amount, &options.currency, options.rate), Tone::Text));
        }
        return rows;
    }
    let shown = || data.series().iter().enumerate().filter(|(index, _)| visible.get(*index) == Some(&true));
    let counted =
        |series: &Series| Some(sample(series)).filter(|value| value.is_finite() && *value > 0.0).unwrap_or(0.0);
    let sum = shown().fold(0.0, |sum, (_, series)| sum + counted(series));
    let (peak, total) = if kind == ChartKind::Percent && !sum.is_finite() {
        let peak = shown().fold(0.0, |peak, (_, series)| max(peak, counted(series)));
        (peak, shown().fold(0.0, |total, (_, series)| total + counted(series) / peak))
    } else {
        (1.0, sum)
    };
    let mut rows: Vec<TooltipRow> = shown()
        .map(|(place, series)| {
            let share = if kind == ChartKind::Percent && total > 0.0 {
                let part = counted(series) / peak;
                let scaled = part * 100.0;
                let percent = if scaled.is_finite() { scaled / total } else { part / total * 100.0 };
                format!("{}%", percent.round() as i64)
            } else {
                String::new()
            };
            TooltipRow { share, ..row(series.name(), detail_number(sample(series)), Tone::Series(place)) }
        })
        .collect();
    if kind == ChartKind::StackedBars && rows.len() > 1 {
        rows.push(row(&strings.total, detail_number(sum), Tone::Text));
    }
    rows
}

const ROW_HEIGHT: f64 = 18.0;
const BASELINE: f64 = 13.0;
const CURRENCY_ADVANCE: f64 = 11.0;
const COLUMN_GAP: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipLayout {
    pub size: Size,
    pub corner_radius: f64,
    pub title_x: f64,
    pub title_y: f64,
    pub arrow_x: f64,
    pub label_x: f64,
    pub share_trailing: f64,
    pub value_trailing: f64,
    first_row_y: f64,
}

impl TooltipLayout {
    pub fn new(
        tooltip: &Tooltip,
        title: &str,
        glass: bool,
        title_width: f64,
        label_widths: &[f64],
        value_widths: &[f64],
    ) -> Self {
        let (side, top) = if glass { (16.0, 10.0) } else { (12.0, 8.0) };
        let share_column = if tooltip.shows_shares { 45.0 } else { 0.0 };
        let header = if title.is_empty() && !tooltip.shows_arrow { 0.0 } else { ROW_HEIGHT };
        let largest = |widths: &mut dyn Iterator<Item = f64>| {
            widths.reduce(|most, width| if most < width { width } else { most }).unwrap_or(0.0)
        };
        let value_column = largest(
            &mut tooltip
                .rows
                .iter()
                .zip(value_widths)
                .map(|(row, width)| width + if row.currency.is_empty() { 0.0 } else { CURRENCY_ADVANCE }),
        );
        let label_column = largest(&mut label_widths.iter().copied()) + COLUMN_GAP;
        let middle = max(max(60.0, label_column), title_width);
        let width = (2.0 * side + share_column + middle + value_column).ceil();
        Self {
            size: Size { width, height: top * 2.0 + header + tooltip.rows.len() as f64 * ROW_HEIGHT },
            corner_radius: if glass { 14.0 } else { 5.0 },
            title_x: side,
            title_y: top,
            arrow_x: width - side - 4.0,
            label_x: side + share_column,
            share_trailing: side + 31.0,
            value_trailing: width - side,
            first_row_y: top + header,
        }
    }

    pub fn row_y(&self, index: usize) -> f64 {
        self.first_row_y + index as f64 * ROW_HEIGHT
    }

    pub fn origin_x(anchor: f64, width: f64, container_width: f64) -> f64 {
        const MARGIN: f64 = 8.0;
        let after = min(anchor + MARGIN, container_width - width);
        max(0.0, if anchor < width + MARGIN { after } else { anchor - width - MARGIN })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Text,
    SoftText,
    Secondary,
    Series(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Text { text: String, bold: bool, ink: Ink, baseline: Point },
    Currency { currency: String, ink: Ink, origin: Point },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TooltipDrawing {
    pub layout: TooltipLayout,
    pub marks: Vec<Mark>,
}

impl TooltipDrawing {
    pub fn new(tooltip: &Tooltip, title: &str, glass: bool, mut text_width: impl FnMut(&str, bool) -> f64) -> Self {
        let value_widths: Vec<f64> = tooltip.rows.iter().map(|row| text_width(&row.value, true)).collect();
        let title_width = text_width(title, true);
        let label_widths: Vec<f64> = tooltip.rows.iter().map(|row| text_width(&row.label, false)).collect();
        let layout = TooltipLayout::new(tooltip, title, glass, title_width, &label_widths, &value_widths);
        let row_ink = if glass { Ink::SoftText } else { Ink::Secondary };
        let title_y = layout.title_y + BASELINE;
        let text = |text: &str, bold: bool, ink: Ink, x: f64, y: f64| Mark::Text {
            text: text.into(),
            bold,
            ink,
            baseline: Point { x, y },
        };
        let mut marks = Vec::with_capacity(tooltip.rows.len() * 4 + 2);
        if !title.is_empty() {
            marks.push(text(title, true, if glass { Ink::Text } else { Ink::Secondary }, layout.title_x, title_y));
        }
        if tooltip.shows_arrow {
            marks.push(text("›", true, Ink::Secondary, layout.arrow_x, title_y));
        }
        for (index, (row, width)) in tooltip.rows.iter().zip(&value_widths).enumerate() {
            let top = layout.row_y(index);
            let baseline = top + BASELINE;
            let value_ink = match row.tone {
                Tone::Series(series) => Ink::Series(series),
                Tone::Text => Ink::Text,
            };
            if !row.share.is_empty() {
                let x = layout.share_trailing - text_width(&row.share, true);
                marks.push(text(&row.share, true, row_ink, x, baseline));
            }
            marks.push(text(&row.label, false, row_ink, layout.label_x, baseline));
            let x = layout.value_trailing - width;
            if !row.currency.is_empty() {
                let origin = Point { x: x - CURRENCY_ADVANCE, y: top + 4.0 };
                marks.push(Mark::Currency { currency: row.currency.clone(), ink: value_ink, origin });
            }
            marks.push(text(&row.value, true, value_ink, x, baseline));
        }
        Self { layout, marks }
    }
}
