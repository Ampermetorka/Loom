use super::{
    Point,
    segments::Transition,
    swift_max, swift_min,
    tab_feedback::{Pill, Pose, Poses, Refresh, Spring, Stretch, selecting, settling},
    tabs::{Choice, Drag, Frames, Geometry, Settings, State, center, lifted},
};
use crate::model::Frame;
use Transition::Immediate;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Lens {
    #[default]
    Flat,
    Native,
    Glass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Report {
    Preview(isize, bool),
    Select(usize, bool),
    Repeat(usize),
    Reorder(usize, usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Attach,
    Leave,
    Hold(bool),
    Grab(bool),
    Pose(usize, Pose, Transition, Option<f64>),
    Mark(Pill, Transition),
    Stretch(Option<Stretch>, Option<Spring>),
    Glow(Option<Point>),
    Lift(usize),
    Carry(Frame),
    Land(Frame, Transition),
    Drop,
    Report(Report),
}
#[derive(Default, Clone, Copy)]
pub struct Item {
    pub rest: Frame,
    pub shown_offset: Option<f64>,
    pub offset: Point,
}
#[derive(Clone, Copy, Default)]
pub struct Group {
    pub key: u64,
    pub settings: Settings,
    pub geometry: Geometry,
    pub origin: Point,
    pub lens: Lens,
    pub locked: bool,
    pub reduced: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Press(Point),
    Drag(Point),
    Release(Point),
    Cancel(bool),
    DisplayChanged,
    Detach,
    DropPickup,
}
#[derive(Clone, Copy, Debug)]
pub struct Timed {
    pub now: f64,
    pub event: Event,
}

#[derive(Default)]
enum Pending {
    #[default]
    None,
    Pickup,
    Reorder(usize),
}

#[derive(Default)]
pub struct Bar {
    pub suppress_stretch: bool,
    pub state: State,
    pub steps: Vec<Step>,
    pub pickup: Option<u64>,
    group: Option<Group>,
    items: Vec<Item>,
    frames: Frames,
    poses: Poses,
    lens: Option<Lens>,
    stretch: Option<Stretch>,
    carried: Frame,
    shown: Vec<(String, f64)>,
    pending: Pending,
}
impl Bar {
    pub fn new(elastic: bool) -> Self {
        let mut b = Self::default();
        b.state.elastic = elastic;
        b
    }
    pub fn pose(&self, i: usize) -> Pose {
        self.state
            .keys()
            .get(i)
            .map(|&k| self.poses.pose(k))
            .unwrap_or_default()
    }
    pub fn show(&mut self, offsets: impl Iterator<Item = f64>) {
        for (item, offset) in self.items.iter_mut().zip(offsets) {
            item.shown_offset = Some(offset);
        }
    }
    fn shown(&self, i: usize) -> f64 {
        let item = self.items[i];
        center(item.rest)
            + self.group.unwrap_or_default().origin.x
            + item.shown_offset.unwrap_or_else(|| self.pose(i).offset)
    }
    fn reduced(&self) -> bool {
        self.group.is_some_and(|g| g.reduced)
    }
    fn settle(&self) -> Transition {
        settling(self.reduced())
    }
    fn native(&self) -> bool {
        self.lens.is_some_and(|l| l != Lens::Flat)
    }
    pub fn hits(&self, p: Point) -> bool {
        let Some(g) = self.group else { return false };
        if g.locked || g.settings.hidden || self.items.is_empty() {
            return false;
        }
        let size = self.state.size();
        let r = swift_min(size.x, size.y) / 2.;
        let dx = p.x - swift_min(swift_max(p.x, r), size.x - r);
        let dy = p.y - swift_min(swift_max(p.y, r), size.y - r);
        dx.hypot(dy) <= r
    }
    pub fn sync(&mut self, g: Group, keys: &[u64], ids: &[&str], items: &[Item]) -> bool {
        if keys.len() != items.len() || ids.len() != items.len() {
            return false;
        }
        let size = Point {
            x: g.geometry.width,
            y: g.geometry.height,
        };
        let change = self.state.change(
            g.settings,
            size,
            keys,
            ids,
            self.group.is_none_or(|old| g.key != old.key),
        );
        // A pure order update keeps the same items, but the reports and poses
        // produced by cancellation must now use the new slot indices.
        let cancels_in_new_order = self.state.reordering().is_some()
            && keys != self.state.keys()
            && !change.rebuilds;
        if (g.locked || change.cancels) && !cancels_in_new_order {
            self.cancel(false);
        }
        self.group = Some(g);
        self.items.clear();
        self.items.extend_from_slice(items);
        self.state.apply(g.settings, size, keys, ids);
        if change.rebuilds {
            self.poses.keep(keys)
        }
        self.frames.update(g.geometry, items.len());
        if cancels_in_new_order {
            self.cancel(false);
        }
        self.steps.push(Step::Attach);
        if g.settings.hidden {
            return true;
        }
        let changed = self.follow_lens();
        let (place, refresh) = self
            .state
            .refresh(change, changed, self.pickup.is_some(), || {
                !self.poses.placed(
                    keys.iter()
                        .copied()
                        .zip(items.iter().map(|i| center(i.rest))),
                    g.geometry.scale,
                )
            });
        if place {
            self.place(Immediate, false)
        }
        match refresh {
            Refresh::Jump => self.select(false, true),
            Refresh::Slide => self.select(true, true),
            Refresh::Follow(reorder) => self.mark(if reorder { self.settle() } else { Immediate }),
        }
        true
    }
    pub fn leave(&mut self) {
        if self.group.is_none() && self.items.is_empty() && self.stretch.is_none() {
            return;
        }
        self.cancel(false);
        self.items.clear();
        self.state.remove_items();
        self.group = None;
        self.steps.push(Step::Leave)
    }
    fn follow_lens(&mut self) -> bool {
        let Some(g) = self.group else { return false };
        if self.lens == Some(g.lens) {
            return false;
        }
        self.finish(Immediate, true);
        self.drop_pickup();
        self.lens = Some(g.lens);
        self.state.glass = g.lens == Lens::Glass;
        for i in 0..self.items.len() {
            self.set_pose(i, None, Some(1.), Immediate, None)
        }
        true
    }
    fn set_pose(
        &mut self,
        i: usize,
        offset: Option<f64>,
        scale: Option<f64>,
        transition: Transition,
        from: Option<f64>,
    ) {
        let key = self.state.keys()[i];
        if self.poses.set(key, offset, scale) || from.is_some() {
            self.steps
                .push(Step::Pose(i, self.poses.pose(key), transition, from))
        }
    }
    fn mark(&mut self, transition: Transition) {
        let Some(group) = self.group else { return };
        let marker = self.state.pill(
            &self.frames.layout(),
            self.native(),
            group.reduced,
            group.origin,
            self.stretch,
            |i| (self.items[i].rest, self.pose(i).offset),
        );
        self.steps.push(Step::Mark(marker, transition))
    }
    fn preview(&mut self, animated: bool) {
        if let Some(i) = self.state.update_preview() {
            self.steps.push(Step::Report(Report::Preview(i, animated)))
        }
    }
    fn select(&mut self, animated: bool, preview: bool) {
        let lens_changed = self.follow_lens();
        let animated = animated && !self.reduced() && !lens_changed;
        let transition = selecting(animated);
        for i in 0..self.items.len() {
            let scale = self.state.item_scale(i, self.native(), self.reduced());
            self.set_pose(i, None, Some(scale), transition, None);
        }
        self.mark(transition);
        if preview {
            self.preview(animated)
        }
    }
    fn place(&mut self, transition: Transition, from_shown: bool) {
        let Some(group) = self.group else { return };
        let dragged = self.state.reordering().map(|g| g.source);
        for i in 0..self.items.len() {
            let item = self.items[i];
            let x = center(item.rest) + group.origin.x;
            let Some(target) = self
                .frames
                .item_center(i, item.rest.width, self.state.gesture())
            else {
                continue;
            };
            let offset = target - x;
            let from = if from_shown {
                self.shown
                    .iter()
                    .rev()
                    .find(|v| v.0 == self.state.ids()[i])
                    .map(|v| v.1 - x)
            } else {
                None
            };
            self.set_pose(
                i,
                Some(offset),
                None,
                if Some(i) == dragged {
                    Immediate
                } else {
                    transition
                },
                from,
            );
            if Some(i) == dragged && self.pickup.is_some() {
                let mut f = item.rest;
                f.x += offset + item.offset.x;
                f.y += item.offset.y;
                self.carried = lifted(f, self.lens == Some(Lens::Native));
                self.steps.push(Step::Carry(self.carried));
            }
        }
        self.poses.place(
            self.state
                .keys()
                .iter()
                .copied()
                .zip(self.items.iter().map(|i| center(i.rest))),
            group.geometry.scale,
        );
    }
    fn stretch(&mut self, p: Point, lift: bool, follow: bool) {
        if self.suppress_stretch {
            return;
        }
        let Some(s) = self.state.bar_stretch(p) else {
            return;
        };
        if follow {
            self.stretch = Some(s);
            let spring = if self.state.glass {
                Some(Spring::BarLift)
            } else {
                lift.then_some(Spring::Lift)
            };
            self.steps.push(Step::Stretch(Some(s), spring))
        }
        if self.state.glass {
            self.steps.push(Step::Glow(Some(p)))
        }
    }
    fn relax(&mut self, animated: bool) {
        if self.stretch.is_none() {
            return;
        }
        if self.state.glass {
            self.steps.push(Step::Glow(None))
        }
        self.steps.push(Step::Stretch(
            None,
            animated.then_some(if self.state.glass {
                Spring::BarDrop
            } else {
                Spring::Drop
            }),
        ));
        self.stretch = animated.then_some(Stretch::default())
    }
    pub fn drop_pickup(&mut self) {
        if self.pickup.take().is_some() {
            self.steps.push(Step::Drop)
        }
    }
    fn finish(&mut self, t: Transition, places: bool) {
        let ended = self.state.end();
        self.relax(ended.is_some() && t != Immediate);
        let Some(g) = ended else { return };
        if places && (g.reorders || g.held_position.is_some()) {
            self.place(t, false)
        }
        if g.reorders {
            self.steps.push(Step::Grab(false));
            if self.pickup.is_some() && t != Immediate {
                self.steps.push(Step::Land(Pill::dropped(self.carried), t))
            } else {
                self.drop_pickup()
            }
        }
        self.steps.push(Step::Hold(false));
    }
    pub fn cancel(&mut self, animated: bool) -> bool {
        let Some(g) = self.state.gesture() else {
            if !animated {
                self.relax(false);
                if self.pickup.is_some() {
                    self.drop_pickup();
                    self.mark(Immediate)
                }
            }
            return false;
        };
        let t = if animated { self.settle() } else { Immediate };
        self.finish(t, true);
        if g.reorders {
            self.mark(t)
        } else {
            self.select(animated, true)
        }
        true
    }
    fn press(&mut self, p: Point, now: f64) -> bool {
        if !self.hits(p) {
            return false;
        }
        self.follow_lens();
        let Some(i) = self.state.item(p, &self.frames.layout(), |i| self.shown(i)) else {
            return false;
        };
        if self.state.gesture().is_some() {
            self.finish(Immediate, true)
        }
        self.drop_pickup();
        let rest = center(self.items[i].rest) + self.group.unwrap().origin.x;
        let layout = self.frames.layout();
        let x = if self.state.allows_reordering() {
            self.shown(i)
        } else {
            center(layout.item_frames[i])
        };
        self.state
            .press(i, p, x, rest + self.pose(i).offset, now, &layout);
        if self.state.gesture().unwrap().held_position.is_some() {
            self.set_pose(i, Some(x - rest), None, Immediate, None)
        }
        self.steps.push(Step::Hold(true));
        self.select(true, true);
        if self.state.stretches() && !self.reduced() {
            self.stretch(p, true, true)
        } else {
            self.relax(false)
        }
        true
    }
    fn drag(&mut self, p: Point, now: f64) -> bool {
        if self.state.gesture().is_none() {
            return false;
        }
        let p = self.state.followed(p);
        if self.state.stretches() {
            if self.reduced() {
                self.relax(false)
            } else {
                self.stretch(p, false, self.state.bar_follows(now))
            }
        }
        match self.state.drag(p, now, &self.frames.layout()) {
            Drag::Still if self.state.stretches() => self.mark(Immediate),
            Drag::Selects(moved) if moved || self.state.stretches() => self.select(false, true),
            Drag::Reorders(true) => {
                self.relax(!self.reduced());
                self.steps.push(Step::Grab(true));
                self.select(false, true);
                self.pending = Pending::Pickup;
            }
            Drag::Reorders(false) => self.move_items(),
            _ => (),
        }
        true
    }
    fn move_items(&mut self) {
        if let Some(g) = self.state.reordering() {
            self.place(self.settle(), false);
            self.mark(if g.source == self.state.selected() {
                Immediate
            } else {
                self.settle()
            })
        }
    }
    fn release(&mut self, p: Point, now: f64) -> bool {
        let Some(pressed) = self.state.gesture() else {
            return false;
        };
        if pressed.reorders {
            if !self.frames.keeps_reorder(p) {
                return self.cancel(true);
            }
            self.shown.clear();
            for i in 0..self.items.len() {
                self.shown
                    .push((self.state.ids()[i].clone(), self.shown(i)))
            }
            self.state.drag(p, now, &self.frames.layout());
            let drag = self.state.reordering().unwrap();
            self.state.reorder(drag);
            self.finish(self.settle(), false);
            self.pending = Pending::Reorder(drag.source);
            if drag.source != drag.destination {
                self.steps
                    .push(Step::Report(Report::Reorder(drag.source, drag.destination)))
            }
            return true;
        }
        if pressed.dragging {
            self.drag(p, now);
        }
        let released = self.state.gesture().unwrap_or(pressed);
        self.finish(self.settle(), true);
        let choice = self.state.choose(released);
        self.select(true, false);
        self.steps.push(Step::Report(match choice {
            Choice::Repeated(i) => Report::Repeat(i),
            Choice::Selected(i) => Report::Select(i, pressed.dragging),
        }));
        self.preview(true);
        true
    }
    pub fn needs_resume(&self) -> bool {
        !matches!(self.pending, Pending::None)
    }
    pub fn resume(&mut self) {
        match std::mem::take(&mut self.pending) {
            Pending::None => (),
            Pending::Pickup => {
                if let Some(g) = self.state.reordering()
                    && !self.reduced()
                {
                    self.pickup = Some(self.state.keys()[g.source]);
                    self.steps.push(Step::Lift(g.source));
                }
                self.move_items();
            }
            Pending::Reorder(source) => {
                if let Some(pickup) = self.pickup
                    && let Some((id, _)) = self.shown.get(source)
                    && let Some(i) = self.state.ids().iter().position(|s| s == id)
                    && self.state.keys()[i] != pickup
                {
                    self.pickup = Some(self.state.keys()[i]);
                    self.steps.push(Step::Lift(i));
                }
                self.place(self.settle(), true);
                self.mark(self.settle());
            }
        }
    }
    pub fn batch(&mut self, events: &[Timed]) -> usize {
        self.steps.clear();
        self.resume();
        for (i, t) in events.iter().enumerate() {
            match t.event {
                Event::Press(p) => {
                    self.press(p, t.now);
                }
                Event::Drag(p) => {
                    self.drag(p, t.now);
                }
                Event::Release(p) => {
                    self.release(p, t.now);
                }
                Event::Cancel(animated) => {
                    self.cancel(animated);
                }
                Event::DisplayChanged => {
                    if self.group.is_some() {
                        self.cancel(false);
                        self.select(false, true)
                    }
                }
                Event::Detach => {
                    self.finish(Immediate, true);
                    self.drop_pickup();
                    self.lens = None;
                    self.poses.reset();
                }
                Event::DropPickup => self.drop_pickup(),
            }
            if self.needs_resume() {
                return i + 1;
            }
        }
        events.len()
    }
}

#[cfg(test)]
#[path = "tab_session_tests.rs"]
mod tests;
