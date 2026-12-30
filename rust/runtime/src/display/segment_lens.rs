use crate::controls::{Point, segments::Touch};
use crate::model::Frame;
use loom_glass::{
    lens::{LensState, SegmentedLens},
    segments::SegmentedLayout,
};

#[derive(Clone, Debug, PartialEq)]
pub struct GlassTitles {
    pub key: u64,
    pub layout: SegmentedLayout,
    pub origin: Point,
}

impl GlassTitles {
    pub fn slots(&self) -> impl Iterator<Item = Frame> + '_ {
        self.layout.pill_frames.iter().map(|pill| Frame {
            x: self.origin.x + pill.x,
            y: self.origin.y + pill.y,
            width: pill.width,
            height: pill.height,
        })
    }
}

pub(super) struct SegmentLens {
    model: SegmentedLens,
    origin: Point,
    applied: usize,
    released: Option<usize>,
    look: Option<LensState>,
}

impl SegmentLens {
    pub fn new(titles: GlassTitles, selected: usize) -> Self {
        Self {
            model: SegmentedLens::new(titles.layout, selected),
            origin: titles.origin,
            applied: selected,
            released: None,
            look: None,
        }
    }

    pub fn place(&mut self, titles: &GlassTitles, selected: usize) {
        self.origin = titles.origin;
        if *self.model.layout() != titles.layout {
            self.model.set_layout(titles.layout.clone(), Some(selected));
            (self.applied, self.released, self.look) = (selected, None, None);
        }
    }

    pub fn follow(&mut self, selected: usize, time: f64) {
        if self.model.pressing() {
            return;
        }
        let shown = self.released.take().unwrap_or(self.applied);
        self.applied = selected;
        if selected != shown {
            self.model.set_selected(selected, true, time, None);
        }
    }

    pub fn touch(&mut self, touch: Touch, time: f64) {
        let local = |p: Point| (p.x - self.origin.x, p.y - self.origin.y);
        match touch {
            Touch::Press(p) => {
                let (x, y) = local(p);
                self.model.mouse_down(x, y, time);
            }
            Touch::Drag(p) => {
                let (x, y) = local(p);
                self.model.mouse_dragged(x, y, time);
            }
            Touch::Release(p) if self.model.pressing() => {
                let (x, y) = local(p);
                self.model.mouse_up(x, y, time);
                self.released = self.model.released_selection();
            }
            Touch::Cancel => self.model.cancel(time),
            Touch::Release(_) | Touch::Scroll(_) | Touch::Reveal(_) => {}
        }
    }

    pub fn advance(&mut self, time: f64) -> bool {
        let look = self.model.state(time);
        self.look = Some(look);
        look.animating
    }

    pub fn look(&self, layout: &SegmentedLayout) -> Option<LensState> {
        self.look.filter(|_| self.model.layout() == layout)
    }
}
