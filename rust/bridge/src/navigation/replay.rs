use super::{change, key_route, push, target};
use loom_motion::pages::{
    self, Direction, Page, PageMetrics, ScreenNavigation, Scroll, StageChange, StageGeometry,
    Staging, SwipeBackPlan, SwipePhase, SwipeTracker, Turn,
};
use loom_motion::{Curve, Phase};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Screen {
    name: char,
    mode: &'static str,
}

impl Screen {
    fn metrics(self) -> PageMetrics {
        PageMetrics {
            full_slide: self.mode == "full",
            ..PageMetrics::default()
        }
    }
}

const ROOT: Screen = Screen {
    name: 'A',
    mode: "",
};

#[derive(Clone, Copy)]
struct Property {
    target: f64,
    motion: Option<(f64, f64, Curve)>,
}

impl Property {
    fn fixed(target: f64) -> Self {
        Self {
            target,
            motion: None,
        }
    }

    fn shown(self, now: f64) -> f64 {
        match self.motion {
            Some((from, start, curve)) => from + (self.target - from) * curve.progress(now - start),
            None => self.target,
        }
    }

    fn move_to(&mut self, to: f64, curve: Curve, now: f64) {
        let running = self.motion.is_some();
        let step = pages::change(
            self.target,
            to,
            running,
            || Some(self.shown(now)),
            curve.duration,
            true,
        );
        match step {
            StageChange::Run(from, _, _) => self.motion = Some((from, now, curve)),
            StageChange::Stop => self.motion = None,
            StageChange::Keep => {}
        }
        self.target = to;
    }

    fn advance(&mut self, now: f64) {
        if let Some((_, start, curve)) = self.motion
            && now >= start + curve.duration
        {
            self.motion = None;
        }
    }
}

enum Completion {
    Display(Turn<Screen>),
    Hide,
}

struct Layer {
    screen: Screen,
    x: Property,
    opacity: Property,
    backdrop: Property,
    completion: Option<Completion>,
}

impl Layer {
    fn new(screen: Screen, x: f64) -> Self {
        Self {
            screen,
            x: Property::fixed(x),
            opacity: Property::fixed(1.),
            backdrop: Property::fixed(1.),
            completion: None,
        }
    }

    fn moving(&self) -> bool {
        self.x.motion.is_some() || self.opacity.motion.is_some()
    }
}

struct Replay {
    stage: StageGeometry,
    rtl: bool,
    reduced: bool,
    inset: f64,
    covered: bool,
    now: f64,
    stack: ScreenNavigation<Screen>,
    layers: Vec<Layer>,
    gesture: Option<SwipeTracker>,
    announced: Vec<SwipePhase>,
    animate: Back,
    navigate: Swipe,
}

impl Replay {
    fn new(width: f64, rtl: bool, reduced: bool, animate: Back, navigate: Swipe) -> Self {
        Self {
            stage: StageGeometry::new(width),
            rtl,
            reduced,
            inset: 0.,
            covered: false,
            now: 0.,
            stack: ScreenNavigation::new(ROOT),
            layers: vec![Layer::new(ROOT, 0.)],
            gesture: None,
            announced: Vec::new(),
            animate,
            navigate,
        }
    }

    fn frame(&self, swiping: bool) -> super::ControlRect {
        super::Layout {
            width: self.stage.width,
            height: 600.,
            host: self.stage.width,
            inset: self.inset,
            overflow: 0.,
            left: 0.,
            top: 0.,
            right: 0.,
            bottom: 0.,
            requested: 0.,
            reserve: 0.,
            bar: 64.,
            behind: false,
            absorbs: false,
            full: self.stack.displayed.metrics().full_slide,
            resize: false,
            show: !swiping,
            swipe: swiping,
            update: false,
            tied: false,
        }
        .frame()
        .rect
    }

    fn active(&self) -> usize {
        self.layers
            .iter()
            .position(|v| v.screen == self.stack.displayed)
            .unwrap()
    }

    fn wait(&mut self, millis: f64) {
        self.now += millis / 1000.;
        let stack = &mut self.stack;
        self.layers.retain_mut(|layer| {
            layer.x.advance(self.now);
            layer.opacity.advance(self.now);
            layer.backdrop.advance(self.now);
            if layer.x.motion.is_some() {
                return true;
            }
            match layer.completion.take() {
                Some(Completion::Hide) => return false,
                Some(Completion::Display(turn)) if turn.previous == layer.screen => {
                    return !stack.has_left(turn);
                }
                Some(Completion::Display(turn)) if stack.is_current(turn) => stack.unlock(turn),
                _ => {}
            }
            true
        });
    }

    fn show(&mut self, screen: Screen, forward: bool, animated: bool, interactive: bool) {
        let step = change(true, animated, forward, self.gesture.is_some(), false, 0.);
        let at = self.active();
        let turn = self.stack.begin(screen);
        self.stack.show(turn);
        if !step.animate {
            self.layers[at] = Layer::new(screen, 0.);
            self.stack.unlock(turn);
            return;
        }

        let stage = self.stage;
        let x = |v| stage.page_x(v, stage.width, self.rtl);
        let mut incoming = if interactive {
            self.layers.remove(at - 1)
        } else {
            Layer::new(screen, 0.)
        };
        let index = at - usize::from(interactive);
        let outgoing = &mut self.layers[index];
        let plan = stage.transition(
            forward,
            screen.metrics(),
            turn.previous.metrics(),
            x(outgoing.x.target),
            interactive.then(|| x(incoming.x.target)),
            None,
        );
        let duration = stage.scaled(0.4);
        let staging = Staging::new(forward, interactive, duration);
        if let Some(alpha) = staging.incoming_backdrop {
            incoming.backdrop = Property::fixed(alpha.into());
        }
        if let Some(alpha) = staging.outgoing_backdrop {
            outgoing.backdrop = Property::fixed(alpha.into());
        }
        let (page, alpha, length) = staging.fade;
        let fading = if page == Page::Incoming {
            &mut incoming
        } else {
            &mut *outgoing
        };
        fading
            .backdrop
            .move_to(alpha.into(), pages::animation(length, None, None), self.now);
        let spring = pages::animation(duration, None, None);
        incoming.x.target = x(plan.incoming_from);
        outgoing.x.target = x(plan.outgoing_from);
        incoming.x.move_to(x(plan.incoming_to), spring, self.now);
        outgoing.x.move_to(x(plan.outgoing_to), spring, self.now);
        incoming.completion = Some(Completion::Display(turn));
        outgoing.completion = Some(Completion::Display(turn));
        self.layers.insert(index + usize::from(forward), incoming);
        self.wait(0.);
    }

    fn back(&mut self, interactive: bool) -> bool {
        if self.stack.locked || self.stack.pop().is_none() {
            return false;
        }
        let page = *self.stack.screens().last().unwrap();
        self.show(
            page,
            false,
            (self.animate)(true, page == ROOT, false, interactive),
            interactive,
        );
        true
    }

    fn swipe(&mut self, phase: Phase, dx: f64, source: &str) -> bool {
        let event = Scroll {
            phase,
            x: dx,
            y: if source == "diagonal" { 1. } else { 0. },
            time: self.now,
        };
        let next = if phase == Phase::BEGAN {
            SwipeTracker::begin(event, true, self.rtl)
        } else {
            self.gesture.and_then(|tracker| {
                tracker.advanced(
                    Some(event),
                    true,
                    self.rtl,
                    self.stage.width,
                    self.stack.displayed.mode != "distance",
                )
            })
        };
        next.is_some_and(|tracker| self.dispatch(tracker, source, true))
    }

    fn dispatch(&mut self, mut tracker: SwipeTracker, source: &str, animated: bool) -> bool {
        let mut command = 0;
        let mut answer = false;
        for _ in 0..12 {
            command = (self.navigate)(
                tracker.direction == Direction::Back,
                super::write_phase(tracker.phase),
                command,
                answer,
            );
            match command {
                0 => return tracker.phase != SwipePhase::Began,
                1 => answer = self.layers[self.active()].moving(),
                2 => answer = self.covered,
                3 => answer = SwipeTracker::is_consumed([false, source == "horizontal"], |v| v),
                4 => self.announced.push(tracker.phase),
                5 => {
                    answer = self.stack.previous().is_some()
                        && self.stack.displayed.mode != "disabled"
                        && !self.stack.locked
                }
                6 => {
                    let x = self
                        .stage
                        .page_x(self.frame(true).x, self.stage.width, self.rtl);
                    self.layers
                        .insert(self.active(), Layer::new(self.stack.previous().unwrap(), x));
                    self.stack.locked = true;
                    self.gesture = Some(tracker);
                    return true;
                }
                7 => {
                    let frame = self.plan().frame(tracker.distance);
                    let x = |v| self.stage.page_x(v, self.stage.width, self.rtl);
                    let at = self.active();
                    self.layers[at].x = Property::fixed(x(frame.active_x));
                    self.layers[at].opacity = Property::fixed(frame.active_opacity.into());
                    self.layers[at - 1].x = Property::fixed(x(frame.previous_x));
                    tracker.settle(frame.travelled);
                    self.gesture = Some(tracker);
                }
                8 => self.stack.locked = false,
                9 => {
                    if self.back(true) {
                        self.gesture = None;
                    }
                }
                10 => answer = self.gesture.is_some(),
                11 => {
                    assert!(animated, "recursive swipe abort");
                    self.dispatch(tracker.aborted(), "", false);
                }
                12 => self.cancel(animated),
                _ => panic!("unknown swipe command {command}"),
            }
        }
        panic!("swipe did not finish")
    }

    fn plan(&self) -> SwipeBackPlan {
        SwipeBackPlan::new(
            self.stage,
            self.stack.displayed.metrics(),
            self.stack.previous().unwrap().metrics(),
            None,
        )
    }

    fn cancel(&mut self, animated: bool) {
        self.stack.locked = false;
        self.gesture = None;
        let plan = self.plan();
        let at = self.active();
        let x = |v| self.stage.page_x(v, self.stage.width, self.rtl);
        let duration = if animated { self.stage.scaled(0.4) } else { 0. };
        let spring = pages::animation(duration, None, None);
        self.layers[at]
            .x
            .move_to(x(plan.active_rest_x), spring, self.now);
        self.layers[at]
            .opacity
            .move_to(1., Curve::named("easeOut", duration / 2., 0.), self.now);
        let previous = &mut self.layers[at - 1];
        previous
            .x
            .move_to(x(plan.previous_rest_x()), spring, self.now);
        previous.completion = plan.covers_previous.then_some(Completion::Hide);
        self.wait(0.);
    }

    fn play(&mut self, input: &'static str) -> Option<bool> {
        self.announced.clear();
        let event: Vec<_> = input.split_whitespace().collect();
        let depth = self.stack.screens().len() as isize;
        let number = |s: &str| s.parse::<f64>().unwrap();
        Some(match event.as_slice() {
            ["window", width, direction, options @ ..] => {
                *self = Self::new(
                    number(width),
                    *direction == "rtl",
                    options.contains(&"reduced"),
                    self.animate,
                    self.navigate,
                );
                return None;
            }
            ["wait", millis] => {
                self.wait(number(millis));
                return None;
            }
            ["header", height] => {
                let from = self.frame(false);
                let h = number(height);
                self.inset = super::header(0., 0., h, h).reserved;
                assert_eq!(
                    super::frame_step(from, self.frame(false), !self.reduced, true),
                    1
                );
                return None;
            }
            ["sheet", state] => {
                self.covered = *state == "on";
                return None;
            }
            ["push", name, options @ ..] => {
                let screen = Screen {
                    name: name.parse().unwrap(),
                    mode: options.first().copied().unwrap_or(""),
                };
                let plan = push(
                    true,
                    depth,
                    false,
                    self.stack.displayed == ROOT,
                    false,
                    false,
                    false,
                    true,
                );
                if plan.replace {
                    self.stack.replace(screen, ROOT);
                } else {
                    self.stack.insert(screen, depth);
                }
                self.show(screen, true, plan.animate, false);
                self.stack.displayed == screen
            }
            ["root"] => {
                if target(
                    true,
                    false,
                    0,
                    false,
                    depth,
                    self.stack.locked,
                    self.stack.displayed == ROOT,
                ) != -2
                {
                    return Some(false);
                }
                self.stack.truncate(1);
                self.show(
                    ROOT,
                    false,
                    (self.animate)(true, false, false, false),
                    false,
                );
                true
            }
            ["back"] => self.back(false),
            ["escape" | "left" | "command" | "pointer"] => {
                let route = key_route(self.stack.locked, self.covered, depth);
                if !route.consumes && !route.forwards {
                    self.back(false);
                }
                route.consumes || (!route.forwards && route.pops)
            }
            ["begin", dx, options @ ..] => self.swipe(
                Phase::BEGAN,
                number(dx),
                options.first().copied().unwrap_or(""),
            ),
            ["move", dx, millis] => {
                self.wait(number(millis));
                self.swipe(Phase::CHANGED, number(dx), "")
            }
            [end @ ("end" | "cancel"), millis] => {
                self.wait(number(millis));
                self.swipe(
                    if *end == "end" {
                        Phase::ENDED
                    } else {
                        Phase::CANCELLED
                    },
                    0.,
                    "",
                )
            }
            _ => panic!("unknown event {input}"),
        })
    }

    fn snapshot(&self, result: Option<bool>) -> String {
        let answer = match result {
            Some(true) => "yes",
            Some(false) => "no",
            None => "-",
        };
        let stack: String = self.stack.screens().iter().map(|s| s.name).collect();
        let state = if self.stack.locked { "locked" } else { "free" };
        let tracking = if self.gesture.is_some() { "+swipe" } else { "" };
        let moving = self
            .layers
            .iter()
            .any(|v| v.moving() || v.backdrop.motion.is_some());
        let running = if moving { "moving" } else { "still" };
        let y = self.frame(false).y;
        let phases = if self.announced.is_empty() {
            "-".to_owned()
        } else {
            self.announced
                .iter()
                .map(|p| format!("{p:?}").to_lowercase())
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut line = format!(
            "{answer} {stack} {} {state}{tracking} {phases} {running}",
            self.stack.displayed.name
        );
        for layer in &self.layers {
            let name = layer.screen.name;
            let number = |p: Property| {
                let v = p.shown(self.now);
                if v == 0. {
                    "0".to_owned()
                } else if v.fract() == 0. {
                    v.to_string()
                } else {
                    format!("{v:.6}")
                }
            };
            let x = number(layer.x);
            let back = if layer.screen == ROOT { "" } else { "+" };
            let mut motion = String::new();
            for (p, flag) in [(layer.x, 's'), (layer.opacity, 'f'), (layer.backdrop, 'b')] {
                if p.motion.is_some() {
                    motion.push(flag);
                }
            }
            if motion.is_empty() {
                motion.push('-');
            }
            line.push_str(&format!(
                " | {name} {x},{y} {} {} {name}{back}@{x},{y} {motion}",
                number(layer.opacity),
                number(layer.backdrop)
            ));
        }
        line
    }
}

type Back = extern "C" fn(bool, bool, bool, bool) -> bool;
type Swipe = extern "C" fn(bool, u8, u8, bool) -> u8;

pub(crate) fn compare(animate: Back, swipe: Swipe) {
    let mut run = Replay::new(0., false, false, animate, swipe);
    let recording = include_str!("../../tests/fixtures/navigation.txt");
    let mut events = 0;
    for (i, line) in recording.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        events += 1;
        let (input, swift) = line
            .split_once(" | ")
            .unwrap_or_else(|| panic!("missing Swift reading at line {}", i + 1));
        let taken = run.play(input);
        let rust = run.snapshot(taken);
        assert_eq!(rust, swift, "line {}: {input}", i + 1);
    }
    assert_eq!(events, 129, "incomplete navigation recording");
}
