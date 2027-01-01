use super::{Letters, Look, Part, Segment, spot};
use gpui::{App, Bounds, Pixels, ShapedLine, Priority, TextAlign, Window, WindowTextSystem, point, px};
use std::{cell::{Cell, OnceCell}, rc::Rc, sync::Arc};

const NEAR: usize = 8;
const FLING: usize = 64;
const AHEAD: usize = 4;

#[cfg(test)]
thread_local! {
    pub(super) static PREPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) struct KeptLine {
    look: Look,
    lines: OnceCell<Option<Vec<ShapedLine>>>,
}

#[derive(Default)]
pub struct ShownLines {
    lines: Vec<Rc<KeptLine>>,
    expected: Cell<usize>,
    searched: Cell<bool>,
    ahead: Cell<usize>,
}

#[derive(Default)]
pub(super) struct KeptLines {
    last: Rc<ShownLines>,
    now: Vec<Rc<KeptLine>>,
    worker: Option<Rc<Cell<usize>>>,
    backward: bool,
}

impl ShownLines {
    pub(super) fn add(&mut self, shown: &KeptLines) {
        self.lines.extend_from_slice(&shown.now);
    }
}

impl KeptLines {
    pub(super) fn after(last: Rc<ShownLines>) -> Self {
        Self { last, ..Self::default() }
    }

    pub(super) fn scroll(backward: bool) -> Self {
        Self { worker: Some(Rc::default()), backward, ..Self::default() }
    }

    pub(super) fn scrolling(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn near(&self, area: Bounds<Pixels>, clip: Bounds<Pixels>) -> bool {
        if !self.scrolling() { return area.intersects(&clip.dilate(px(48.))); }
        let ahead = if self.backward { area.bottom() <= clip.top() } else { area.top() >= clip.bottom() };
        ahead && area.intersects(&clip.dilate(px(96.)))
    }

    pub(super) fn begin_frame(&mut self) {
        if self.now.is_empty() { return; }
        if let Some(last) = Rc::get_mut(&mut self.last) {
            std::mem::swap(&mut self.now, &mut last.lines);
        } else {
            self.last = Rc::new(ShownLines { lines: std::mem::take(&mut self.now), ..Default::default() });
        }
    }

    pub(super) fn end_frame(&mut self) {
        if let Some(last) = Rc::get_mut(&mut self.last) {
            last.lines.clear();
            last.expected.set(0);
            last.searched.set(false);
            last.ahead.set(0);
        } else {
            self.last = Rc::default();
        }
    }

    pub(super) fn line(&mut self, look: Look, segments: &[Segment], part: &Part, window: &Window) -> &KeptLine {
        let kept = self.find(&look).unwrap_or_else(|| Rc::new(KeptLine { lines: OnceCell::new(), look }));
        kept.lines.get_or_init(|| look.lines(segments, part, window.text_system()));
        self.now.push(kept);
        self.now.last().unwrap()
    }

    pub(super) fn ahead(&mut self, look: Look, window: &Window, cx: &App) {
        if self.last.ahead.get() >= AHEAD { return; }
        if let Some(kept) = self.find(&look) {
            self.now.push(kept);
            return;
        }
        let Some(block) = super::block(look.block) else { return };
        self.last.ahead.set(self.last.ahead.get() + 1);
        let kept = Rc::new(KeptLine { lines: OnceCell::new(), look });
        let pending = Rc::downgrade(&kept);
        if let Some(worker) = &self.worker {
            let Some((_, segments, part)) = block.drawing(look.line) else { return };
            if worker.get() >= AHEAD || segments.len() > 4 || segments.iter().any(|s| s.len > 512 || s.styles.len() > 16) { return; }
            worker.set(worker.get() + 1);
            let worker = worker.clone();
            let segments = segments.to_vec();
            let part = part.clone();
            let system = cx.text_system().clone();
            let task = cx.background_executor().spawn_with_priority(Priority::Low, async move {
                look.lines(&segments, &part, &WindowTextSystem::new(system))
            });
            self.now.push(kept);
            cx.spawn_with_priority(Priority::Low, async move |_| {
                let lines = task.await;
                worker.set(worker.get() - 1);
                if let Some(kept) = pending.upgrade() { let _ = kept.lines.set(lines); }
            }).detach();
            return;
        }
        let block = Arc::downgrade(&block);
        let system = Rc::downgrade(window.text_system());
        self.now.push(kept);
        cx.spawn_with_priority(Priority::Low, async move |_| {
            let (Some(kept), Some(block), Some(system)) = (pending.upgrade(), block.upgrade(), system.upgrade()) else { return };
            if let Some((_, segments, part)) = block.drawing(look.line) {
                kept.lines.get_or_init(|| look.lines(segments, part, &system));
            }
        }).detach();
    }

    fn find(&mut self, look: &Look) -> Option<Rc<KeptLine>> {
        let ShownLines { lines, expected, searched, .. } = &*self.last;
        let from = expected.get();
        if let Some(line) = lines.get(from) && line.look == *look {
            expected.set(from + 1);
            return Some(line.clone());
        }
        let end = lines.len().min(from + NEAR);
        let at = (from + 1..end).chain(from.saturating_sub(NEAR)..from).find(|&at| lines[at].look == *look).or_else(|| {
            if searched.replace(true) { return None; }
            (end..lines.len().min(from + FLING)).find(|&at| lines[at].look == *look)
        })?;
        expected.set(at + 1);
        Some(lines[at].clone())
    }
}

impl KeptLine {
    pub(super) fn paint(&self, baseline: f32, window: &mut Window, cx: &mut App) -> bool {
        let Some(Some(lines)) = self.lines.get() else { return false };
        let emoji = |line: &ShapedLine| line.runs[0].glyphs[0].is_emoji;
        if super::zoomed::settles() && lines.iter().any(emoji) { return false; }
        let origin = point(Pixels::ZERO, px(baseline));
        for line in lines {
            let y = if emoji(line) { super::emoji_spot(origin, window.scale_factor()) } else { spot(origin, line.font_size, window.scale_factor()) }.y;
            if let Err(e) = line.paint(point(Pixels::ZERO, y), Pixels::ZERO, TextAlign::Left, None, window, cx) {
                eprintln!("Loom text: {e}");
            }
        }
        true
    }
}

impl Look {
    fn lines(&self, segments: &[Segment], part: &Part, system: &WindowTextSystem) -> Option<Vec<ShapedLine>> {
        #[cfg(test)]
        PREPARED.set(PREPARED.get() + 1);
        let font = &segments.iter().find_map(|s| s.styles.first())?.1.font;
        let (mut lines, mut letters) = (Vec::new(), Letters::default());
        self.gather::<true>(segments, part, 0., &mut letters, |letters, _| {
            lines.extend(letters.keep(font, system));
        }).then_some(lines)
    }
}
