use super::{Command, Plan, Stack};
use crate::pages::{SwipeBackPlan, SwipeTracker};

#[derive(Clone, Copy, Debug, Default)]
pub struct Layer {
    pub screen: u64,
    pub generation: u64,
    pub turn: u64,
    pub x: f64,
    pub opacity: f32,
    pub backdrop: f32,
    pub slide: f64,
    pub fade: f64,
    pub shade: f64,
    pub origin: Option<(f64, f32)>,
}

impl Layer {
    fn new(screen: u64, generation: u64, x: f64) -> Self {
        Self { screen, generation, x, opacity: 1., backdrop: 1., ..Self::default() }
    }

    fn matches(&self, screen: u64, generation: u64) -> bool {
        self.screen == screen && self.generation == generation
    }

    fn restore(&mut self, duration: f64) {
        if self.opacity != 1. {
            self.fade = duration / 2.;
            self.opacity = 1.;
        }
    }

    fn move_to(&mut self, turn: u64, x: f64, duration: f64) {
        self.turn = turn;
        self.slide = duration;
        self.x = x;
        self.fade = 0.;
        self.shade = 0.;
    }

    fn dim(&mut self, plan: Plan) {
        if self.backdrop != plan.alpha {
            self.shade = plan.fade_duration;
            self.backdrop = plan.alpha;
        }
    }
}

pub struct ScreenStack {
    pub order: Stack,
    generation: u64,
    layers: Vec<Layer>,
    pub gesture: Option<SwipeTracker>,
}

impl ScreenStack {
    pub fn new(root: u64, generation: u64) -> Self {
        Self { order: Stack::new(root), generation, layers: vec![Layer::new(root, generation, 0.)], gesture: None }
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    fn position(&self, screen: u64, generation: u64) -> Option<usize> {
        self.layers.iter().position(|v| v.matches(screen, generation))
    }

    fn active(&self) -> usize {
        self.position(self.order.displayed(), self.generation).expect("displayed layer")
    }

    pub fn displayed(&self) -> &Layer {
        &self.layers[self.active()]
    }

    pub fn present(&mut self, screen: u64, generation: u64, push: bool, plan: Plan) {
        let previous = self.order.displayed();
        let turn = self.order.transition(screen);
        self.gesture = None;
        if (previous, self.generation) == (screen, generation) || plan.duration <= 0. {
            self.layers.retain(|v| !v.matches(screen, generation) && !v.matches(previous, self.generation));
            let mut layer = Layer::new(screen, generation, plan.incoming_to);
            layer.turn = turn;
            self.layers.push(layer);
            self.order.unlock(turn);
        } else {
            let mut incoming = if let Some(at) = self.position(screen, generation) {
                self.layers.remove(at)
            } else {
                let mut layer = Layer::new(screen, generation, plan.incoming_from);
                layer.backdrop = plan.incoming_backdrop.unwrap_or(1.);
                layer.origin = Some((layer.x, layer.backdrop));
                layer
            };
            let at = self.position(previous, self.generation).expect("displayed layer");
            let outgoing = &mut self.layers[at];
            if incoming.origin.is_some() {
                outgoing.origin = Some((outgoing.x, outgoing.backdrop));
            }
            outgoing.move_to(turn, plan.outgoing_to, plan.duration);
            incoming.move_to(turn, plan.incoming_to, plan.duration);
            incoming.restore(plan.duration);
            if plan.fades_incoming {
                incoming.dim(plan);
            } else {
                outgoing.dim(plan);
            }
            self.layers.insert(at + usize::from(push), incoming);
        }
        self.generation = generation;
    }

    pub fn begin_swipe(&mut self, tracker: SwipeTracker, previous: u64, generation: u64, x: f64) {
        self.layers.retain(|layer| !layer.matches(previous, generation));
        self.layers.insert(self.active(), Layer::new(previous, generation, x));
        self.order.apply(Command::Lock(true));
        self.gesture = Some(tracker);
    }

    pub fn track(&mut self, mut tracker: SwipeTracker, plan: SwipeBackPlan) {
        let frame = plan.frame(tracker.distance);
        let at = self.active();
        self.layers[at].x = frame.active_x;
        self.layers[at].opacity = frame.active_opacity;
        self.layers[at - 1].x = frame.previous_x;
        tracker.settle(frame.travelled);
        self.gesture = Some(tracker);
    }

    pub fn cancel(&mut self, plan: SwipeBackPlan, duration: f64) {
        self.order.apply(Command::Lock(false));
        self.gesture = None;
        let at = self.active();
        let active = &mut self.layers[at];
        active.move_to(0, plan.active_rest_x, duration);
        active.restore(duration);
        self.layers[at - 1].move_to(0, plan.previous_rest_x(), duration);
    }

    pub fn resize_pending(&mut self, plan: Plan) {
        let turn = self.displayed().turn;
        for layer in self.layers.iter_mut().filter(|l| l.turn == turn) {
            if layer.matches(self.order.displayed(), self.generation) {
                if let Some((x, _)) = &mut layer.origin {
                    *x = plan.incoming_from;
                }
                layer.x = plan.incoming_to;
            } else {
                layer.x = plan.outgoing_to;
            }
        }
    }

    pub fn seeded(&mut self) {
        for layer in &mut self.layers {
            layer.origin = None;
        }
    }

    pub fn moving(&self) -> bool {
        self.gesture.is_none() && (self.order.locked() || self.layers.len() > 1)
    }

    pub fn finish(&mut self, mut motion: impl FnMut() -> [bool; 3]) -> bool {
        if !self.moving() {
            return false;
        }
        let count = self.layers.len();
        let turn = self.displayed().turn;
        let mut running = false;
        self.layers.retain_mut(|layer| {
            let [slide, fade, shade] = motion();
            let durations = [&mut layer.slide, &mut layer.fade, &mut layer.shade];
            for (duration, runs) in durations.into_iter().zip([slide, fade, shade]) {
                if !runs {
                    *duration = 0.;
                }
            }
            let moving = slide || fade || shade;
            running |= moving && layer.turn == turn;
            moving || layer.matches(self.order.displayed(), self.generation)
        });
        if !running {
            self.order.unlock(turn);
        }
        self.layers.len() != count
    }
}
