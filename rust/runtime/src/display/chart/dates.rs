use super::{ChartSource, ChartStage, Command, Kind, PageLayout, Session, Step};
use crate::builtins::batch::{Request, evaluate};
use crate::hashing::Map;
use crate::model::{Frame, Value};
use crate::values::{Arena, Result, Values};
use loom_charts::{DateStyle, Label, detail_date, x_label};

const MOST: usize = 1024;

#[derive(Default)]
pub(crate) struct Labels {
    environment: u64,
    pub(super) turn: u64,
    point: Option<String>,
    dates: Map<(u64, DateStyle), String>,
}

impl Labels {
    pub(super) fn date(&self, seconds: f64, style: DateStyle) -> Option<&str> {
        self.dates
            .get(&(seconds.to_bits(), style))
            .map(String::as_str)
    }

    pub(super) fn point(&self) -> Option<&str> {
        self.point.as_deref()
    }

    fn follow(&mut self, session: &Session<'_>) {
        let environment = session.environment_revision();
        if self.environment == environment && self.dates.len() <= MOST {
            return;
        }
        let half = answers(session, |_| Ok(vec![(87, [Value::Int(5), Value::Int(1)])]));
        *self = Self {
            environment,
            turn: self.turn + 1,
            point: half.and_then(|texts| {
                texts
                    .first()?
                    .strip_prefix('0')?
                    .strip_suffix('5')
                    .map(str::to_owned)
            }),
            dates: Map::default(),
        };
    }

    fn ask(&mut self, session: &Session<'_>, wanted: Vec<(u64, DateStyle)>) {
        if wanted.is_empty() {
            return;
        }
        let dates = answers(session, |arena| {
            wanted
                .iter()
                .map(|&(seconds, style)| {
                    let (opcode, look) = match style {
                        DateStyle::MonthDay => (57, "MMMd"),
                        DateStyle::Time => (103, "HH:mm"),
                        DateStyle::Medium => (57, "medium"),
                        DateStyle::Full => (57, "full"),
                    };
                    Ok((
                        opcode,
                        [
                            Value::Double(f64::from_bits(seconds)),
                            arena.string(look.to_owned())?,
                        ],
                    ))
                })
                .collect()
        });
        self.dates
            .extend(wanted.into_iter().zip(dates.unwrap_or_default()));
    }
}

type Question = (u8, [Value; 2]);

fn answers(
    session: &Session<'_>,
    questions: impl FnOnce(&mut Arena) -> Result<Vec<Question>>,
) -> Option<Vec<String>> {
    let mut environment = session.environment()?;
    let constants = &session.document().constants;
    let mut arena = Arena::default();
    let questions = questions(&mut arena).ok()?;
    let calls: Vec<_> = questions
        .iter()
        .map(|(opcode, arguments)| Request {
            opcode: *opcode,
            arguments,
        })
        .collect();
    let mut found = Vec::new();
    evaluate(constants, &mut arena, &calls, &mut environment, &mut found).ok()?;
    let values = Values {
        constants,
        arena: &arena,
    };
    let text = |value| match value {
        Value::String(id) => values.string(id).map(str::to_owned).ok(),
        _ => Some(String::new()),
    };
    found.into_iter().map(text).collect()
}

impl ChartSource<'_> {
    fn dates(&self, bounds: Frame, want: &mut impl FnMut(f64, DateStyle)) -> Result<()> {
        let data = self.data(1 << 20)?;
        let selection = self.selection(&data)?;
        if bounds.width <= 32. || selection.stage != ChartStage::Plot || data.is_empty() {
            return Ok(());
        }
        let (data, day) = self.pie_day(data);
        let format = self.x_format(&data)?;
        if let Some(title) = self.titled_days(&data, &selection, format, day)? {
            want(title.from, DateStyle::Medium);
            want(title.to, DateStyle::Medium);
            want(title.from, DateStyle::Full);
        }
        if self.shows_pie() {
            return Ok(());
        }
        let plot = self.plot_frame(
            Frame {
                x: 0.,
                y: 0.,
                ..bounds
            },
            selection.header,
        );
        let mut read = |label| {
            if let Label::Date { seconds, style } = label {
                want(seconds, style);
            }
        };
        for index in self.tick_days(&data, &selection, format, plot.width) {
            read(x_label(data.x()[index], format));
        }
        let pointed = self
            .hovered_sample(&data, &selection, plot)
            .and_then(|index| data.x().get(index));
        if let Some(&day) = pointed {
            read(detail_date(day, self.settings()?.zoomed));
        }
        Ok(())
    }
}

impl PageLayout {
    pub(crate) fn read_chart_labels(&mut self, session: &Session<'_>, commands: &[Command]) {
        if self.step_scales.is_empty()
            || !session.environment().is_some_and(|host| host.handles(57))
        {
            return;
        }
        self.step_scales.labels.follow(session);
        let mut wanted = Vec::new();
        for command in commands {
            let Step::Control {
                kind: Kind::Chart,
                frame,
            } = command.step
            else {
                continue;
            };
            let pointed = self.charts.hovered(command.element);
            if !self
                .step_scales
                .needs_labels(command.element, pointed, frame.width)
            {
                continue;
            }
            let Ok(Some(source)) = command.chart(session, self) else {
                continue;
            };
            let leaving = source
                .previous(self, command.element)
                .map(|(chart, _)| chart);
            for chart in leaving.iter().chain([&source]) {
                let labels = &self.step_scales.labels;
                let _ = chart.dates(frame, &mut |seconds, style| {
                    let day = (seconds.to_bits(), style);
                    if labels.date(seconds, style).is_none() && !wanted.contains(&day) {
                        wanted.push(day);
                    }
                });
            }
        }
        self.step_scales.labels.ask(session, wanted);
    }
}
