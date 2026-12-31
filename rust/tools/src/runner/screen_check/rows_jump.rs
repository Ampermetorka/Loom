use super::{Finding, Moment};
use loom_compiler::NodeKind;
use loom_runtime::{controls::Point, identity::InstanceId};
use std::collections::{HashMap, HashSet};

const TOLERANCE: f64 = 1.;

type Key = (InstanceId, String);

#[derive(Default)]
pub(super) struct RowsJump {
    last: HashMap<Key, Point>,
    moved: HashSet<Key>,
    pending: HashMap<Key, Finding>,
}

impl RowsJump {
    pub(super) const NAME: &str = "rows-jump";

    pub(super) fn see(&mut self, frame: &Moment<'_>) -> Vec<Finding> {
        let mut next = HashMap::with_capacity(frame.items.len());
        let mut moved = HashSet::new();
        let mut suspects = HashMap::new();
        let mut wrong = Vec::with_capacity(frame.items.len());
        let still = !(frame.resized || frame.rows_changed || frame.animating);
        for item in &frame.items {
            let key = (item.identity, item.name.clone());
            let mut reported = item.parent.map_or(Point::default(), |parent| wrong[parent]);
            if let Some(&before) = self.last.get(&key).filter(|_| still) {
                let asked = frame
                    .scrolled
                    .filter(|(scroller, _)| item.scrollers.contains(scroller))
                    .map_or(Point::default(), |(_, distance)| distance);
                let off = Point {
                    x: excess(item.origin.x - before.x, -asked.x),
                    y: excess(item.origin.y - before.y, -asked.y),
                };
                if is_far(off, Point::default()) {
                    moved.insert(key.clone());
                    if is_far(off, reported)
                        && !self.moved.contains(&key)
                        && (item.is_painted || !lays_out(item.kind))
                        && frame.shows(item, before)
                    {
                        reported = off;
                        suspects.insert(key.clone(), finding(item, before, asked, frame));
                    }
                }
            }
            wrong.push(reported);
            next.insert(key, item.origin);
        }
        let settled = std::mem::replace(&mut self.pending, suspects)
            .into_iter()
            .filter(|(key, _)| !moved.contains(key))
            .map(|(_, finding)| finding);
        let findings = sorted(settled);
        (self.last, self.moved) = (next, moved);
        findings
    }

    pub(super) fn finish(&mut self) -> Vec<Finding> {
        sorted(std::mem::take(self).pending.into_values())
    }
}

fn sorted(findings: impl Iterator<Item = Finding>) -> Vec<Finding> {
    let mut findings = findings.collect::<Vec<_>>();
    findings.sort_by(|a, b| (a.line, &a.element).cmp(&(b.line, &b.element)));
    findings
}

fn finding(item: &super::Item, before: Point, asked: Point, frame: &Moment<'_>) -> Finding {
    let vertical = (item.origin.y - before.y + asked.y).abs() >= (item.origin.x - before.x + asked.x).abs();
    let (from, to, scrolled) = if vertical {
        (before.y, item.origin.y, asked.y)
    } else {
        (before.x, item.origin.x, asked.x)
    };
    frame.finding(
        RowsJump::NAME,
        item,
        format!("moves {} pt at once although nothing moved it", (to - from).round()),
        &[("before", from.round()), ("after", to.round()), ("scrolled", scrolled.round())],
    )
}

fn lays_out(kind: NodeKind) -> bool {
    use NodeKind::{Hscroll, Hstack, List, Scroll, Spacer, Vstack, Zstack};
    matches!(kind, Vstack | Hstack | Zstack | List | Scroll | Hscroll | Spacer)
}

fn is_far(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() > TOLERANCE || (a.y - b.y).abs() > TOLERANCE
}

fn excess(moved: f64, asked: f64) -> f64 {
    moved - moved.clamp(asked.min(0.), asked.max(0.))
}
