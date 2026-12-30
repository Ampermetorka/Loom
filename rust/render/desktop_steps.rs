use super::{
    Error, Snapshot, TableRange, desktop_counter, desktop_rows,
    resources::{Face, Paragraphs, Row, ShapedText, Span},
};
use loom_render::{
    drawing::BadgeSpan,
    runtime::Theme,
    step_fills::{Label, StepFills},
};

#[derive(Clone, Copy)]
enum StepFont<'a> {
    System,
    Page,
    Rounded,
    Monospaced,
    Badge(&'a [BadgeSpan], &'a Theme),
}

impl StepFont<'_> {
    fn face(self, size: f32, weight: f32) -> Face<'static> {
        Face {
            family: match self {
                Self::Rounded if cfg!(target_os = "macos") => ".AppleSystemUIFontRounded",
                Self::Monospaced => super::desktop_text::monospaced(),
                Self::Page => super::family(weight),
                Self::System | Self::Rounded | Self::Badge(..) => ".SystemUIFont",
            },
            size,
            weight,
            flags: 0,
            color: 255,
        }
    }
}

pub(super) fn lines<'a>(
    blocks: &'a mut Vec<ShapedText>,
    paragraphs: &'a mut Paragraphs,
) -> impl FnMut(&str, f32, f32, Option<f64>) -> Result<Label, Error> + 'a {
    let mut line = styled_lines(blocks, paragraphs);
    move |text, size, weight, width| line(text, size, weight, width, StepFont::System)
}

fn styled_lines<'a>(
    blocks: &'a mut Vec<ShapedText>,
    paragraphs: &'a mut Paragraphs,
) -> impl FnMut(&str, f32, f32, Option<f64>, StepFont<'_>) -> Result<Label, Error> + 'a {
    let mut runs = Vec::new();
    move |text: &str, size, weight, width: Option<f64>, font: StepFont<'_>| -> Result<Label, Error> {
        let face = font.face(size, weight);
        let metrics = face.metrics()?;
        let row = Row {
            bytes: TableRange {
                start: 0,
                count: u32::try_from(text.len()).map_err(|_| Error::Limit)?,
            },
            cut: None,
        };
        let span = Span {
            bytes: row.bytes,
            face,
            gap: 0.,
            kern: 0.,
            attachment: None,
        };
        let spans = if let StepFont::Badge(parts, theme) = font {
            runs.clear();
            runs.extend(parts.iter().map(|part| Span {
                bytes: part.bytes,
                kern: part.kern,
                face: Face {
                    flags: part.flags,
                    size: part.size.map_or(face.size, |n| n as f32),
                    weight: part.weight.as_deref().and_then(super::desktop_text::weight).unwrap_or(face.weight),
                    color: super::packed(theme.color(part.ink, "text"), 1.),
                    ..face
                },
                ..span
            }));
            runs.as_slice()
        } else {
            std::slice::from_ref(&span)
        };
        let row = if let Some(width) = width.filter(|w| w.is_finite()) {
            let (rows, ..) = desktop_rows::rows(
                paragraphs,
                text,
                spans,
                face,
                width,
                desktop_rows::Inset::First(0.),
                1,
                desktop_rows::Cut::End,
                desktop_rows::Flow::Drawn,
            )?;
            rows.into_iter().next().ok_or(Error::Index)?
        } else {
            row
        };
        let block = ShapedText::prepare(text, face, spans, &[row])?;
        let line = block.measured_line(0, false)?;
        let height = (f64::from(metrics.ascent) + f64::from(metrics.descent)).floor();
        let grid = loom_render::text::LineGrid::new(height, (height * 0.12).floor(), 0.);
        let rounded = matches!(font, StepFont::Rounded);
        let label = Label {
            block: block.handle(),
            width: width.map_or(
                if rounded {
                    line.width.ceil()
                } else {
                    line.width
                },
                |limit| line.width.min(limit).ceil(),
            ),
            height: if matches!(font, StepFont::Badge(..)) {
                grid.advance() + (grid.advance() * 0.12).floor()
            } else if rounded || width.is_none() {
                grid.advance()
            } else {
                height
            },
            ascent: grid.baseline(0),
        };
        blocks.push(block);
        Ok(label)
    }
}

pub(super) fn prepare(
    steps: &mut Vec<(u32, StepFills)>,
    blocks: &mut Vec<ShapedText>,
    paragraphs: &mut Paragraphs,
    counters: &mut desktop_counter::Counters,
    images: &loom_render::page_images::PageImages,
    snapshot: &Snapshot<'_, '_>,
) -> Result<(), Error> {
    prepare_lines(
        steps,
        counters,
        images,
        snapshot,
        styled_lines(blocks, paragraphs),
    )
}

fn prepare_lines(
    steps: &mut Vec<(u32, StepFills)>,
    counters: &mut desktop_counter::Counters,
    images: &loom_render::page_images::PageImages,
    snapshot: &Snapshot<'_, '_>,
    mut line: impl FnMut(&str, f32, f32, Option<f64>, StepFont<'_>) -> Result<Label, Error>,
) -> Result<(), Error> {
    StepFills::prepare_pictured(steps, snapshot, images, |kind, text, size, weight| {
        let font = if kind == loom_render::Kind::StepSlider { StepFont::Page } else { StepFont::System };
        line(text, size, weight, None, font)
    })?;
    let Some(scene) = snapshot.display.drawing() else {
        return Ok(());
    };
    let secondary = super::packed(snapshot.layout.theme.token("secondary"), 1.);
    for command in &scene.commands {
        if let loom_render::drawing::Step::Control {
            kind: loom_render::Kind::CodeField,
            frame,
        } = command.step
            && let Some(code) = scene.code_field(command.instance)
        {
            let drawing = StepFills::code_field(code, snapshot, frame, |text| {
                line(text, 24., 500., None, StepFont::Monospaced)
            })?;
            steps.push((command.instance, drawing));
            continue;
        }
        if let loom_render::drawing::Step::Control { frame, .. } = command.step
            && let Some(pie) = command.pie_labels(snapshot.layout, scene)
        {
            let drawing = StepFills::rolling_pie(pie, frame, |text, size, limit, rounded, spans| {
                let (weight, font) = if rounded {
                    (700., StepFont::Rounded)
                } else if spans.is_empty() {
                    (400., StepFont::System)
                } else {
                    (400., StepFont::Badge(spans, &snapshot.layout.theme))
                };
                line(text, size, weight, limit, font)
            }, |total| {
                let face = StepFont::Rounded.face(total.size, 700.);
                counters.total(snapshot.layout.identity(command.element).0, face, snapshot.layout.counter_time(), total)
            })?;
            steps.push((command.instance, drawing));
            continue;
        }
        let loom_render::drawing::Step::Control {
            kind:
                kind @ (loom_render::Kind::Chart
                | loom_render::Kind::ChartPreview
                | loom_render::Kind::ChartLegend),
            frame,
        } = command.step
        else {
            continue;
        };
        if frame.width <= 1. || frame.height <= 1. {
            continue;
        }
        let Some(source) = command
            .chart(snapshot.session, snapshot.layout)
            .map_err(|_| Error::Index)?
        else {
            continue;
        };
        if kind == loom_render::Kind::ChartLegend {
            if let Some(legend) = StepFills::chart_legend(
                &source,
                snapshot,
                frame,
                |text| {
                    let source = if text.is_empty() { "\u{200b}" } else { text };
                    let face = Face {
                        family: ".SystemUIFont",
                        size: 14.,
                        weight: 500.,
                        flags: 0,
                        color: 255,
                    };
                    let bytes = TableRange {
                        start: 0,
                        count: u32::try_from(source.len()).map_err(|_| Error::Limit)?,
                    };
                    let row = Row { bytes, cut: None };
                    let span = Span {
                        bytes,
                        face,
                        gap: 0.,
                        kern: 0.,
                        attachment: None,
                    };
                    let block = ShapedText::prepare(source, face, &[span], &[row])?;
                    Ok(block.measured_line(0, false)?.width.ceil())
                },
                |text, size, weight| line(text, size, weight, Some(f64::INFINITY), StepFont::System),
            )? {
                steps.push((command.instance, legend));
            }
            continue;
        }
        if kind == loom_render::Kind::ChartPreview {
            if let Some(preview) = StepFills::step_preview(&source, snapshot, frame)? {
                steps.push((command.instance, preview));
            }
            continue;
        }
        if let Some(message) = source.error_message().map_err(|_| Error::Index)? {
            let label = line(message, 13., 400., Some((frame.width - 34.).max(1.)), StepFont::System)?;
            steps.push((
                command.instance,
                StepFills::chart_error(frame, label, secondary),
            ));
        } else if let Some(mut chart) = StepFills::step_chart(&source, snapshot, frame, |text, size, weight| {
            line(text, size, weight, Some(frame.width), StepFont::System)
        })? {
            if let Some((old, progress)) = source.previous(snapshot.layout, command.element)
                && let Some(prior) = StepFills::step_chart(&old, snapshot, frame, |text, size, weight| {
                    line(text, size, weight, Some(frame.width), StepFont::System)
                })?
            {
                chart.transition(prior, progress);
            }
            steps.push((command.instance, chart));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn drawn_words(page: u64) -> (Vec<usize>, Vec<(&'static str, f32)>) {
    crate::desktop::text::tests::install_bundled();
    let (mut steps, mut blocks) = (Vec::new(), Vec::new());
    let mut counters = desktop_counter::Counters::default();
    let images = loom_render::page_images::PageImages::default();
    let mut faces = Vec::new();
    let draw = |snapshot: Snapshot<'_, '_>| {
        let mut paragraphs = Paragraphs::default();
        let mut line = styled_lines(&mut blocks, &mut paragraphs);
        prepare_lines(
            &mut steps,
            &mut counters,
            &images,
            &snapshot,
            |text, size, weight, width, font| {
                let face = font.face(size, weight);
                faces.push((face.family, face.weight));
                line(text, size, weight, width, font)
            },
        )
    };
    loom_bridge::with_painted_page(page, draw).unwrap().unwrap();
    let words = steps
        .iter()
        .map(|(_, step)| step.list().text.len())
        .collect();
    (words, faces)
}
