//! The places the caret can be at, and the nearest one to a place where it can't.

use crate::{Editor, Kind};

impl Editor {
    fn renderable(&self, position: usize) -> bool {
        self.document.locate(position).is_some()
            || self.document.is_media_gap(position)
            || self.document.pill(position).is_some()
    }

    pub(crate) fn adjacent(&self, position: usize, forward: bool, snapping: bool) -> Option<usize> {
        let mut before: Option<usize> = None;
        let mut after: Option<usize> = None;
        let mut visit = |first: usize, last: usize| {
            if last < position {
                before = Some(before.map_or(last, |found| found.max(last)));
            } else if first > position {
                after = Some(after.map_or(first, |found| found.min(first)));
            } else if snapping {
                before = if position == last { Some(position) } else { before.max(Some(first)) };
                after =
                    if position == first { Some(position) } else { Some(after.map_or(last, |found| found.min(last))) };
            }
        };
        for text in self.document.all_texts() {
            visit(text.start, text.start + text.length);
        }
        for (start, block) in self.document.node_starts() {
            if matches!(block.kind, Kind::Media(_)) {
                visit(start, start);
            }
        }
        for (node, buttons) in self.document.button_rows() {
            let (start, end) = (node + 1, node + buttons.max(1));
            if snapping && (start..=end).contains(&position) {
                visit(position, position);
            } else {
                visit(start, end);
            }
        }
        let next = if forward { after } else { before };
        next.or_else(|| if snapping { before.or(after) } else { None })
    }

    pub(crate) fn snap(&self, position: usize, forward: bool) -> usize {
        let position = position.min(self.document.size());
        if self.renderable(position) {
            return position;
        }
        self.adjacent(position, forward, true).unwrap_or(position)
    }

    pub(crate) fn snapped_into_container(&self, position: usize) -> usize {
        let Some(spot) = self.document.resolve(position) else { return position };
        match &self.document.at(&spot).kind {
            Kind::Table(table) if !self.document.inside_table(position) => {
                let (row, column) = if position <= spot.start {
                    (0, 0)
                } else {
                    (table.rows.len().saturating_sub(1), table.column_widths.len().saturating_sub(1))
                };
                self.document.cell_start(spot.start, table, row, column).unwrap_or(position)
            }
            Kind::Quote { children, .. } if !self.document.inside_quote(position) => {
                let mut texts = Vec::new();
                if let Some(first) = children.first() {
                    first.texts(spot.start + 1, &mut texts);
                }
                texts.first().map_or(position, |text| text.start)
            }
            _ => position,
        }
    }
}
