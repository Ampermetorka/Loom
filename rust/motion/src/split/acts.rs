use super::{
    Accessory, Docked, Drag, Drawing, Host, Insets, Mode, PanePlace, Point, Proportion, Rect, Request, Split, Step,
    TrailingHost,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Notice,
    Layout,
    Run,
    Rest,
    BeginResize,
    EndResize,
    Own(u64),
    WillAppear(u64, bool),
    DidAppear(u64, bool),
    WillDisappear(u64, bool),
    DidDisappear(u64, bool),
    Remove(Removal),
    Raise(u64),
    Resume(Option<u64>),
    Shift(u64, f64),
    Host { reserved: Option<f64>, docks: bool },
    Slot(u64, PanePlace),
    Overlay(u64, bool),
    Dock { pane: u64, reserves: bool },
    Draw(Option<Drawing>),
    Place(u64, Rect),
    PlaceDock(Rect),
    Hold(Rect),
    Mount(u64, Rect),
    Cursor,
    Resize(Point),
    Fold(bool),
    Release,
    Forget(u64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub pane: u64,
    pub leaves: bool,
    pub is_silent: bool,
    pub animated: bool,
    pub is_current: bool,
    pub empties: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Look,
    Insert { pane: u64, index: usize, proportion: Proportion, frame: Rect, is_fixed: bool },
    Remove(u64),
    Fix(u64, bool),
    Resize(u64, Proportion),
    Accessory(Accessory, f64),
    Mode(Mode),
    Range(Mode, Proportion),
    Fold,
    Slide { animated: bool, folds: bool },
    BeginSlide,
    FollowWidth,
    FollowPanes,
    Arrange,
    Dock(TrailingHost),
    Draw,
    Step,
    Drag(Drag, bool),
    Release,
    Request(Request, Docked),
    Resume(Docked),
}

impl Split {
    pub fn take_acts(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.acts)
    }

    pub fn act_count(&self) -> usize {
        self.acts.len()
    }

    pub fn tell(&mut self, host: Host, ask: Ask, panes: &[Option<Insets>]) {
        self.set_host(host);
        match ask {
            Ask::Insert { pane, index, proportion, frame, is_fixed } => {
                self.insert(pane, index, proportion, frame);
                self.set_fixed(pane, is_fixed);
            }
            Ask::Remove(pane) => self.remove(pane),
            _ => {}
        }
        for (pane, insets) in self.panes.iter_mut().zip(panes) {
            pane.insets = pane.insets.filter(|_| insets.is_some());
        }
        match ask {
            Ask::Look => {}
            Ask::Insert { .. } | Ask::Remove(_) | Ask::Draw => self.draw_acts(),
            Ask::Fix(pane, is_fixed) => self.set_fixed(pane, is_fixed),
            Ask::Resize(pane, proportion) => self.set_proportion(pane, proportion),
            Ask::Accessory(accessory, width) => self.set_accessory(accessory, width),
            Ask::Mode(mode) => self.set_mode(mode),
            Ask::Range(mode, range) => self.set_range(mode, range),
            Ask::Fold => self.fold(),
            Ask::Slide { animated, folds } => self.slide(animated, folds),
            Ask::BeginSlide => self.begin_slide(),
            Ask::FollowWidth => self.follow_width(),
            Ask::FollowPanes => self.follow_panes(),
            Ask::Arrange => {
                self.arrange(panes);
                self.place_acts(0);
            }
            Ask::Dock(host) => self.dock_acts(host),
            Ask::Step => self.step(),
            Ask::Drag(drag, is_allowed) => self.drag_acts(drag, is_allowed),
            Ask::Release => {
                if self.release() {
                    self.acts.push(Act::Release);
                    self.finish_steps();
                    self.draw_acts();
                }
            }
            Ask::Request(request, docked) => self.request_acts(request, docked),
            Ask::Resume(docked) => {
                if let Some(request) = self.take_queued() {
                    self.request_acts(request, docked);
                }
            }
        }
        self.finish_steps();
        let (kept, gone) = std::mem::take(&mut self.named).into_iter().partition(|&pane| self.holds(pane));
        self.named = kept;
        self.acts.extend(gone.into_iter().map(Act::Forget));
    }

    fn finish_steps(&mut self) {
        while let Some(step) = self.next_step() {
            let act = match step {
                Step::Notice => Act::Notice,
                Step::Layout => Act::Layout,
                Step::Move if self.host.awaits_layout || !self.has_content() => Act::Layout,
                Step::Move => {
                    self.place_acts(self.panes.len() - 1);
                    continue;
                }
                Step::Shift => {
                    self.shift_acts();
                    continue;
                }
                Step::Run => Act::Run,
                Step::Rest => Act::Rest,
                Step::BeginResize => Act::BeginResize,
                Step::EndResize => Act::EndResize,
                Step::Own(pane) => Act::Own(pane),
                Step::WillAppear(pane, animated) => Act::WillAppear(pane, animated),
                Step::DidAppear(pane, animated) => Act::DidAppear(pane, animated),
                Step::WillDisappear(pane, animated) => Act::WillDisappear(pane, animated),
                Step::DidDisappear(pane, animated) => Act::DidDisappear(pane, animated),
                Step::Detach(pane) => {
                    self.remove_acts(Removal { pane, is_silent: true, ..Removal::default() });
                    continue;
                }
                Step::Remove { pane, leaves, animated } => {
                    self.remove_acts(Removal { pane, leaves, animated, ..Removal::default() });
                    continue;
                }
                Step::Raise(pane) => Act::Raise(pane),
                Step::Resume => Act::Resume(self.queued()),
            };
            self.acts.push(act);
        }
    }

    fn place_acts(&mut self, first: usize) {
        let trailing = self.trailing();
        let reserves = trailing.reserved.is_some() && self.host.has_owner;
        if self.has_content() && !trailing.is_suspended && self.host.has_owner {
            self.acts.push(Act::Host { reserved: trailing.reserved, docks: trailing.pane.is_some() });
        }
        for index in first..self.panes.len() {
            let place = self.place(index);
            if place.has_slot {
                self.acts.push(Act::Slot(self.panes[index].id, place));
            }
        }
        let Some(pane) = trailing.pane else {
            return self.draw_acts();
        };
        if reserves {
            self.draw_acts();
        }
        self.acts.extend([Act::Overlay(pane, trailing.overlays), Act::Dock { pane, reserves }]);
    }

    fn dock_acts(&mut self, host: TrailingHost) {
        let Some(pane) = self.trailing().pane else { return };
        let frame = self.dock(host);
        self.draw_acts();
        if !host.is_split {
            self.acts.push(Act::Hold(frame));
        }
        self.acts.push(Act::Mount(pane, frame));
        if !self.mounted.contains(&pane) {
            self.mounted.push(pane);
        }
        self.shift_acts();
        self.replace();
    }

    fn draw_acts(&mut self) {
        let drawing = self.draw();
        self.acts.push(Act::Draw(drawing));
        for pane in self.panes.iter().filter(|pane| pane.insets.is_some()) {
            self.acts.push(Act::Place(pane.id, self.shown_frame(pane)));
        }
        self.acts.extend(self.slot().map(Act::PlaceDock));
    }

    fn shift_acts(&mut self) {
        let width = self.dock_width();
        for &pane in &self.mounted {
            self.acts.push(Act::Shift(pane, self.shift(pane, width)));
        }
    }

    fn remove_acts(&mut self, removal: Removal) {
        let Some(index) = self.mounted.iter().position(|&pane| pane == removal.pane) else { return };
        self.mounted.remove(index);
        let is_empty = self.mounted.is_empty();
        let draws = is_empty && self.undock();
        let is_current = self.current() == Some(removal.pane);
        self.acts.push(Act::Remove(Removal { is_current, empties: is_empty && !draws, ..removal }));
        if draws {
            self.draw_acts();
        }
    }

    fn drag_acts(&mut self, drag: Drag, is_allowed: bool) {
        let dragged = self.drag(drag, is_allowed);
        self.finish_steps();
        if dragged.is_held {
            self.acts.push(Act::Cursor);
        }
        if dragged.resizes {
            self.acts.push(Act::Resize(dragged.point));
            self.acts.extend(self.folds_at(dragged.point.x).map(Act::Fold));
        }
    }

    fn request_acts(&mut self, request: Request, docked: Docked) {
        if !docked.has_current {
            let current = self.current();
            self.mounted.retain(|&pane| Some(pane) != current);
        }
        self.named.extend(request.pane.filter(|pane| !self.named.contains(pane)));
        self.request(request, docked);
    }
}
