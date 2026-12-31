use super::*;
use std::collections::{BTreeMap, HashMap};

pub(crate) struct Attachment {
    pub to: Option<String>,
    pub joint: Option<String>,
    pub target: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Attachments {
    pub specs: BTreeMap<u64, Attachment>,
    pub(super) bases: HashMap<Id, Matrix>,
}

struct Anchor {
    target: usize,
    place: Option<Matrix>,
}

impl Scene {
    pub(crate) fn carry(&mut self, time: f32, joint: impl FnMut(u64, u32, &str) -> Option<Matrix>) {
        let d = &mut self.data;
        d.forget_changed();
        d.attach(time, joint);
        for j in 0..d.changed.len() {
            d.carried.push(d.id(d.changed[j]));
        }
    }
}

impl Tables {
    pub(super) fn standing_basis(&self, i: usize) -> Option<Matrix> {
        let parent = self.placed.get(self.links[i].parent).map(|p| p.world);
        self.attachments.bases.get(&self.id(i)).copied().or(parent)
    }

    pub(super) fn stood(&self, i: usize, local: Matrix) -> Matrix {
        self.standing_basis(i).map_or(local, |base| multiply(base, local))
    }

    pub(super) fn resting(&self, mut i: usize) -> Matrix {
        let mut place = self.nodes[i].pose.matrix();
        loop {
            if let Some(&base) = self.attachments.bases.get(&self.id(i)) {
                return multiply(base, place);
            }
            i = self.links[i].parent;
            if i == NONE {
                return place;
            }
            place = multiply(self.nodes[i].pose.matrix(), place);
        }
    }

    fn model_of(&self, i: usize) -> Option<u32> {
        self.model_slots.get(i).copied().flatten()
    }

    fn model_above(&self, i: usize) -> Option<usize> {
        let parent = |i: usize| Some(self.links[i].parent).filter(|&p| p != NONE);
        std::iter::successors(parent(i), |&i| parent(i)).find(|&i| self.model_of(i).is_some())
    }

    fn anchor(&self, i: usize, spec: &Attachment, joint: &mut impl FnMut(u64, u32, &str) -> Option<Matrix>) -> Option<Anchor> {
        let target = match &spec.to {
            Some(_) => self.resolve(*self.authored.get(&spec.target?)?)?,
            None => self.model_above(i)?,
        };
        let place = match &spec.joint {
            Some(name) => Some(joint(self.keys[target]?, self.model_of(target)?, name)?),
            None => None,
        };
        Some(Anchor { target, place })
    }

    fn depth(&self, i: usize, anchors: &HashMap<usize, Anchor>) -> Option<usize> {
        let above = |&i: &usize| {
            let next = anchors
                .get(&i)
                .map_or(self.links[i].parent, |anchor| anchor.target);
            (next != NONE).then_some(next)
        };
        let depth = std::iter::successors(Some(i), above)
            .take(self.links.len() + 1)
            .count();
        (depth <= self.links.len()).then_some(depth)
    }

    pub(super) fn attach(&mut self, time: f32, mut joint: impl FnMut(u64, u32, &str) -> Option<Matrix>) {
        if self.attachments.specs.is_empty() && self.attachments.bases.is_empty() {
            return;
        }
        let anchors: HashMap<usize, Anchor> = self
            .attachments
            .specs
            .iter()
            .filter_map(|(key, spec)| {
                let i = self.resolve(*self.authored.get(key)?)?;
                Some((i, self.anchor(i, spec, &mut joint)?))
            })
            .collect();
        let mut order: Vec<_> = anchors
            .keys()
            .filter_map(|&i| Some((self.depth(i, &anchors)?, i)))
            .collect();
        order.sort_unstable();

        let mut old = std::mem::take(&mut self.attachments.bases);
        for &(_, i) in &order {
            let id = self.id(i);
            if let Some(base) = old.remove(&id) {
                self.attachments.bases.insert(id, base);
            }
        }
        for i in old
            .into_keys()
            .filter_map(|id| self.resolve(id))
            .collect::<Vec<_>>()
        {
            self.queue(i);
        }
        self.update(time);

        for level in order.chunk_by(|(a, _), (b, _)| a == b) {
            for &(_, i) in level {
                let Anchor { target, place } = anchors[&i];
                let base = place.map_or(self.placed[target].world, |place| {
                    multiply(self.sized(target), place)
                });
                if self.attachments.bases.insert(self.id(i), base) != Some(base) {
                    self.queue(i);
                }
            }
            self.update(time);
        }
    }
}
