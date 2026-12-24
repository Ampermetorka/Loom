
#![allow(dead_code)]

use std::collections::BinaryHeap;

pub const PAGE: u32 = 2048;
pub const SHORT_PAGE_HEIGHT: u32 = 256;
const SHORT_PAGE_LENGTH: u32 = 512;
pub const GUTTER: u32 = 2;
pub const PREPARED_IDLE_SWEEPS: u32 = 1;
pub const PREPARED_COPY_CAP: usize = 32;
pub const CLOSED_PICTURES_BUDGET: usize = 16 * 1024 * 1024;
pub const WHOLE_PICTURE_BYTES: usize = 256 * 1024;
pub(crate) const MIN_LAYER_BUDGET: usize = 32 * 1024 * 1024;
pub(crate) const MAX_LAYER_BUDGET: usize = 256 * 1024 * 1024;
pub(crate) const MIN_POOL_BUDGET: usize = 48 * 1024 * 1024;
pub(crate) const MAX_POOL_BUDGET: usize = 128 * 1024 * 1024;

pub(crate) fn layer_budget(width: u32, height: u32) -> usize {
    let window = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    window.saturating_mul(3).clamp(MIN_LAYER_BUDGET, MAX_LAYER_BUDGET)
}

pub(crate) fn pool_budget(width: u32, height: u32) -> usize {
    let window = (padded(width) as usize)
        .saturating_mul(padded(height) as usize)
        .saturating_mul(4);
    window.saturating_mul(2).clamp(MIN_POOL_BUDGET, MAX_POOL_BUDGET)
}

pub fn padded(extent: u32) -> u32 {
    extent.saturating_add(2 * GUTTER)
}

const PAGE_HEIGHTS: [u32; 5] = [SHORT_PAGE_HEIGHT, 512, 1024, 1280, PAGE];
const GAP_HEIGHTS: [u32; 5] = [64, 128, 256, 512, 1024];

#[derive(Default)]
pub struct ScratchLevel {
    pub recent: [Option<usize>; 2],
    available: [Vec<usize>; PAGE_HEIGHTS.len()],
    gaps: [BinaryHeap<(u32, u32, usize)>; GAP_HEIGHTS.len()],
}

impl ScratchLevel {
    fn bucket(height: u32) -> usize {
        PAGE_HEIGHTS.partition_point(|page| *page <= height) - 1
    }

    pub fn add(&mut self, index: usize, height: u32) {
        self.recent = [Some(index), self.recent[0]];
        self.available[Self::bucket(height)].push(index);
    }

    pub fn take(&mut self, needed: u32) -> Option<usize> {
        self.available[Self::bucket(needed)..].iter_mut().find_map(Vec::pop)
    }

    pub fn remember(&mut self, index: usize, height: u32, shelf: &ScratchShelf) {
        let bottom = shelf.y + shelf.row_height;
        let spaces = [
            (shelf.length - shelf.x, height - shelf.y),
            (shelf.length, height - bottom),
            (shelf.gap.width, shelf.gap.height),
        ];
        if let Some((width, free)) = spaces
            .into_iter()
            .filter(|&(w, h)| w > 2 * GUTTER && h >= GAP_HEIGHTS[0])
            .max_by_key(|&(w, h)| w * h)
        {
            let bucket = Self::gap_class(free);
            self.gaps[bucket].push((width, free, index));
        }
    }

    fn gap_class(height: u32) -> usize {
        GAP_HEIGHTS
            .partition_point(|&h| h <= height)
            .saturating_sub(1)
    }

    fn gap_bucket(&self, w: u32, h: u32) -> Option<usize> {
        let (width, height) = (padded(w), padded(h));
        let needed = Self::gap_class(height);
        (needed..self.gaps.len()).find(|&bucket| {
            self.gaps[bucket]
                .peek()
                .is_some_and(|&(w, h, _)| w >= width && h >= height)
        })
    }

    pub fn has_gap(&self, w: u32, h: u32) -> bool {
        self.gap_bucket(w, h).is_some()
    }

    pub fn take_gap(&mut self, w: u32, h: u32) -> Option<usize> {
        let bucket = self.gap_bucket(w, h)?;
        self.gaps[bucket].pop().map(|(_, _, index)| index)
    }

    pub fn clear(&mut self) {
        self.recent = [None; 2];
        for pages in &mut self.available {
            pages.clear();
        }
        for gaps in &mut self.gaps {
            gaps.clear();
        }
    }
}

pub fn deferred_count<T>(entries: &[(Option<T>, u64)]) -> usize {
    entries.partition_point(|(texture, _)| texture.is_none())
}

pub fn return_target<T>(entries: &mut Vec<(Option<T>, u64)>, mut texture: Option<T>, frame: u64) {
    if texture.is_none() {
        let first = deferred_count(entries);
        if let Some((available, _)) = entries.get_mut(first) {
            texture = available.take();
        }
    }
    entries.push((texture, frame));
}

pub fn take_target<T>(entries: &mut Vec<(Option<T>, u64)>, defer: bool) -> Option<Option<T>> {
    let (mut texture, _) = entries.pop()?;
    if defer
        && texture.is_some()
        && let Some(last) = deferred_count(entries).checked_sub(1)
    {
        std::mem::swap(&mut entries[last].0, &mut texture);
    }
    Some(texture)
}

#[derive(Default)]
struct ScratchGap {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl ScratchGap {
    fn remember(&mut self, x: u32, y: u32, width: u32, height: u32) {
        if width <= 2 * GUTTER || height <= 2 * GUTTER {
            return;
        }
        if self.x + self.width == x && self.y == y && self.height == height {
            self.width += width;
        } else if width * height > self.width * self.height {
            *self = Self {
                x,
                y,
                width,
                height,
            };
        }
    }

    fn take(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w > self.width || h > self.height {
            return None;
        }
        let at = (self.x + GUTTER, self.y + GUTTER);
        let right = (self.width - w) * self.height;
        let below = (self.height - h) * self.width;
        if right >= below {
            self.x += w;
            self.width -= w;
        } else {
            self.y += h;
            self.height -= h;
        }
        Some(at)
    }
}

pub struct ScratchShelf {
    length: u32,
    pub needed: u32,
    x: u32,
    y: u32,
    row_height: u32,
    gap: ScratchGap,
}

impl Default for ScratchShelf {
    fn default() -> Self {
        Self::new(PAGE)
    }
}

impl ScratchShelf {
    pub fn new(length: u32) -> Self {
        Self {
            length,
            needed: 0,
            x: 0,
            y: 0,
            row_height: 0,
            gap: ScratchGap::default(),
        }
    }

    pub fn alloc(&mut self, height: u32, w: u32, h: u32) -> Option<(u32, u32)> {
        let (w, h) = (padded(w), padded(h));
        if w > self.length || h > height {
            return None;
        }
        let wrap = self.x + w > self.length;
        let y = if wrap { self.y + self.row_height } else { self.y };
        if (wrap || y + h > height)
            && let Some(at) = self.gap.take(w, h)
        {
            return Some(at);
        }
        if y + h > height {
            return None;
        }
        if wrap {
            self.gap
                .remember(self.x, self.y, self.length - self.x, self.row_height);
            self.y = y;
            self.x = 0;
            self.row_height = 0;
        } else if h < self.row_height {
            self.gap.remember(self.x, y + h, w, self.row_height - h);
        } else if h > self.row_height {
            self.gap
                .remember(0, y + self.row_height, self.x, h - self.row_height);
        }
        let at = (self.x + GUTTER, self.y + GUTTER);
        self.x += w;
        self.row_height = self.row_height.max(h);
        self.needed = self.needed.max(self.y + self.row_height);
        Some(at)
    }
}

pub fn scratch_page_length(window: u32) -> u32 {
    if window == 0 {
        return PAGE;
    }
    padded(window)
        .min(PAGE)
        .next_multiple_of(SHORT_PAGE_HEIGHT)
        .max(SHORT_PAGE_LENGTH)
}

pub fn scratch_page_height(padded_height: u32) -> u32 {
    PAGE_HEIGHTS.into_iter().find(|page| *page >= padded_height).unwrap_or(PAGE)
}

pub fn is_tall(padded_width: u32, padded_height: u32) -> bool {
    padded_height > PAGE / 2 && padded_width <= PAGE_HEIGHTS[3] && padded_width < padded_height
}

fn changing_step(extent: u32) -> u32 {
    (extent.next_power_of_two() / 16).max(8)
}

pub fn changing_target_side(extent: u32, window: u32) -> u32 {
    let whole = padded(window);
    if window > 0 && extent <= whole && u64::from(extent) * 4 >= u64::from(whole) * 3 {
        whole
    } else {
        extent.next_multiple_of(2 * changing_step(extent))
    }
}

pub fn changed_slightly(from: (u32, u32), to: (u32, u32)) -> bool {
    from.0.abs_diff(to.0) <= changing_step(to.0) && from.1.abs_diff(to.1) <= changing_step(to.1)
}

pub fn scratch_page_bytes(height: u32) -> usize {
    PAGE as usize * height as usize * 4
}

pub fn scratch_reuse_heights(needed: u32) -> impl Iterator<Item = u32> {
    PAGE_HEIGHTS.into_iter().filter(move |height| *height >= needed)
}

pub fn scratch_page_fits(allocated: u32, needed: u32) -> bool {
    allocated >= needed && allocated <= PAGE
}

pub fn oversized_scratch_bytes(allocated: u32, padded_height: u32) -> usize {
    let needed = scratch_page_height(padded_height);
    if allocated > needed {
        scratch_page_bytes(allocated) - scratch_page_bytes(needed)
    } else {
        0
    }
}

pub fn pixmap_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_levels_reuse_each_target_once_and_prefer_a_close_fit() {
        let mut level = ScratchLevel::default();
        level.add(0, 512);
        level.add(3, 256);
        level.add(6, 1024);
        level.add(9, 512);
        assert_eq!(level.recent, [Some(9), Some(6)]);
        assert_eq!(level.take(2048), None);
        assert_eq!(level.take(256), Some(3));
        assert_eq!(level.take(512), Some(9));
        assert_eq!(level.take(256), Some(0));
        assert_eq!(level.take(512), Some(6));
        assert_eq!(level.take(256), None);
        level.add(10, 2048);
        level.clear();
        assert_eq!(level.recent, [None, None]);
        assert_eq!(level.take(256), None);
    }

    #[test]
    fn a_deferred_target_reserves_a_size_without_moving_the_expiry_dates() {
        let mut entries = Vec::new();
        return_target(&mut entries, Some(11), 1);
        return_target(&mut entries, None, 2);
        return_target(&mut entries, Some(12), 2);
        return_target(&mut entries, None, 3);
        assert_eq!(deferred_count(&entries), 2);
        assert_eq!(
            entries.iter().map(|x| x.1).collect::<Vec<_>>(),
            [1, 2, 2, 3]
        );
        assert_eq!(take_target(&mut entries, true), Some(None));
        assert_eq!(deferred_count(&entries), 1);
        entries.retain(|(_, frame)| *frame >= 2);
        assert_eq!(deferred_count(&entries), 0);
        let mut ids = [
            take_target(&mut entries, true),
            take_target(&mut entries, false),
        ];
        ids.sort();
        assert_eq!(ids, [Some(Some(11)), Some(Some(12))]);
        assert_eq!(take_target(&mut entries, true), None);
    }

    #[test]
    fn a_real_target_precedes_a_deferred_one_when_no_shelf_fits() {
        let mut entries = Vec::new();
        return_target(&mut entries, Some(11), 1);
        return_target(&mut entries, None, 1);
        assert_eq!(take_target(&mut entries, false), Some(Some(11)));
        assert_eq!(take_target(&mut entries, false), Some(None));
        assert_eq!(take_target(&mut entries, false), None);
    }

    #[test]
    fn older_shelves_leave_both_gutters_and_never_lose_a_gap_on_a_miss() {
        let mut level = ScratchLevel::default();
        let mut shelf = ScratchShelf::default();
        assert_eq!(shelf.alloc(256, 1200, 200), Some((2, 2)));
        level.remember(4, 256, &shelf);
        assert_eq!(level.take_gap(841, 1), None);
        assert_eq!(level.take_gap(840, 253), None);
        assert_eq!(level.take_gap(800, 200), Some(4));
        assert_eq!(level.take_gap(1, 1), None);
        assert_eq!(shelf.alloc(256, 800, 200), Some((1206, 2)));
        level.remember(4, 256, &shelf);
        assert_eq!(level.take_gap(36, 252), Some(4));
        assert_eq!(shelf.alloc(256, 36, 252), Some((2010, 2)));
        level.remember(4, 256, &shelf);
        assert_eq!(level.take_gap(1, 1), None);
    }

    #[test]
    fn older_shelves_count_only_the_height_left_below_the_last_wrap() {
        let mut level = ScratchLevel::default();
        let mut shelf = ScratchShelf::default();
        assert_eq!(shelf.alloc(1024, 1800, 300), Some((2, 2)));
        assert_eq!(shelf.alloc(1024, 600, 400), Some((2, 306)));
        level.remember(7, 1024, &shelf);
        assert_eq!(level.take_gap(800, 800), None);
        assert_eq!(level.take_gap(800, 508), Some(7));
        assert_eq!(shelf.alloc(1024, 800, 508), Some((606, 306)));
        level.remember(7, 1024, &shelf);
        level.clear();
        assert_eq!(level.take_gap(1, 1), None);
    }

    #[test]
    fn older_shelves_match_height_before_width_without_taking_a_nested_target() {
        let mut level = ScratchLevel::default();
        for (index, height, width) in [(0, 1024, 1100), (1, 256, 1400), (2, 256, 1200)] {
            let mut shelf = ScratchShelf::default();
            assert!(shelf.alloc(height, width, 200).is_some());
            level.add(index, height);
            level.remember(index, height, &shelf);
        }
        assert_eq!(level.take_gap(800, 200), Some(2));
        assert_eq!(level.take_gap(800, 200), Some(0));
        assert_eq!(level.take(1024), Some(0));
        assert_eq!(level.take_gap(600, 200), Some(1));
        assert_eq!(level.take_gap(1, 1), None);
    }

    #[test]
    fn failed_wrap_leaves_room_for_a_narrow_slot() {
        let mut page = ScratchShelf::default();
        assert_eq!(page.alloc(256, 1200, 200), Some((2, 2)));
        assert_eq!(page.alloc(256, 2000, 200), None);
        assert_eq!(page.alloc(256, 800, 200), Some((1206, 2)));
        assert_eq!(page.needed, 204);
        assert_eq!(page.alloc(256, 2000, 48), Some((2, 206)));
        assert_eq!(page.needed, 256);
        assert_eq!(page.alloc(256, 2000, 1), None);
    }

    #[test]
    fn using_a_gap_before_wrapping_keeps_the_next_row_whole() {
        let mut page = ScratchShelf::new(1024);
        assert_eq!(page.alloc(1024, 612, 596), Some((2, 2)));
        assert_eq!(page.alloc(1024, 404, 196), Some((618, 2)));
        assert_eq!(page.alloc(1024, 404, 396), Some((618, 202)));
        assert_eq!(page.needed, 600);
        assert_eq!(page.alloc(1024, 1020, 420), Some((2, 602)));
        assert_eq!(page.needed, 1024);
        assert_eq!(page.alloc(1024, 1, 1), None);
    }

    #[test]
    fn shorter_neighbors_share_the_space_below_them() {
        let mut page = ScratchShelf::default();
        assert_eq!(page.alloc(1024, 1020, 1000), Some((2, 2)));
        assert_eq!(page.alloc(1024, 508, 396), Some((1026, 2)));
        assert_eq!(page.alloc(1024, 508, 396), Some((1538, 2)));
        assert_eq!(page.alloc(1024, 1021, 600), None);
        assert_eq!(page.alloc(1024, 1020, 601), None);
        assert_eq!(page.alloc(1024, 1020, 600), Some((1026, 402)));
        assert_eq!(page.alloc(1024, 1, 17), None);
        assert_eq!(page.needed, 1004);
    }

    #[test]
    fn a_taller_neighbor_leaves_a_strip_under_the_previous_tiles() {
        let mut page = ScratchShelf::new(1024);
        assert_eq!(page.alloc(512, 252, 300), Some((2, 2)));
        assert_eq!(page.alloc(512, 252, 260), Some((258, 2)));
        assert_eq!(page.alloc(512, 508, 508), Some((514, 2)));
        assert_eq!(page.alloc(512, 252, 204), Some((2, 306)));
        assert_eq!(page.alloc(512, 252, 204), Some((258, 306)));
        assert_eq!(page.alloc(512, 1, 1), None);
    }

    #[test]
    fn a_wrapped_row_can_still_use_its_predecessors_tail() {
        let mut page = ScratchShelf::new(1024);
        assert_eq!(page.alloc(512, 620, 280), Some((2, 2)));
        assert_eq!(page.alloc(512, 1020, 224), Some((2, 286)));
        assert_eq!(page.alloc(512, 396, 280), Some((626, 2)));
        assert_eq!(page.alloc(512, 1, 1), None);
    }

    #[test]
    fn older_pages_offer_the_space_below_a_row_at_its_exact_height() {
        let mut level = ScratchLevel::default();
        let mut page = ScratchShelf::default();
        assert_eq!(page.alloc(1024, 2020, 668), Some((2, 2)));
        level.remember(7, 1024, &page);
        assert_eq!(level.take_gap(2000, 349), None);
        assert_eq!(level.take_gap(2000, 348), Some(7));
        assert_eq!(page.alloc(1024, 2000, 348), Some((2, 674)));
        assert_eq!(page.needed, 1024);
    }

    #[test]
    fn mixed_slots_keep_their_gutters_on_every_page_size() {
        let mut seed = 0x5eed_u32;
        let mut pick = |limit| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            1 + (seed >> 8) % limit
        };
        for length in (SHORT_PAGE_LENGTH..=PAGE).step_by(256) {
            for height in PAGE_HEIGHTS {
                for _ in 0..32 {
                    let mut page = ScratchShelf::new(length);
                    let mut slots = Vec::new();
                    let mut level = ScratchLevel::default();
                    for _ in 0..64 {
                        let (w, h) = (pick(length), pick(height));
                        level.remember(0, height, &page);
                        let promised = level.take_gap(w, h).is_some();
                        level.clear();
                        let Some((x, y)) = page.alloc(height, w, h) else {
                            assert!(!promised);
                            continue;
                        };
                        let (left, top) = (x - GUTTER, y - GUTTER);
                        let (right, bottom) = (x + w + GUTTER, y + h + GUTTER);
                        assert!(right <= length && bottom <= page.needed && page.needed <= height);
                        for &(l, t, r, b) in &slots {
                            assert!(right <= l || bottom <= t || left >= r || top >= b);
                        }
                        slots.push((left, top, right, bottom));
                    }
                }
            }
        }
    }

    #[test]
    fn short_slots_use_quarter_megabyte_pages() {
        assert_eq!(scratch_page_height(padded(32)), SHORT_PAGE_HEIGHT);
        assert_eq!(scratch_page_height(SHORT_PAGE_HEIGHT), SHORT_PAGE_HEIGHT);
        assert_eq!(scratch_page_bytes(SHORT_PAGE_HEIGHT), 2 * 1024 * 1024);
        assert_eq!(scratch_page_bytes(PAGE), 16 * 1024 * 1024);
    }

    #[test]
    fn changing_targets_round_up_by_a_quarter_at_most() {
        let side = |extent| changing_target_side(extent, 0);
        let mut last = 0;
        for extent in 1..=16384 {
            let rounded = side(extent);
            assert!(rounded >= extent && rounded >= last && rounded <= 16384);
            assert!(rounded - extent < 16.max(extent / 4 + 1), "{extent} became {rounded}");
            assert_eq!(side(rounded), rounded);
            last = rounded;
        }
        assert_eq!((897..=1024).map(side).max(), Some(1024));
        assert_eq!((2049..=2560).map(side).min(), Some(2560));
    }

    #[test]
    fn a_changing_target_that_covers_most_of_the_window_gets_its_size() {
        for window in [200, 1040, 1920, 2720, 5120] {
            let full = padded(window);
            for extent in 1..=full + 2000 {
                let side = changing_target_side(extent, window);
                assert!(side >= extent, "{extent} of {window} became {side}");
                let covers = extent <= full && extent * 4 >= full * 3;
                assert_eq!(side, if covers { full } else { changing_target_side(extent, 0) });
            }
        }
    }

    #[test]
    fn slight_changes_are_smaller_than_a_step_on_both_sides() {
        assert!(changed_slightly((962, 2490), (964, 2493)));
        assert!(changed_slightly((1010, 2724), (962, 2490)));
        assert!(!changed_slightly((1044, 2724), (962, 2490)));
        assert!(!changed_slightly((1044, 2724), (1044, 1200)));
        assert!(!changed_slightly((200, 200), (962, 2490)));
    }

    #[test]
    fn a_page_is_the_shortest_that_fits() {
        let heights = [(257, 512), (padded(380), 512), (513, 1024), (padded(580), 1024), (1025, 1280), (1280, 1280), (1281, PAGE), (PAGE + 4, PAGE)];
        for (needed, height) in heights {
            assert_eq!(scratch_page_height(needed), height);
        }
        assert_eq!(scratch_page_bytes(512), 4 * 1024 * 1024);
        assert_eq!(scratch_page_bytes(1024), 8 * 1024 * 1024);
    }

    #[test]
    fn a_tall_slot_lies_on_its_side_in_a_shorter_page() {
        assert!(is_tall(1100, 1900));
        assert_eq!(scratch_page_height(1100), 1280);
        assert!(is_tall(400, 1100));
        assert!(!is_tall(1300, 1900));
        assert!(!is_tall(1100, 1100));
        assert!(!is_tall(1200, 1100));
        assert!(!is_tall(400, 1000));
    }

    #[test]
    fn overflowing_short_pages_cost_two_megabytes_each() {
        let before = scratch_page_bytes(SHORT_PAGE_HEIGHT) + scratch_page_bytes(1024);
        let after = scratch_page_bytes(SHORT_PAGE_HEIGHT) * 2;
        assert_eq!(before, 10 * 1024 * 1024);
        assert_eq!(after, 4 * 1024 * 1024);
        assert_eq!(before - after, 6 * 1024 * 1024);
    }

    #[test]
    fn unused_prepared_images_are_not_kept_across_idle_sweeps() {
        assert_eq!(PREPARED_IDLE_SWEEPS, 1);
        assert_eq!(PREPARED_COPY_CAP, 32);
        let copies_before = PREPARED_COPY_CAP * pixmap_bytes(512, 512);
        let copies_after = pixmap_bytes(512, 512);
        assert_eq!(copies_before, 32 * 1024 * 1024);
        assert_eq!(copies_after, 1024 * 1024);
    }

    #[test]
    fn overflowing_medium_pages_cost_eight_megabytes_each() {
        let needed = scratch_page_height(padded(580));
        assert_eq!(needed, 1024);
        let before = scratch_page_bytes(1024) + scratch_page_bytes(PAGE);
        let after = scratch_page_bytes(1024) * 2;
        assert_eq!(before, 24 * 1024 * 1024);
        assert_eq!(after, 16 * 1024 * 1024);
        assert_eq!(before - after, 8 * 1024 * 1024);
        assert_eq!(oversized_scratch_bytes(PAGE, padded(580)), 8 * 1024 * 1024);
    }

    #[test]
    fn scratch_reuse_prefers_the_smallest_fitting_page() {
        let heights = |needed| scratch_reuse_heights(needed).collect::<Vec<_>>();
        assert_eq!(heights(SHORT_PAGE_HEIGHT), [SHORT_PAGE_HEIGHT, 512, 1024, 1280, PAGE]);
        assert_eq!(heights(1024), [1024, 1280, PAGE]);
        assert_eq!(heights(PAGE), [PAGE]);
        assert!(scratch_page_fits(1024, SHORT_PAGE_HEIGHT));
        assert!(!scratch_page_fits(SHORT_PAGE_HEIGHT, 1024));
    }

    #[test]
    fn four_overflowing_medium_pages_drop_thirty_two_megabytes() {
        let pages = 4;
        let before = scratch_page_bytes(1024) + pages * scratch_page_bytes(PAGE);
        let after = (pages + 1) * scratch_page_bytes(1024);
        assert_eq!(before, 72 * 1024 * 1024);
        assert_eq!(after, 40 * 1024 * 1024);
        assert_eq!(before - after, 32 * 1024 * 1024);
    }

    #[test]
    fn multi_shelf_short_slots_need_the_used_page_height() {
        let shelf = padded(200);
        assert_eq!(shelf, 204);
        assert_eq!(scratch_page_height(shelf), SHORT_PAGE_HEIGHT);
        let used = shelf * 2;
        assert_eq!(used, 408);
        assert_eq!(scratch_page_height(used), 512);
        assert!(scratch_page_fits(1024, used));
        assert!(!scratch_page_fits(SHORT_PAGE_HEIGHT, used));
    }

    #[test]
    fn short_slots_do_not_keep_a_sixteen_megabyte_page() {
        let before = scratch_page_bytes(PAGE);
        let after = scratch_page_bytes(SHORT_PAGE_HEIGHT);
        assert_eq!(before, 16 * 1024 * 1024);
        assert_eq!(after, 2 * 1024 * 1024);
        assert_eq!(oversized_scratch_bytes(PAGE, padded(200)), 14 * 1024 * 1024);
        assert_eq!(
            oversized_scratch_bytes(1024, padded(200)),
            6 * 1024 * 1024
        );
    }

    #[test]
    fn budgets_clamp_at_tiny_zero_and_overflow_sizes() {
        for (w, h) in [(0, 0), (1, 1), (640, 480)] {
            assert_eq!(layer_budget(w, h), MIN_LAYER_BUDGET);
            assert_eq!(pool_budget(w, h), MIN_POOL_BUDGET);
        }
        assert_eq!(layer_budget(u32::MAX, u32::MAX), MAX_LAYER_BUDGET);
        assert_eq!(pool_budget(u32::MAX, u32::MAX), MAX_POOL_BUDGET);
        assert_eq!(layer_budget(8192, 4320), MAX_LAYER_BUDGET);
        assert_eq!(pool_budget(8192, 4320), MAX_POOL_BUDGET);
    }

    #[test]
    fn budgets_scale_across_window_sizes() {
        let whole = |w, h| pixmap_bytes(padded(w), padded(h));
        let three_full_pages = 3 * scratch_page_bytes(PAGE);
        for (w, h, expected_layer, expected_pool) in [
            (1520, 2720, pixmap_bytes(1520, 2720) * 3, MIN_POOL_BUDGET),
            (3600, 2720, pixmap_bytes(3600, 2720) * 3, whole(3600, 2720) * 2),
            (4800, 2720, pixmap_bytes(4800, 2720) * 3, whole(4800, 2720) * 2),
            (5120, 2880, pixmap_bytes(5120, 2880) * 3, whole(5120, 2880) * 2),
        ] {
            assert_eq!(layer_budget(w, h), expected_layer);
            assert_eq!(pool_budget(w, h), expected_pool);
            assert!(pool_budget(w, h) >= three_full_pages);
        }
        let five_k = pixmap_bytes(5120, 2880);
        assert!(layer_budget(5120, 2880) >= 3 * five_k);
        assert!(pool_budget(5120, 2880) >= 2 * five_k);
    }
}
