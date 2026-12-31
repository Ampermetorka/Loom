const BLOCK: usize = 64;
const DENSE_LIMIT: usize = 512;

pub(crate) enum TemplateSlots {
    Dense(Vec<u32>),
    Sparse(Vec<Option<Box<[u32; BLOCK]>>>),
}

impl Default for TemplateSlots {
    fn default() -> Self {
        Self::Dense(Vec::new())
    }
}

impl TemplateSlots {
    pub(crate) fn clear(&mut self) {
        match self {
            Self::Dense(slots) => slots.clear(),
            Self::Sparse(_) => *self = Self::default(),
        }
    }

    #[inline]
    pub(crate) fn get(&self, index: usize) -> u32 {
        match self {
            Self::Dense(slots) => slots.get(index).copied().unwrap_or(0),
            Self::Sparse(blocks) => blocks
                .get(index / BLOCK)
                .and_then(Option::as_deref)
                .map_or(0, |block| block[index % BLOCK]),
        }
    }

    pub(crate) fn entry(&mut self, index: usize, count: usize) -> Option<&mut u32> {
        if index >= count {
            return None;
        }
        if count > DENSE_LIMIT && matches!(self, Self::Dense(slots) if slots.is_empty()) {
            *self = Self::Sparse(vec![None; count.div_ceil(BLOCK)]);
        }
        Some(match self {
            Self::Dense(slots) => {
                if slots.len() <= index {
                    slots.resize(count, 0);
                }
                &mut slots[index]
            }
            Self::Sparse(blocks) => {
                let block = blocks.get_mut(index / BLOCK)?.get_or_insert_with(|| Box::new([0; BLOCK]));
                &mut block[index % BLOCK]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_documents_pay_for_the_blocks_they_visit() {
        let mut slots = TemplateSlots::default();
        let count = 10_889;
        assert!(slots.entry(count, count).is_none());
        for (i, value) in [(BLOCK - 1, 1), (BLOCK, u32::MAX), (count - 1, 7)] {
            assert_eq!(slots.get(i), 0);
            *slots.entry(i, count).unwrap() = value;
        }
        assert_eq!(slots.get(BLOCK - 1), 1);
        assert_eq!(slots.get(BLOCK), u32::MAX);
        assert_eq!(slots.get(BLOCK * 2), 0);
        assert_eq!(slots.get(count - 1), 7);
        assert_eq!(slots.get(usize::MAX), 0);
        let TemplateSlots::Sparse(blocks) = &slots else { panic!() };
        assert_eq!(blocks.iter().flatten().count(), 3);
    }

    #[test]
    fn changing_documents_drops_cached_indices_and_fallbacks() {
        let mut slots = TemplateSlots::default();
        for count in [DENSE_LIMIT, DENSE_LIMIT + 1, DENSE_LIMIT + 1, 2, 2] {
            assert_eq!(slots.get(0), 0);
            assert_eq!(slots.get(1), 0);
            *slots.entry(0, count).unwrap() = u32::MAX;
            *slots.entry(1, count).unwrap() = 2;
            assert_eq!(slots.get(0), u32::MAX);
            assert_eq!(slots.get(1), 2);
            assert!(slots.entry(count, count).is_none());
            assert_eq!(matches!(slots, TemplateSlots::Dense(_)), count <= DENSE_LIMIT);
            slots.clear();
        }
    }
}
