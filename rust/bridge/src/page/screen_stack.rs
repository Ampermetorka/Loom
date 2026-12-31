use super::{Event, HashMap, Input, LivePage, Output, SlotId, Surface, integer, number, perform_frame};
use crate::navigation as nav;
use loom_motion::Phase;
use loom_motion::pages::{
    Direction, NavigationMetrics, PageMetrics, Scroll, StageGeometry, SwipeBackPlan, SwipePhase, SwipeTracker,
};
use loom_motion::stack::{Change, Command, Plan, Push, ScreenStack, Style};

#[cfg(test)]
mod navigation_replay;

#[derive(Default)]
struct Screen {
    generation: u64,
    metrics: PageMetrics,
    disabled: bool,
    distance_only: bool,
    field: Option<u64>,
}

pub(super) struct Navigation {
    slot: SlotId,
    reservation: SlotId,
    tokens: usize,
    window: u64,
    root: u64,
    base: f64,
    reduced: bool,
    stack: ScreenStack,
    pending: Option<(Change, PageMetrics, PageMetrics)>,
    screens: HashMap<u64, Screen>,
    header: Option<(u64, f64)>,
    height: f64,
    reserved: Option<f64>,
    covered: bool,
    dirty: bool,
}

impl Navigation {
    fn active(&self) -> &Screen {
        &self.screens[&self.stack.order.displayed()]
    }

    fn show(&mut self, stage: StageGeometry, screen: u64, push: bool, animated: bool) {
        let interactive = self.stack.gesture.is_some();
        let target = &self.screens[&screen];
        let base = if animated { self.base } else { 0. };
        let change = Change { push, interactive, attached: interactive, base, ..Default::default() };
        let outgoing = self.active().metrics;
        let plan = Plan::new(stage, change, target.metrics, outgoing);
        self.pending = (plan.duration > 0.).then_some((change, target.metrics, outgoing));
        self.stack.present(screen, target.generation, push, plan);
    }

    fn back(&mut self, stage: StageGeometry, forced: bool) -> bool {
        if self.stack.order.locked() {
            return false;
        }
        let outcome = self.stack.order.apply(Command::Back {
            style: Style::Pop,
            animated: true,
            default_empty: self.root,
            main: true,
            always: false,
            forced,
        });
        if outcome.empty_back {
            return false;
        }
        let leaving = self.stack.order.displayed();
        self.show(stage, outcome.show, false, outcome.style != Style::None);
        self.screens.remove(&leaving);
        true
    }

    fn pop_to_root(&mut self, stage: StageGeometry) {
        self.stack.order.to_root(self.root);
        self.show(stage, self.root, false, true);
        self.screens.retain(|&id, _| id == self.root);
    }

    fn swipe_plan(&self, stage: StageGeometry) -> Option<SwipeBackPlan> {
        let previous = self.stack.order.previous()?;
        Some(SwipeBackPlan::new(stage, self.active().metrics, self.screens[&previous].metrics, None))
    }

    fn swipe(
        &mut self,
        stage: StageGeometry,
        tracker: SwipeTracker,
        claimed: bool,
        animated: bool,
        phases: &mut Vec<u8>,
    ) -> bool {
        let phase = nav::write_phase(tracker.phase);
        let mut command = 0;
        let mut answer = false;
        loop {
            command = nav::navigate(tracker.direction == Direction::Back, phase, command, answer);
            match command {
                0 => return tracker.phase != SwipePhase::Began,
                1 => answer = self.stack.moving(),
                2 => answer = self.covered,
                3 => answer = claimed,
                4 => phases.push(phase),
                5 => {
                    answer =
                        self.stack.order.previous().is_some() && !self.active().disabled && !self.stack.order.locked()
                }
                6 => {
                    let Some(previous) = self.stack.order.previous() else { return false };
                    let x = stage.retreat(self.active().metrics.full_slide, Some(0.));
                    self.stack.begin_swipe(tracker, previous, self.screens[&previous].generation, x);
                    return true;
                }
                7 | 12 => {
                    let Some(plan) = self.swipe_plan(stage) else { return false };
                    if command == 7 {
                        self.stack.track(tracker, plan);
                    } else {
                        self.stack.cancel(plan, if animated { stage.scaled(self.base) } else { 0. });
                    }
                }
                8 => {
                    self.stack.order.apply(Command::Lock(false));
                }
                9 => {
                    self.back(stage, true);
                }
                10 => answer = self.stack.gesture.is_some(),
                11 => {
                    self.swipe(stage, tracker.aborted(), false, false, phases);
                }
                _ => return false,
            }
        }
    }

    fn handle(&mut self, surface: Surface, stage: StageGeometry, args: &[Input<'_>]) -> Option<Vec<u8>> {
        use Input::{Bool, Text};
        let locked = self.stack.order.locked();
        let depth = self.stack.order.screens().len() as isize;
        let displayed = self.stack.order.displayed();
        let mut result = vec![0];
        let taken = match *args {
            [Text("push"), id, generation, Bool(full_slide), Bool(disabled), Bool(distance_only)] => {
                let id = integer(id)?;
                let generation = integer(generation)?;
                if self.stack.gesture.is_some() {
                    self.stack.cancel(self.swipe_plan(stage)?, 0.);
                }
                if id == self.root {
                    self.pop_to_root(stage);
                } else {
                    if self.screens.get(&id).is_none_or(|s| s.generation != generation) {
                        let metrics = PageMetrics { full_slide, ..Default::default() };
                        self.screens.insert(id, Screen { generation, metrics, disabled, distance_only, field: None });
                    }
                    let push = Push { animated: true, ..Default::default() };
                    let outcome = self.stack.order.apply(Command::Push(id, self.root, push));
                    self.show(stage, id, true, outcome.style != Style::None);
                }
                true
            }
            [Text("back")] => self.back(stage, false),
            [Text("root")] => {
                if nav::target(true, false, 0, false, depth, locked, displayed == self.root) != -2 {
                    return Some(result);
                }
                self.pop_to_root(stage);
                true
            }
            [Text("key")] => {
                let route = nav::key_route(locked, self.covered, depth);
                if !route.consumes && !route.forwards {
                    self.back(stage, false);
                }
                route.consumes || (!route.forwards && route.pops)
            }
            [Text("header"), id, height] => {
                let id = integer(id)?;
                self.height = nonnegative(height)?;
                if self.height > 0. {
                    self.header = Some((id, self.height));
                }
                self.dirty = true;
                return Some(Vec::new());
            }
            [Text("covered"), Bool(value)] => {
                self.covered = value;
                return Some(Vec::new());
            }
            [Text("field"), window, page, generation, field] => {
                if integer::<u64>(window)? != self.window
                    || integer::<u64>(page)? != displayed
                    || integer::<u64>(generation)? != self.active().generation
                    || locked
                    || self.covered && matches!(field, Input::Null)
                {
                    return Some(Vec::new());
                }
                let saved = &mut self.screens.get_mut(&displayed)?.field;
                if let Input::Null = field {
                    return Some(saved.take().map(|id| id.to_le_bytes().to_vec()).unwrap_or_default());
                }
                *saved = Some(integer(field)?);
                return Some(vec![1]);
            }
            [Text("scroll"), phase, x, y, time, Bool(claimed)] => {
                let rtl = surface.right_to_left;
                let event = Scroll { phase: Phase(integer(phase)?), x: number(x)?, y: number(y)?, time: number(time)? };
                let tracker = if event.phase == Phase::BEGAN {
                    SwipeTracker::begin(event, true, rtl)
                } else {
                    self.stack
                        .gesture
                        .and_then(|t| t.advanced(Some(event), true, rtl, stage.width, !self.active().distance_only))
                };
                tracker.is_some_and(|t| self.swipe(stage, t, claimed, true, &mut result))
            }
            _ => return None,
        };
        self.dirty |= taken;
        result[0] = u8::from(taken);
        Some(result)
    }

    fn tell<T>(&self, surface: Surface, work: impl FnOnce(Event<'_>) -> T) -> T {
        use Input::{Bool, Double, List, Record, Text};
        let layers = self.stack.layers();
        let names: Vec<_> = layers
            .iter()
            .map(|l| {
                let key = format!("{}:{}", l.screen, l.generation);
                let back = if l.screen == self.root { "" } else { "+" };
                [format!("page:{key}"), format!("bar:{key}{back}"), format!("backdrop:{key}")]
            })
            .collect();
        let pages: Vec<_> = layers
            .iter()
            .zip(&names)
            .map(|(layer, [slot, bar, backdrop])| {
                let (x, alpha) = layer.origin.unwrap_or((layer.x, layer.backdrop));
                [
                    ("slot", Text(slot)),
                    ("bar", Text(bar)),
                    ("backdrop", Text(backdrop)),
                    ("x", Double(x)),
                    ("opacity", Double(layer.opacity.into())),
                    ("alpha", Double(alpha.into())),
                    ("slide", Double(if layer.origin.is_some() { 0. } else { layer.slide })),
                    ("fade", Double(layer.fade)),
                    ("shade", Double(layer.shade)),
                ]
            })
            .collect();
        let records: Vec<_> = pages.iter().map(|p| Record(p)).collect();
        let (header, extent) = self.header.unwrap_or_default();
        let name = format!("header:{header}");
        let view = [
            ("pages", List(&records)),
            ("header", Text(&name)),
            ("height", Double(self.height)),
            ("extent", Double(extent)),
            ("rtl", Bool(surface.right_to_left)),
            ("reduced", Bool(self.header.is_none() || self.reduced || surface.reduces_motion)),
        ];
        work(Event::Set(self.slot, Record(&view)))
    }
}

fn nonnegative(input: Input<'_>) -> Option<f64> {
    number(input).filter(|v| v.is_finite() && *v >= 0.)
}

pub(super) fn request(live: &mut LivePage, args: &[Input<'_>]) -> Option<Vec<u8>> {
    if let [Input::Text("open"), window, root, generation, base, Input::Bool(reduced)] = *args {
        let doc = live.page.session().document();
        let index = |name| doc.slots.iter().position(|s| doc.constants.string(s.name) == Some(name));
        let root = integer(root)?;
        let screen = Screen { generation: integer(generation)?, ..Default::default() };
        live.screen_stack = Some(Box::new(Navigation {
            slot: SlotId(index("navigation")?.try_into().ok()?),
            reservation: SlotId(index("reserved")?.try_into().ok()?),
            tokens: index("tokens")?,
            window: integer(window)?,
            root,
            base: nonnegative(base)?,
            reduced,
            stack: ScreenStack::new(root, screen.generation),
            pending: None,
            screens: HashMap::from([(root, screen)]),
            header: None,
            height: 0.,
            reserved: None,
            covered: false,
            dirty: true,
        }));
        return Some(Vec::new());
    }
    let nav = live.screen_stack.as_mut()?;
    let stage = geometry(live.page.session(), nav.tokens, live.surface);
    nav.handle(live.surface, stage, args)
}

fn geometry(session: &super::Session<'_>, tokens: usize, surface: Surface) -> StageGeometry {
    let values = session.values();
    let depth = values.lookup(session.state()[tokens], "navigationDepth").ok().and_then(|v| values.integer(v));
    NavigationMetrics::tokens(depth, None, None).stage(surface.viewport.width)
}

pub(super) fn render(
    nav: &mut Navigation,
    live: &mut LivePage,
    surface: Surface,
    events: &[Event<'_>],
    scrolls: &[super::Scroll],
    output: Output,
) -> Option<Option<Vec<u8>>> {
    if let Some((change, incoming, outgoing)) = nav.pending.take()
        && surface.viewport.width != live.surface.viewport.width
    {
        let stage = geometry(live.page.session(), nav.tokens, surface);
        nav.stack.resize_pending(Plan::new(stage, change, incoming, outgoing));
    }
    if nav.stack.layers().iter().any(|l| l.origin.is_some()) {
        nav.tell(surface, |seed| perform_frame(live, surface, &[seed], &[], Output::Advance))?;
        nav.stack.seeded();
    }
    let height = nav.height;
    let animates = nav.header.is_some() && !nav.reduced && !surface.reduces_motion;
    let shown = if animates && (nav.dirty || nav.reserved != Some(height)) {
        let rows = live.page.named_instance("rows")?;
        let layout = live.page.snapshot().ok()?.layout;
        layout.implicit_offset_at(layout.element(rows as usize)?, surface.now)[1]
    } else {
        height
    };
    let draw = |nav: &mut Navigation, live: &mut LivePage, shown, events: &[Event<'_>], scrolls: &[_]| {
        let mut events = std::borrow::Cow::Borrowed(events);
        if nav.reserved != Some(shown) {
            nav.reserved = Some(shown);
            events.to_mut().push(Event::Set(nav.reservation, Input::Double(shown)));
        }
        if !nav.dirty && live.surface.right_to_left == surface.right_to_left {
            return perform_frame(live, surface, &events, scrolls, output);
        }
        nav.tell(surface, |target| {
            let mut events = events.into_owned();
            events.push(target);
            perform_frame(live, surface, &events, scrolls, output)
        })
    };
    let frame = draw(nav, live, shown, events, scrolls)?;
    let layout = live.page.snapshot().ok()?.layout;
    let rows = layout.element(live.page.named_instance("rows")? as usize)?;
    let tree = &layout.layout.tree;
    let pages = tree.n(rows).laid;
    let mut slides = (0..pages.len()).map(|i| tree.id(pages, i));
    nav.dirty = nav.stack.finish(|| {
        let slide = slides.next();
        let body = slide.and_then(|e| tree.children(e).first().copied());
        let backdrop = body.and_then(|e| tree.children(e).first().copied());
        [slide, body, backdrop].map(|e| e.is_some_and(|e| layout.implicit_motion(e)))
    });
    let settled = shown != height && !layout.implicit_motion(rows);
    if height == 0. && (shown == 0. || settled) {
        nav.header = None;
    }
    if nav.dirty || settled {
        let updated = draw(nav, live, if settled { height } else { shown }, &[], &[])?;
        nav.dirty = false;
        return Some(updated.or(frame));
    }
    Some(frame)
}
