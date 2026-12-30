use loom_audio_mixer::{Card, Renderer};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

const MOST_LANES: usize = 32;
const STALLED: u64 = 250;

static LANES: AtomicUsize = AtomicUsize::new(0);
static PULL: OnceLock<Arc<Pull>> = OnceLock::new();

pub(super) struct Pull {
    renderer: Arc<Mutex<Renderer>>,
    began: Instant,
    pulled: [AtomicU64; MOST_LANES + 1],
}

struct PulledCard(Arc<Pull>);

pub(super) fn card(renderer: &Arc<Mutex<Renderer>>) -> Box<dyn Card> {
    let pull = PULL.get_or_init(|| Pull::new(renderer.clone()));
    pull.clone().card()
}

pub(super) fn offer_lanes(count: usize) {
    LANES.store(count.min(MOST_LANES), Ordering::Relaxed);
}

pub(crate) fn render(source: usize, samples: &mut [f32]) -> bool {
    PULL.get().is_some_and(|pull| pull.render(source, samples))
}

impl Pull {
    pub(super) fn new(renderer: Arc<Mutex<Renderer>>) -> Arc<Self> {
        Arc::new(Self {
            renderer,
            began: Instant::now(),
            pulled: [const { AtomicU64::new(0) }; MOST_LANES + 1],
        })
    }

    pub(super) fn card(self: Arc<Self>) -> Box<dyn Card> {
        Box::new(PulledCard(self))
    }

    fn now(&self) -> u64 {
        self.began.elapsed().as_millis() as u64 + STALLED + 1
    }

    fn is_pulled(&self, source: usize) -> bool {
        let at = self.pulled.get(source);
        at.is_some_and(|at| self.now() <= at.load(Ordering::Relaxed) + STALLED)
    }

    pub(super) fn render(&self, source: usize, samples: &mut [f32]) -> bool {
        let Some(at) = self.pulled.get(source) else {
            return false;
        };
        at.store(self.now(), Ordering::Relaxed);
        let renderer = self.renderer.lock();
        let mut renderer = renderer.unwrap_or_else(PoisonError::into_inner);
        let Some(lane) = source.checked_sub(1) else {
            renderer.render(samples);
            return true;
        };
        renderer.render_lane(lane, samples)
    }
}

impl Card for PulledCard {
    fn start(&mut self) -> bool {
        true
    }

    fn pause(&mut self) {}

    fn is_rendering(&self) -> bool {
        self.0.is_pulled(0)
    }

    fn lanes(&self) -> usize {
        LANES.load(Ordering::Relaxed)
    }

    fn is_lane_rendering(&self, lane: usize) -> bool {
        self.0.is_pulled(lane + 1)
    }
}
