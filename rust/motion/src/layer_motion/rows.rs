use crate::Rect;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RowTrack {
    pub previous: Rect,
    pub target: Rect,
    pub start: Rect,
    pub clip_from: Rect,
    pub clip_to: Rect,
    pub offset: f64,
    pub tolerance: f64,
    pub down: f64,
    pub held: f64,
    pub follow: f64,
    pub distance: f64,
    pub entry: isize,
    pub slides: bool,
    pub resizes: bool,
    pub hosted: bool,
    pub fade_in: bool,
    pub fade_out: bool,
    pub was_clipping: bool,
    pub clips: bool,
    pub inner: bool,
    pub viewport: bool,
    pub visible: bool,
    pub moves: bool,
    pub fades: bool,
    pub holds_parts: bool,
    pub unclip: bool,
    pub reshapes: bool,
    pub allows_clip: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RowPart {
    pub before: Rect,
    pub after: Rect,
    pub opacity: f64,
    pub inner_start: f64,
    pub inner_end: f64,
    pub dx: f64,
    pub dy: f64,
    pub native: bool,
    pub grows: bool,
    pub host_view: bool,
    pub path: u8,
    pub resize: bool,
    pub cancel_position: bool,
    pub fade: u8,
}

const STAYS: isize = 1;
const ENTERS: isize = 2;
const FADES: isize = 4;

fn clip(row: Rect, height: f64, down: f64) -> Rect {
    let y = if down > 0. { row.min_y() } else { row.max_y() - height };
    Rect::new(row.min_x() - row.width(), y, row.width() * 3., height)
}

impl RowTrack {
    pub fn plan(&mut self, entries: &[isize; 128], clipping: &[u8; 32], parts: &mut [RowPart]) {
        let captured = !self.previous.size.width.is_nan();
        let offset = !self.offset.is_nan();
        self.entry = entries[self.slides as usize | (self.resizes as usize) << 1
            | (captured as usize) << 2 | (offset as usize) << 3 | (self.hosted as usize) << 4
            | (self.fade_in as usize) << 5 | ((self.fade_in && self.fade_out) as usize) << 6];
        self.allows_clip = clipping[3 | (self.hosted as usize) << 2 | (self.was_clipping as usize) << 3
            | (self.clips as usize) << 4] != 0;
        let row = self.target;
        let target = row.moved(0., self.held);
        let entering = self.entry & ENTERS != 0;
        let stays = self.entry & STAYS != 0;
        self.moves = if stays { captured } else { entering && offset };
        self.start = if !self.moves { target } else if stays { self.previous } else { target.moved(0., self.offset * self.down) };
        let grows = captured && (self.previous.height() - target.height()).abs() > self.tolerance;
        self.reshapes = grows || captured && (self.previous.width() - target.width()).abs() > self.tolerance;
        self.holds_parts = self.moves && self.reshapes && !entering && self.inner;
        self.clips = self.resizes && grows && self.allows_clip;
        self.unclip = self.resizes && self.was_clipping && !self.clips;
        if self.clips {
            self.clip_from = clip(row, self.previous.height(), self.down);
            self.clip_to = clip(row, row.height(), self.down);
        }
        let distance = self.start.min_y() - target.min_y();
        self.fades = self.entry & FADES != 0;
        self.distance = distance;
        let moves_parts = self.moves && (self.start != target || self.visible);
        let known = |p: &RowPart| !p.before.size.width.is_nan() && !p.after.size.width.is_nan();
        let last = if moves_parts && self.viewport {
            parts.iter().filter(|p| !p.native && known(p)).reduce(|a, b| {
                if a.after.max_y() < b.after.max_y() { b } else { a }
            }).map(|p| (p.after.min_y(), p.before.min_y() - p.after.min_y() - self.held))
        } else { None };
        for part in parts {
            part.fade = if !self.fades || part.opacity <= 0. { 0 } else if part.opacity < 1. { 1 } else { 2 };
            if !self.moves { continue }
            let old = part.before;
            let settled = part.after.moved(0., self.held);
            let matched = known(part);
            if self.viewport && !part.native && (!matched || (old.min_y() - settled.min_y() - distance).abs() < 0.01) {
                self.follow = distance;
            }
            let shift = last.filter(|&(top, _)| part.after.min_y() >= top).map_or(distance, |(_, by)| by);
            part.inner_end = settled.min_y();
            part.inner_start = if matched { old.min_y() } else { settled.min_y() + shift };
            if part.native && stays && !entering && matched {
                part.path = 3;
                part.after = settled;
                part.dx = old.min_x() - settled.min_x();
                part.dy = old.min_y() - settled.min_y();
            } else if !part.native && moves_parts && matched {
                part.path = 2;
                part.cancel_position = self.resizes;
                let grows = self.resizes && part.grows;
                part.before = Rect::new(if self.resizes { old.mid_x() } else { settled.mid_x() },
                    if grows { old.mid_y() } else { old.min_y() }, 0., 0.);
                part.after = Rect::new(settled.mid_x(), if grows { settled.mid_y() } else { settled.min_y() }, 0., 0.);
                part.dx = part.before.min_x() - part.after.min_x();
                part.dy = part.before.min_y() - part.after.min_y() - distance;
            } else {
                part.dy = shift;
                part.path = if entering { 4 } else { 1 };
                part.before = Rect::new(0., shift, 0., self.start.height());
                part.resize = self.resizes && !entering && !part.native && part.host_view
                    && (self.start.height() - target.height()).abs() > 0.25;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(y: f64, height: f64) -> Rect {
        Rect::new(0., y, 50., height)
    }

    fn missing() -> Rect {
        Rect::new(0., 0., f64::NAN, 0.)
    }

    #[test]
    fn a_held_row_shifts_its_target_and_only_holds_inner_parts_during_a_reshape() {
        let target = Rect::new(5., 10., 20., 30.);
        for held in [0., 12.] {
            let mut row = RowTrack { target, held, ..Default::default() };
            row.plan(&[0; 128], &[0; 32], &mut []);
            assert_eq!(row.start, Rect::new(5., 10. + held, 20., 30.));
        }
        for (height, entry, inner, holds) in [(20., STAYS, true, true), (20., STAYS | ENTERS, true, false),
            (30., STAYS, true, false), (20., STAYS, false, false)] {
            let mut row = RowTrack { previous: Rect::new(5., 10., 20., height), target, inner, ..Default::default() };
            row.plan(&[entry; 128], &[0; 32], &mut []);
            assert_eq!(row.holds_parts, holds);
        }
    }

    #[test]
    fn a_row_starts_from_its_old_frame_or_its_offset() {
        let old = frame(10., 20.);
        let start = |entry, previous, offset, down| {
            let mut row = RowTrack { previous, target: frame(100., 20.), down, offset, ..Default::default() };
            row.plan(&[entry; 128], &[0; 32], &mut []);
            row.moves.then_some(row.start)
        };
        assert_eq!(start(STAYS | ENTERS, old, 30., 1.), Some(old));
        assert_eq!(start(STAYS | ENTERS, missing(), 30., 1.), None);
        assert_eq!(start(ENTERS, old, 30., 1.), Some(frame(130., 20.)));
        assert_eq!(start(ENTERS, old, 30., -1.), Some(frame(70., 20.)));
        assert_eq!(start(ENTERS, old, f64::NAN, 1.), None);
        assert_eq!(start(FADES, old, 30., 1.), None);
    }

    #[test]
    fn a_drawn_part_slides_by_its_middle_where_sizes_change() {
        let before = Rect::new(10., 100., 40., 20.);
        let after = Rect::new(50., 160., 60., 80.);
        for (resizes, grows, x, y, end) in [(false, false, 80., 100., 160.), (true, false, 30., 100., 160.), (true, true, 30., 110., 200.)] {
            let mut row = RowTrack { previous: before, target: after, resizes, ..Default::default() };
            let mut part = RowPart { before, after, grows, ..Default::default() };
            row.plan(&[STAYS; 128], &[0; 32], std::slice::from_mut(&mut part));
            assert_eq!(part.path, 2);
            assert_eq!(part.before, Rect::new(x, y, 0., 0.));
            assert_eq!(part.after, Rect::new(80., end, 0., 0.));
            assert_eq!(part.cancel_position, resizes);
        }
    }

    #[test]
    fn a_clip_covers_the_row_from_its_top_edge() {
        let target = Rect::new(10., 100., 50., 40.);
        for (height, down, y) in [(60., 1., 100.), (60., -1., 80.), (0., -1., 140.)] {
            let mut row = RowTrack { previous: frame(100., height), target, down, resizes: true, ..Default::default() };
            row.plan(&[STAYS; 128], &[1; 32], &mut []);
            assert!(row.clips);
            assert_eq!(row.clip_from, Rect::new(-40., y, 150., height));
            assert_eq!(row.clip_to, Rect::new(-40., 100., 150., 40.));
        }
    }

    #[test]
    fn a_native_starts_where_it_was_unless_its_row_enters() {
        let place = Rect::new(4., 60., 8., 8.);
        let native = |entry, previous, before| {
            let mut row = RowTrack { previous, ..Default::default() };
            let mut part = RowPart { before, native: true, ..Default::default() };
            row.plan(&[entry; 128], &[0; 32], std::slice::from_mut(&mut part));
            (part.path == 3).then_some(part.before)
        };
        let old = frame(50., 20.);
        for entry in [STAYS, STAYS | FADES] {
            assert_eq!(native(entry, old, place), Some(place));
            assert_eq!(native(entry, old, missing()), None);
            assert_eq!(native(entry, missing(), place), None);
        }
        for entry in [0, FADES, ENTERS, STAYS | ENTERS] {
            assert_eq!(native(entry, old, place), None);
        }
    }
}
