use super::{Arc, Font, Input, Layout, Output, Run, Settings, Style};
use loom_render::text::blocks::{ButtonAlignment, button_row, fit_buttons};

pub(super) struct Row {
    metrics: button_row::ButtonRow,
    alignment: ButtonAlignment,
    rtl: bool,
    buttons: Vec<button_row::Style>,
    labels: Vec<Layout>,
}

impl Row {
    pub(super) fn read(
        input: &mut Input<'_>,
        mut units: &[u16],
        runs: Vec<Run<usize>>,
        styles: &[Arc<Style>],
        plain: &Arc<Font>,
    ) -> Option<Self> {
        let alignment = match input.take()? {
            [0] => ButtonAlignment::Justify,
            [1] => ButtonAlignment::Left,
            [2] => ButtonAlignment::Center,
            [3] => ButtonAlignment::Right,
            _ => return None,
        };
        let rtl = input.flag()?;
        let metrics = button_row::ButtonRow {
            height: input.number()?,
            spacing: input.number()?,
            limit: input.count()?,
            padding: input.number()?,
            minimum_padding: input.number()?,
        };
        if metrics.height < 0.
            || metrics.spacing < 0.
            || metrics.padding < 0.
            || metrics.minimum_padding < 0.
        {
            return None;
        }
        let mut runs = runs.into_iter().peekable();
        let mut labels = Vec::new();
        let buttons = input.list(|input| {
            let (text, rest) = units.split_at_checked(input.count()?)?;
            let is_link = input.flag()?;
            let badge_reserve = input.number()?;
            if badge_reserve < 0.
                || matches!(
                    (text.last(), rest.first()),
                    (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff))
                )
            {
                return None;
            }
            units = rest;
            let mut remaining = text.len();
            let spans = std::iter::from_fn(|| {
                if remaining == 0 {
                    return None;
                }
                let run = runs.peek_mut()?;
                let style = styles.get(run.number as usize)?.clone();
                let count = remaining.min(run.text);
                remaining -= count;
                run.text -= count;
                if run.text == 0 {
                    runs.next();
                }
                Some((count, style))
            });
            let mut label = Layout::new(Settings {
                plain: plain.clone(),
                ..Settings::default()
            });
            label.replace(0..0, text, spans);
            if remaining != 0 {
                return None;
            }
            labels.push(label);
            Some(button_row::Style {
                is_link,
                badge_reserve,
            })
        })?;
        if !units.is_empty() || runs.next().is_some() {
            return None;
        }
        Some(Self {
            metrics,
            alignment,
            rtl,
            buttons,
            labels,
        })
    }

    pub(super) fn lay(mut self, width: f64, output: &mut Output) -> Option<()> {
        let packed = fit_buttons(
            &self.metrics,
            &mut self.labels,
            self.alignment,
            width,
            self.rtl,
            |index| self.buttons[index],
        );
        output.number(packed.total_height);
        output.count(packed.frames.len());
        for ((button, fit), mut label) in packed
            .frames
            .into_iter()
            .zip(packed.attachments)
            .zip(self.labels)
        {
            output.frame(button);
            output.frame(fit.frame(button, label.used()?.height));
            output.number(fit.padding);
            output.flag(fit.truncated);
            output.count(fit.visible);
            let mut title = label.text().string(0..fit.visible);
            if fit.visible < label.text().len() {
                title.push('…');
            }
            output.count(title.len());
            output.0.extend_from_slice(title.as_bytes());
        }
        Some(())
    }
}
