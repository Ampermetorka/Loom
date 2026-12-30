use crate::session::{Session, State};
use crate::{BLOCK_FRAMES, Control, Player, Renderer, SAMPLE_RATE};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

const SWEEP_SECONDS: f64 = 0.25;
const IDLE_SECONDS: f64 = 4.0;
const POLL_SECONDS: f64 = 0.004;
const SLOW_POLL_SECONDS: f64 = 1.0;
const LONGEST_WAIT: f64 = 2.0;

pub trait Card: Send {
    fn start(&mut self) -> bool;
    fn pause(&mut self);
    fn is_rendering(&self) -> bool;

    fn lanes(&self) -> usize {
        0
    }

    fn is_lane_rendering(&self, _lane: usize) -> bool {
        false
    }
}

pub(crate) struct Output {
    pub(crate) control: Control,
    renderer: Arc<Mutex<Renderer>>,
    card: Option<Box<dyn Card>>,
    pub(crate) now: f64,
    is_running: bool,
    is_called: bool,
    poll_at: Option<f64>,
    sweep_at: Option<f64>,
    lanes: Vec<Option<Player>>,
}

pub struct Engine {
    output: Output,
    sessions: BTreeMap<u64, State>,
    idle_at: Option<f64>,
    restarted: f64,
    dropped: usize,
    rendered: usize,
}

impl Output {
    pub(crate) fn run(&mut self) -> bool {
        if self.is_running {
            return true;
        }
        if let Some(card) = &mut self.card {
            self.control.interrupt();
            if !card.start() {
                return false;
            }
            self.is_called = true;
        }
        self.is_running = true;
        true
    }

    fn is_offline(&self) -> bool {
        self.card.is_none()
    }

    fn is_rendering(&self) -> bool {
        self.is_running && self.card.as_ref().is_none_or(|card| card.is_rendering())
    }

    fn reaches(&self, lane: Option<usize>) -> bool {
        let is_pulled = |lane| {
            self.card
                .as_ref()
                .is_some_and(|card| card.is_lane_rendering(lane))
        };
        self.is_rendering() && lane.is_none_or(is_pulled)
    }

    pub(crate) fn lane(&mut self, player: Player, is_wanted: bool) -> Option<usize> {
        let most = self.card.as_ref().map_or(0, |card| card.lanes());
        self.lanes.resize(most.max(self.lanes.len()), None);
        let mut owners = self.lanes.iter();
        let own = owners.position(|owner| *owner == Some(player));
        if !is_wanted {
            if let Some(lane) = own {
                self.lanes[lane] = None;
            }
            return None;
        }
        if own.is_none() {
            let free = self.lanes.iter().position(Option::is_none)?;
            (self.lanes[free], self.is_called) = (Some(player), true);
            return Some(free);
        }
        own
    }

    pub(crate) fn play(&mut self, player: Player, lane: Option<usize>) -> bool {
        if self.poll_at.is_none() && self.reaches(lane) {
            self.control.play(player);
            return true;
        }
        let soon = self.now + POLL_SECONDS;
        self.poll_at = Some(self.poll_at.map_or(soon, |at| at.min(soon)));
        false
    }

    pub(crate) fn sweep_later(&mut self) {
        if !self.is_offline() && self.sweep_at.is_none() {
            self.sweep_at = Some(self.now + SWEEP_SECONDS);
        }
    }

    fn sweep(&mut self) {
        if self.sweep_at.is_none_or(|at| at > self.now) {
            return;
        }
        self.sweep_at = None;
        if !self.is_rendering() {
            let renderer = self.renderer.lock();
            renderer.unwrap_or_else(PoisonError::into_inner).settle();
        }
        self.control.collect();
        if self.control.has_endings() {
            self.sweep_later();
        }
    }
}

impl Engine {
    pub fn new(card: impl FnOnce(&Arc<Mutex<Renderer>>) -> Option<Box<dyn Card>>) -> Self {
        let (control, renderer) = Control::new();
        let renderer = Arc::new(Mutex::new(renderer));
        let output = Output {
            control,
            card: card(&renderer),
            renderer,
            now: 0.0,
            is_running: false,
            is_called: false,
            poll_at: None,
            sweep_at: None,
            lanes: Vec::new(),
        };
        Self {
            output,
            sessions: BTreeMap::new(),
            idle_at: None,
            restarted: 0.0,
            dropped: 0,
            rendered: 0,
        }
    }

    pub fn now(&self) -> f64 {
        self.output.now
    }

    pub fn is_running(&self) -> bool {
        self.output.is_running
    }

    pub fn dropped_starts(&self) -> usize {
        self.dropped
    }

    pub fn session(&mut self, id: u64) -> Session<'_> {
        let output = &mut self.output;
        let state = self.sessions.entry(id);
        let state = state.or_insert_with(|| State::new(output.control.add_graph()));
        Session { state, output }
    }

    pub fn close(&mut self, id: u64) {
        if let Some(state) = self.sessions.remove(&id) {
            for player in state.players() {
                self.output.lane(player, false);
            }
            self.output.control.remove_graph(state.graph);
            self.output.sweep_later();
        }
    }

    pub fn has_session(&self, id: u64) -> bool {
        self.sessions.contains_key(&id)
    }

    pub fn take_call(&mut self) -> bool {
        std::mem::take(&mut self.output.is_called)
    }

    pub fn sources(&self, places: &mut [[f32; 3]]) -> usize {
        let mut count = usize::from(self.output.is_running);
        for (lane, place) in self.sessions.values().flat_map(State::lanes) {
            if let Some(own) = places.get_mut(lane).filter(|_| self.output.is_running) {
                *own = place;
                count = count.max(lane + 2);
            }
        }
        count
    }

    pub fn card_lost(&mut self) {
        self.output.is_running = false;
        self.restart_sounds();
    }

    fn restart_sounds(&mut self) {
        if self.is_needed() {
            self.output.run();
        }
        for state in self.sessions.values_mut() {
            let output = &mut self.output;
            Session { state, output }.restart();
        }
    }

    pub fn turn(&mut self, now: f64) -> Option<f64> {
        self.output.now = self.output.now.max(now);
        let output = &mut self.output;
        for state in self.sessions.values_mut() {
            Session { state, output }.step();
        }
        self.start_waiting();
        self.output.sweep();
        self.rest();
        let sessions = self.sessions.values();
        let output = &self.output;
        sessions
            .filter_map(|state| state.next(output.now))
            .chain(output.poll_at)
            .chain(output.sweep_at)
            .chain(self.idle_at)
            .min_by(f64::total_cmp)
    }

    fn is_needed(&mut self) -> bool {
        let output = &mut self.output;
        let mut sessions = self.sessions.values_mut();
        sessions.any(|state| Session { state, output }.needs_output())
    }

    fn rest(&mut self) {
        if self.output.is_offline() || !self.output.is_running || self.is_needed() {
            self.idle_at = None;
            return;
        }
        let now = self.output.now;
        let at = *self.idle_at.get_or_insert(now + IDLE_SECONDS);
        if at <= now
            && let Some(card) = &mut self.output.card
        {
            card.pause();
            (self.output.is_running, self.idle_at) = (false, None);
        }
    }

    fn start_waiting(&mut self) {
        let output = &mut self.output;
        if output.poll_at.is_none_or(|at| at > output.now) {
            return;
        }
        let now = output.now;
        let mut latest = None;
        for state in self.sessions.values_mut() {
            Session { state, output }.refresh();
            for (player, lane, waiting) in state.waiting() {
                let Some(wait) = waiting else { continue };
                let is_late = !output.is_running || now - wait.began > LONGEST_WAIT;
                if output.reaches(lane) {
                    output.control.play(player);
                } else if is_late && !wait.persists {
                    self.dropped += 1;
                } else {
                    latest = Some(wait.began.max(latest.unwrap_or(self.restarted)));
                    continue;
                }
                *waiting = None;
            }
        }
        let Some(mut latest) = latest else {
            output.poll_at = None;
            return;
        };
        if !output.is_running && output.run() {
            (self.restarted, latest) = (now, now);
        }
        let is_slow = !output.is_running || now - latest > LONGEST_WAIT;
        let pause = if is_slow {
            SLOW_POLL_SECONDS
        } else {
            POLL_SECONDS
        };
        output.poll_at = Some(now + pause);
    }

    pub fn render(&mut self, frames: usize) -> Vec<f32> {
        let mut samples = vec![0.0; frames * 2];
        self.output.run();
        for part in samples.chunks_mut(BLOCK_FRAMES * 4) {
            let renderer = self.output.renderer.lock();
            renderer
                .unwrap_or_else(PoisonError::into_inner)
                .render(part);
            self.output.control.collect();
            self.rendered += part.len() / 2;
            self.output.now = self.rendered as f64 / SAMPLE_RATE;
        }
        samples
    }
}
