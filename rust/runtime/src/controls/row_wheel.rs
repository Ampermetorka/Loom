use super::{
    Point,
    batch::{Change, Controls, Scene},
    reveal::Gesture,
    swipe::Resume,
    swipe_wheel::{EventPhase, RevealHost, RevealRow, SwipeWheel},
    wheel::Phase,
};
use crate::identity::InstanceId;

/// One event of a trackpad or a wheel as the host got it, before anything decides whom it belongs to.
#[derive(Clone, Copy, Debug, Default)]
pub struct RowWheelEvent {
    pub point: Option<Point>,
    pub delta: Point,
    pub phase: EventPhase,
    pub momentum: EventPhase,
    pub horizontal_start: bool,
    pub inverted: bool,
    /// Whether the host keeps a row from opening its trailing and its leading side.
    pub refused: [bool; 2],
    /// When the host got the event, on the clock by which it measures the speed of a swipe.
    pub sampled: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowWheelAnswer {
    pub used: bool,
    /// Whether there are steps for `Page::take_row_steps`.
    pub turns: bool,
    pub claims: bool,
    pub starts: bool,
    pub holds: bool,
    pub replays: bool,
    /// Whether no event before the next touch of the trackpad can matter to a row.
    pub rests: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowTurn {
    identity: InstanceId,
    rtl: bool,
    streams: bool,
    direction: f64,
    translation: f64,
    phase: Phase,
    sampled: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowStep {
    Turn(RowTurn),
    /// A swipe that the row doesn't take still closes the row that is open.
    Pass(RowTurn),
    Close,
}

#[derive(Default)]
pub(super) struct RowWheel {
    wheel: SwipeWheel<()>,
    turned: Option<RowTurn>,
    steps: Vec<RowStep>,
}

pub(crate) type ShownRow = (InstanceId, bool, [Resume; 2]);

struct Host<'a, 'b> {
    controls: &'a mut Controls,
    scene: &'a Scene<'b>,
    event: RowWheelEvent,
    rows: &'a [ShownRow],
    is_open: bool,
    turned: Option<RowTurn>,
    steps: Vec<RowStep>,
    answer: RowWheelAnswer,
}

impl RevealHost for Host<'_, '_> {
    type Held = ();

    fn horizontal_start(&self) -> bool {
        self.event.horizontal_start
    }

    fn sideways(&self, delta: Point) -> bool {
        loom_motion::is_sideways(delta.x, delta.y)
    }

    fn inverted(&self) -> bool {
        self.event.inverted
    }

    fn active(&self) -> bool {
        self.revealed().is_some()
    }

    fn open(&self) -> bool {
        self.is_open
    }

    fn revealed(&self) -> Option<InstanceId> {
        self.rows.iter().find(|row| row.1).map(|row| row.0)
    }

    fn hit(&mut self, point: Point) -> Option<RevealRow> {
        let hit = self.controls.swipe_hit(self.scene, point, true, false)?;
        let target = self.scene.targets.get(hit.instance as usize)?;
        Some(RevealRow { instance: target.identity, rtl: target.rtl })
    }

    fn direction_allowed(&mut self, direction: f64) -> bool {
        !self.event.refused[usize::from(direction > 0.)]
    }

    fn held(&mut self, _: Point, _: Point) {
        self.answer.holds = true;
    }

    fn begin(&mut self, row: RevealRow, direction: f64) -> bool {
        let Some(target) = self.scene.targets.iter().find(|t| t.identity == row.instance) else {
            return false;
        };
        let turn = RowTurn {
            identity: row.instance,
            rtl: target.rtl,
            streams: target.reveal_drag,
            direction,
            translation: 0.,
            phase: Phase::Began,
            sampled: self.event.sampled,
        };
        let side = if (direction > 0.) != target.rtl { 1 } else { 2 };
        let offers = target.reveal_edge.is_some() && !target.control.disabled && target.reveal_sides & side != 0;
        let shown = self.rows.iter().find(|row| row.0 == turn.identity);
        let begins = match shown.map_or(Resume::Ended, |row| row.2[usize::from(direction > 0.)]) {
            Resume::Refused => false,
            Resume::Continues => true,
            Resume::Ended => offers,
        };
        if begins {
            self.steps.push(RowStep::Turn(turn));
            self.turned = Some(turn);
        } else if !turn.streams {
            self.steps.push(RowStep::Pass(turn));
        }
        begins
    }

    fn started(&mut self) {
        self.answer.starts = true;
    }

    fn update(&mut self, translation: f64) {
        if let Some(turn) = &mut self.turned {
            (turn.phase, turn.translation, turn.sampled) = (Phase::Changed, translation, self.event.sampled);
            self.steps.push(RowStep::Turn(*turn));
        }
    }

    fn end(&mut self, translation: f64, cancelled: bool) {
        if let Some(turn) = self.turned.take() {
            let phase = if cancelled { Phase::Cancelled } else { Phase::Ended };
            self.steps.push(RowStep::Turn(RowTurn { phase, translation, sampled: self.event.sampled, ..turn }));
        }
    }

    fn claim(&mut self) {
        self.answer.claims = true;
    }

    fn close(&mut self) {
        self.steps.push(RowStep::Close);
        self.turned = None;
        self.is_open = false;
    }

    fn replay(&mut self, (): ()) {
        self.answer.replays = true;
    }
}

impl Controls {
    pub(crate) fn wheel_rows(&mut self, scene: &Scene<'_>, event: RowWheelEvent, rows: &[ShownRow], is_open: bool) -> RowWheelAnswer {
        let RowWheel { mut wheel, turned, mut steps } = std::mem::take(&mut self.row_wheel);
        steps.clear();
        let mut host = Host { controls: self, scene, event, rows, is_open, turned, steps, answer: Default::default() };
        let used = wheel.route(&mut host, event.phase, event.momentum, event.point, event.delta);
        let Host { turned, steps, answer, .. } = host;
        let answer = RowWheelAnswer {
            used,
            turns: !steps.is_empty(),
            rests: rows.is_empty() && steps.is_empty() && wheel.candidate.is_none() && wheel.state.is_idle(),
            ..answer
        };
        self.row_wheel = RowWheel { wheel, turned, steps };
        answer
    }

    /// Whether the point lies on the row, with the buttons it has uncovered.
    pub(crate) fn lies_on_row(&mut self, scene: &Scene<'_>, instance: u32, size: loom_motion::Size, point: Point) -> bool {
        self.walk.local_point(&scene.tree, scene.root, instance, point)
            .is_some_and(|p| (0.0..size.width).contains(&p.x) && (0.0..size.height).contains(&p.y))
    }

    pub(crate) fn take_row_steps(&mut self) -> Vec<RowStep> {
        std::mem::take(&mut self.row_wheel.steps)
    }

    pub(crate) fn drop_row_wheel(&mut self) {
        self.row_wheel = Default::default();
    }

    pub(super) fn cancel_row_turn(&mut self, scene: &Scene<'_>, time: f64) {
        self.row_wheel.turned = None;
        if let Some(turn) = self.streamed_turn.take() {
            self.turn_row(scene, RowTurn { phase: Phase::Cancelled, ..turn }, time);
        }
    }

    pub(super) fn turn_row(&mut self, scene: &Scene<'_>, turn: RowTurn, time: f64) {
        let Some(gesture) = gesture(scene, turn, time) else {
            if turn.streams {
                (self.streaming_row, self.streamed_turn) = (false, None);
            }
            return;
        };
        if !turn.streams {
            self.changes.push(Change::RowSwipe(gesture));
            return;
        }
        let Gesture { instance, rtl, phase, translation, sampled, .. } = gesture;
        let report = match phase {
            Phase::Began => {
                self.passed_row = Some(gesture);
                self.streaming_row = true;
                self.row_stream.samples.clear();
                self.row_stream.width = scene.tree.nodes[instance as usize].frame.width;
                self.row_stream.begin(sampled, rtl)
            }
            _ if !self.streaming_row => return,
            Phase::Ended | Phase::Cancelled => {
                self.streaming_row = false;
                self.row_stream.finish(None, None, phase == Phase::Cancelled, sampled, rtl)
            }
            _ => self.row_stream.change(translation, false, None, sampled, rtl),
        };
        self.streamed_turn = self.streaming_row.then_some(turn);
        self.changes.push(Change::SwipeDrag { instance, report });
    }

    pub(super) fn pass_row(&mut self, scene: &Scene<'_>, turn: RowTurn, time: f64) {
        self.passed_row = gesture(scene, turn, time);
    }
}

fn gesture(scene: &Scene<'_>, turn: RowTurn, time: f64) -> Option<Gesture> {
    let RowTurn { identity, rtl, direction, translation, phase, sampled, .. } = turn;
    let instance = scene.targets.iter().position(|t| t.identity == identity)? as u32;
    Some(Gesture { instance, identity, rtl, phase, direction, translation, time, sampled })
}
