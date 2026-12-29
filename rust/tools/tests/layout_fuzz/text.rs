use crate::layout_support::property;
use loom_runtime::{
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Value,
    session::{EvaluatedProperty, Session},
};
use std::collections::HashMap;

pub(super) fn font(session: &Session<'_>, at: usize) -> f64 {
    let mut at = Some(at as u32);
    while let Some(index) = at {
        if let Some(size) =
            property(session, index as usize, 25).and_then(|v| session.values().double(v))
        {
            return size;
        }
        at = session.instances()[index as usize].parent;
    }
    13.0
}

pub(super) fn text_metrics(text: &str, width: f64, line_limit: i64, size: f64) -> Size {
    let advance = (size / 2.0).ceil();
    let (mut lines, mut line, mut widest) = (1, 0.0, 0.0_f64);
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let w = word.chars().count() as f64 * advance;
        if line == 0.0 {
            line = w;
        } else if line + advance + w <= width {
            line += advance + w;
        } else {
            widest = widest.max(line);
            if line_limit > 0 && lines >= line_limit {
                line = 0.0;
                break;
            }
            lines += 1;
            line = w;
        }
    }
    Size {
        width: widest.max(line).min(width).ceil(),
        height: lines as f64 * (size + 4.0),
    }
}

#[derive(Default)]
pub(super) struct Words {
    pub(super) laid: HashMap<InstanceId, (f64, bool)>,
}

impl TextHost for Words {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        TextAnswer {
            size: text_metrics(item.text, width, item.line_limit, 13.0),
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size {
            width: 20.0,
            height: 20.0,
        }
    }

    fn page_text(
        &mut self,
        item: TextItem<'_>,
        width: f64,
        session: &Session<'_>,
        _: &[EvaluatedProperty],
        _: Value,
        _: Option<bool>,
    ) -> TextAnswer {
        let index = item.instance as usize;
        let size = font(session, index);
        let breaks = text_metrics(item.text, f64::INFINITY, item.line_limit, size).width > width;
        self.laid
            .insert(session.instances()[index].identity, (width, breaks));
        TextAnswer {
            size: text_metrics(item.text, width, item.line_limit, size),
            reusable: true,
        }
    }

    fn text_broke(&mut self, id: InstanceId) -> Option<bool> {
        self.laid.get(&id).map(|&(_, breaks)| breaks)
    }

    fn text_baseline(&mut self, session: &Session<'_>, instance: u32) -> Option<f64> {
        Some(font(session, instance as usize) + 1.0)
    }
}
