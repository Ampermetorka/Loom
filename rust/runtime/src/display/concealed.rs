use crate::identity::InstanceId;
use crate::layout::page::PageLayout;

#[derive(Default)]
pub(crate) struct Concealed(Vec<u32>, pub(super) Vec<u32>, pub(super) [f64; 2]);

impl Concealed {
    #[inline(always)]
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty() && self.1.is_empty()
    }

    #[inline(always)]
    pub(super) fn holds(&self, e: u32) -> bool {
        !self.0.is_empty() && self.0.contains(&e)
    }

    pub fn forget(&mut self, e: u32) {
        self.0.retain(|&held| held != e);
        self.1.retain(|&held| held != e);
    }
}

impl PageLayout {
    pub(crate) fn conceal(&mut self, ids: impl IntoIterator<Item = InstanceId>, lifting: impl IntoIterator<Item = InstanceId>, slide: [f64; 2]) -> bool {
        self.ensure_by_identity();
        let mut next = ids.into_iter().filter_map(|id| self.live(id)).collect::<Vec<_>>();
        let mut airborne = Vec::new();
        for e in lifting.into_iter().filter_map(|id| self.live(id)) {
            if !next.contains(&e) {
                airborne.push(e);
                next.push(e);
            }
        }
        next.sort_unstable();
        next.dedup();
        let slide = if airborne.is_empty() { [0.; 2] } else { slide };
        if next == self.concealed.0 && airborne == self.concealed.1 && slide == self.concealed.2 {
            return false;
        }
        self.concealed.1 = airborne;
        self.concealed.2 = slide;
        let before = std::mem::replace(&mut self.concealed.0, next);
        for at in 0..self.concealed.0.len() {
            self.layout.tree.forget_reach(self.concealed.0[at]);
        }
        for e in before {
            self.layout.tree.forget_reach(e);
        }
        true
    }
}
