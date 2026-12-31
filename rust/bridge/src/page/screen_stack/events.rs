use super::*;
use Input::{Bool, Double, Int, List, Null, Text};
use loom_motion::stack::{Departure, Layer};

pub(super) struct Opening {
    id: u64,
    screen: Screen,
    push: Push,
    remove_on_exit: bool,
    ready: bool,
    explicit_default: bool,
}

enum Question {
    Intercept(Opening, bool),
    Allow(Opening),
    Key(&'static str),
    Leave(Generation, Style, bool, Option<&'static str>),
}

#[derive(Default)]
pub(super) struct Events {
    calls: Vec<(Generation, &'static str, u64)>,
    opening: Option<(u64, Question)>,
    leave: Option<(u64, Question)>,
    key: Option<(u64, Question)>,
    waiting: Option<(u64, f64, Opening)>,
    focused: Option<Generation>,
    hidden: std::collections::HashSet<Generation>,
    closed: bool,
    pub(super) slide_end: f64,
    departures: Vec<(Generation, bool)>,
    finish_after_drain: Option<i64>,
    pub(super) arrival: Option<(Generation, f64)>,
    pub(super) holding: Option<u64>,
}

impl Events {
    fn cancel_allow(&mut self) {
        if matches!(self.opening, Some((_, Question::Allow(_)))) {
            self.opening = None;
        }
    }

    fn reply(&mut self, taken: bool, stale: bool) -> Option<Vec<u8>> {
        let count = if stale { 0 } else { self.calls.len() };
        let rows: Vec<_> = self
            .calls
            .drain(..count)
            .map(|((id, generation), name, value)| {
                [Int(id as i64), Int(generation as i64), Text(name), Int(value as i64)]
            })
            .collect();
        let calls: Vec<_> = rows.iter().map(|row| List(row)).collect();
        let mut due = self.waiting.as_ref().map(|(_, time, _)| *time);
        if self.arrival.is_none() && !self.departures.is_empty() && self.slide_end > 0. {
            due = Some(due.map_or(self.slide_end, |time| time.min(self.slide_end)));
        }
        let due = due.map_or(Null, Double);
        let mut writer = super::super::frame::Writer(Vec::new());
        super::super::library::input(&mut writer, List(&[Bool(taken), due, List(&calls)]))?;
        Some(writer.0)
    }
}

impl Navigation {
    fn events(&mut self) -> &mut Events {
        self.events.get_or_insert_with(Default::default)
    }

    pub(super) fn clear_events(&mut self) {
        self.finish_departures();
        let events = self.events();
        *events = Events { calls: std::mem::take(&mut events.calls), closed: events.closed, ..Default::default() };
    }

    fn identity(&self, id: u64) -> Generation {
        (id, self.screens[&id].generation)
    }

    fn send(&mut self, screen: Generation, name: &'static str, value: u64) {
        let events = self.events();
        if name == "didAppear" {
            events.hidden.remove(&screen);
        } else if name == "didDisappear" && !events.hidden.insert(screen) {
            return;
        }
        events.calls.push((screen, name, value));
    }

    pub(super) fn default_empty(&self) -> u64 {
        if self.default_empty == self.identity(self.root) { self.root } else { 0 }
    }

    pub(super) fn release_previous(&mut self) {
        if let Some(old) = self.events.as_mut().and_then(|e| e.holding.take())
            && !self.stack.order.screens().contains(&old)
        {
            self.forget(old);
        }
    }

    fn finish_departure(&mut self, screen: Generation) {
        let pending = &mut self.events().departures;
        if let Some(i) = pending.iter().position(|&(old, _)| old == screen) {
            pending.remove(i);
            self.disappeared(screen, true);
        }
    }

    pub(super) fn invalidate_questions(&mut self, id: u64) {
        let Some(events) = self.events.as_mut() else { return };
        if id == self.stack.order.displayed() {
            events.key = None;
            events.cancel_allow();
        }
        if matches!(events.leave, Some((_, Question::Leave(top, ..))) if top.0 == id) {
            events.leave = None;
        }
    }

    pub(super) fn removed(&mut self, id: u64, discard: bool) {
        if self.events.is_none() {
            return;
        }
        self.invalidate_questions(id);
        let screen = self.identity(id);
        self.finish_departure(screen);
        if discard && self.events().arrival.is_some_and(|(next, _)| next == screen) {
            self.events().arrival = None;
            self.appeared(screen, true);
        }
        self.send(screen, "removed", 0);
    }

    pub(super) fn notify(&mut self, id: u64, name: &'static str) {
        if self.events.is_some() {
            let screen = if name == "empty" { self.default_empty } else { self.identity(id) };
            self.send(screen, name, 0);
        }
    }

    pub(super) fn announce(&mut self, phase: u8) {
        if self.events.is_none() {
            return;
        }
        self.send(self.identity(self.stack.order.displayed()), "swipe", phase.into());
        if let Some(previous) = self.stack.order.previous() {
            self.send(self.identity(previous), "swipe", phase.into());
        }
    }

    pub(super) fn shown(&mut self, previous: Layer, plan: Plan, animated: bool, width: f64) {
        let Some(events) = self.events.as_mut() else { return };
        events.leave = None;
        events.key = None;
        let interrupted = events.arrival.take();
        self.release_previous();
        let old = (previous.screen, previous.generation);
        let screen = self.identity(self.stack.order.displayed());
        if previous.origin.is_none() {
            self.finish_departure(screen);
        } else {
            self.events().departures.retain(|&(id, _)| id != screen);
        }
        if old == screen {
            self.repeat_appearance(screen.0);
            return;
        }
        self.events().cancel_allow();
        self.send(old, "willDisappear", animated.into());
        if animated {
            self.send(screen, "willAppear", 1);
        }
        self.send(screen, "display", 0);
        if !animated {
            self.send(screen, "willAppear", 0);
        }
        let turn = self.stack.displayed().turn;
        let keeps = self.active().metrics.kept_left(width) > 0.;
        let kept = previous.metrics.keep_left > 0.;
        let stays = old.0 != screen.0 && self.stack.order.depart(turn, animated, keeps, kept) == Departure::Stay;
        let from = interrupted.map_or_else(|| previous.origin.map_or(plan.outgoing_from, |(x, _)| x), |(_, x)| x);
        if animated && from != plan.outgoing_to {
            self.events().departures.push((old, stays));
        } else if !stays {
            self.disappeared(old, animated);
        }
        if animated && plan.incoming_from != plan.incoming_to {
            self.events().arrival = Some((screen, plan.incoming_from));
            if old.0 != screen.0 && old.0 != self.root && !self.stack.order.screens().contains(&old.0) {
                self.events().holding = Some(old.0);
            }
        } else {
            self.appeared(screen, animated);
        }
    }

    fn repeat_appearance(&mut self, id: u64) {
        self.events().arrival = None;
        for name in ["willDisappear", "didDisappear", "willAppear", "didAppear"] {
            self.notify(id, name);
        }
    }

    fn disappeared(&mut self, old: Generation, animated: bool) {
        if self.events().focused == Some(old) {
            self.events().focused = None;
            self.send(old, "blur", 0);
        }
        self.send(old, "didDisappear", animated.into());
    }

    fn appeared(&mut self, screen: Generation, animated: bool) {
        self.send(screen, "didAppear", animated.into());
        if !self.covered {
            self.send(screen, "focus", 0);
            if !self.events().closed
                && let Some(field) = self.screens.get_mut(&screen.0).and_then(|s| s.field.take())
            {
                self.events().focused = Some(screen);
                self.send(screen, "focused", field);
            }
        }
    }

    pub(super) fn finish_turn(&mut self, now: f64) {
        self.arrived(now);
        if let Some(events) = self.events.as_mut() {
            if !events.departures.is_empty() {
                return;
            }
            if self.turns.retired.iter().any(|(id, s)| {
                events.calls.iter().any(|&(pair, name, _)| pair == (*id, s.generation) && name == "didDisappear")
            }) {
                events.finish_after_drain = Some(self.turns.number);
                return;
            }
        }
        self.turns.finish(&self.stack);
    }

    fn finish_departures(&mut self) {
        for (old, stays) in std::mem::take(&mut self.events().departures) {
            if !stays && old != self.identity(self.stack.order.displayed()) {
                self.disappeared(old, true);
            }
        }
    }

    fn arrived(&mut self, now: f64) {
        let Some(events) = self.events.as_mut() else { return };
        if !self.turns.pending && events.departures.is_empty() || events.arrival.is_none() && now < events.slide_end {
            return;
        }
        events.slide_end = 0.;
        self.finish_departures();
        self.release_previous();
        if let Some((screen, _)) = self.events().arrival.take() {
            self.appeared(screen, true);
        }
        self.events
            .as_mut()
            .unwrap()
            .hidden
            .retain(|(id, generation)| self.screens.get(id).is_some_and(|s| s.generation == *generation));
    }

    fn changed(&mut self, stage: StageGeometry) {
        self.reconcile(stage.width);
        self.turns.begin();
        self.dirty = true;
    }

    pub(super) fn opening(&self, page: &[Input<'_>], ready: bool) -> Option<Opening> {
        let [id, generation, Bool(full_slide), Bool(disabled), Bool(distance_only), ref extra @ ..] = *page else {
            return None;
        };
        let metrics = PageMetrics { full_slide, ..Default::default() };
        let mut screen =
            Screen { generation: integer(generation)?, metrics, disabled, distance_only, ..Default::default() };
        let (push, remove_on_exit) = screen.options(extra, self.main, self.always)?;
        let explicit_default =
            matches!(extra, [Input::Record(fields)] if fields.iter().any(|(key, _)| *key == "showsDefault"));
        Some(Opening { id: integer(id)?, screen, push, remove_on_exit, ready, explicit_default })
    }

    pub(super) fn cancel_swipe(&mut self, stage: StageGeometry) {
        if self.stack.gesture.is_some()
            && let Some(plan) = self.swipe_plan(stage)
        {
            self.decision = None;
            self.stack.cancel(plan, 0.);
            self.announce(nav::write_phase(SwipePhase::Cancelled));
        }
    }

    pub(super) fn push_screen(&mut self, stage: StageGeometry, opening: Opening) -> Option<bool> {
        let Opening { id, screen, push, remove_on_exit, .. } = opening;
        if id == 0 {
            return Some(false);
        }
        let displayed = self.stack.order.displayed();
        (self.main, self.always) = (push.main, push.always);
        self.cancel_swipe(stage);
        let empty = self.stack.order.screens().is_empty();
        if empty && self.stack.layers().is_empty() {
            self.first(id, screen);
            return Some(true);
        }
        if !empty && id == self.root {
            self.to_root(stage, push.animated);
        } else {
            self.register(id, screen);
            let removed = if push.clears || push.primary {
                self.stack.order.screens().iter().copied().filter(|&i| i != self.root && i != id).collect()
            } else if displayed != id
                && displayed != self.root
                && (remove_on_exit || self.stack.displayed().metrics.keep_left > 0.)
            {
                self.stack.order.apply(Command::Drop(displayed));
                vec![displayed]
            } else {
                Vec::new()
            };
            if push.clears || push.primary {
                for &old in &removed {
                    self.removed(old, false);
                }
            }
            let outcome = self.stack.order.apply(Command::Push(id, self.root, push));
            self.show(stage, id, outcome.style != Style::Pop, outcome.style != Style::None);
            for old in removed {
                self.forget(old);
            }
        }
        Some(true)
    }

    fn ask(&mut self, id: u64, name: &'static str, question: Question) {
        self.serial += 1;
        let screen = match &question {
            Question::Intercept(opening, _) => (id, opening.screen.generation),
            _ => self.identity(id),
        };
        self.send(screen, name, self.serial);
        let ticket = self.serial;
        let events = self.events();
        let slot = match question {
            Question::Intercept(..) | Question::Allow(_) => &mut events.opening,
            Question::Leave(..) => &mut events.leave,
            Question::Key(_) => &mut events.key,
        };
        *slot = Some((ticket, question));
    }

    fn open_screen(&mut self, stage: StageGeometry, now: f64, opening: Opening, identical: bool) -> Option<()> {
        if identical {
            return Some(());
        }
        let old = self.stack.order.displayed();
        if !self.screens.contains_key(&old) {
            return self.wait_ready(stage, now, opening);
        }
        self.notify(old, "detach");
        if self.main {
            self.ask(old, "allow", Question::Allow(opening));
            Some(())
        } else {
            self.wait_ready(stage, now, opening)
        }
    }

    fn wait_ready(&mut self, stage: StageGeometry, now: f64, opening: Opening) -> Option<()> {
        let ready = opening.ready;
        self.serial += 1;
        self.send((opening.id, opening.screen.generation), "ready?", self.serial);
        self.events().waiting = Some((self.serial, now + 0.15, opening));
        if ready {
            self.present_waiting(stage)?;
        }
        Some(())
    }

    pub(super) fn deadline(&self) -> Option<f64> {
        self.events.as_ref()?.waiting.as_ref().map(|(_, time, _)| *time)
    }

    pub(super) fn present_waiting(&mut self, stage: StageGeometry) -> Option<()> {
        let (_, _, mut opening) = self.events().waiting.take()?;
        opening.screen.remove_on_exit = opening.remove_on_exit;
        let displayed = self.stack.order.displayed();
        if let Some(old) = self.screens.get(&displayed) {
            if !opening.explicit_default {
                opening.push.shows_default = (displayed, old.generation) == self.default_empty;
            }
            opening.remove_on_exit = old.remove_on_exit;
            opening.push.immediate = if old.replace_in_split { stage.leading > 0. } else { old.immediate };
        }
        self.push_screen(stage, opening)?;
        self.changed(stage);
        Some(())
    }

    fn request_back(&mut self, style: Style, animated: bool, result: Option<&'static str>) -> bool {
        let Some(&id) = self.stack.order.screens().last() else { return false };
        if self.stack.order.locked() {
            if let Some(result) = result {
                self.notify(id, result);
            }
            return false;
        }
        self.ask(id, "back?", Question::Leave(self.identity(id), style, animated, result));
        true
    }

    fn key(&mut self, key: &'static str) {
        let id = self.stack.order.displayed();
        let route = nav::key_route(self.stack.order.locked(), self.covered, self.stack.order.screens().len() as isize);
        if key != "return" && self.main && route.consumes {
            self.notify(id, "invoked");
        } else if key != "return" && self.main && route.forwards {
            self.notify(id, "invokeNext");
        } else if key == "pointer" {
            self.key_result(id, key, "rejected");
        } else {
            self.ask(id, key, Question::Key(key));
        }
    }

    fn key_result(&mut self, id: u64, key: &str, result: &'static str) {
        let pops = self.stack.order.screens().len() > 1;
        if matches!(key, "back" | "escape" | "pointer") && result == "rejected" && (self.main || pops) {
            self.request_back(Style::Pop, true, Some(if pops { "invoked" } else { "rejected" }));
        } else {
            self.notify(id, result);
        }
    }

    fn answer(&mut self, stage: StageGeometry, now: f64, ticket: u64, value: Input<'_>) -> Option<bool> {
        let events = self.events();
        let Some(slot) = [&mut events.opening, &mut events.leave, &mut events.key]
            .into_iter()
            .find(|q| q.as_ref().is_some_and(|q| q.0 == ticket))
        else {
            return Some(false);
        };
        let (_, question) = slot.take()?;
        let id = self.stack.order.displayed();
        match (question, value) {
            (Question::Intercept(opening, same), Bool(false)) => self.open_screen(stage, now, opening, same)?,
            (Question::Allow(opening), Bool(true)) => self.wait_ready(stage, now, opening)?,
            (Question::Intercept(..) | Question::Allow(_), Bool(_)) => {}
            (Question::Key(key), Text(answer)) => {
                let result = match answer {
                    "invoked" => "invoked",
                    "rejected" => "rejected",
                    "invokeNext" => "invokeNext",
                    _ => return None,
                };
                self.key_result(id, key, result);
            }
            (Question::Leave(top, style, animated, result), Bool(allowed)) => {
                if self.stack.order.screens().last().is_none_or(|&id| self.identity(id) != top) {
                    return Some(false);
                }
                let screen = self.identity(id);
                if allowed && self.back(stage, style, animated, false) {
                    self.changed(stage);
                }
                if let Some(result) = result {
                    self.send(screen, result, 0);
                }
            }
            _ => return None,
        }
        Some(true)
    }

    fn target(&mut self, stage: StageGeometry, action: &str, index: Option<isize>, animated: bool) -> bool {
        let order = &self.stack.order;
        let depth = order.screens().len() as isize;
        let target = nav::target(
            action == "close",
            action == "empty",
            index.unwrap_or(0),
            index.is_some(),
            depth,
            order.locked(),
            order.displayed() == self.root,
        );
        if target == -1 {
            return false;
        }
        if target == -2 && order.screens().first() != Some(&self.root) {
            self.to_root(stage, animated);
            self.changed(stage);
            return true;
        }
        let keep = if target == -2 { 1 } else { target as usize + 1 };
        if keep as isize == depth && order.screens().last() == Some(&order.displayed()) {
            if self.stack.gesture.is_some() {
                self.cancel_swipe(stage);
                self.reconcile(stage.width);
                self.dirty = true;
            }
            self.repeat_appearance(self.stack.order.displayed());
            self.stack.order.apply(Command::Lock(false));
        } else {
            self.truncate(stage, keep, animated, target == -2);
            self.changed(stage);
        }
        true
    }

    pub(super) fn action(&mut self, surface: Surface, stage: StageGeometry, args: &[Input<'_>]) -> Option<Vec<u8>> {
        let id = self.stack.order.displayed();
        let taken = match *args {
            [Text("load"), Bool(appear)] if self.events.is_none() => {
                self.events();
                if appear && !self.stack.order.screens().is_empty() {
                    self.notify(id, "willAppear");
                    self.notify(id, "didAppear");
                }
                true
            }
            [] if self.events.is_some() => false,
            _ if self.events.is_none() => return None,
            [Text("push"), now, Bool(ready), Bool(intercept), Bool(same), ref page @ ..] => {
                let now = nonnegative(now)?;
                let opening = self.opening(page, ready)?;
                if opening.id == 0 {
                    return None;
                }
                if intercept {
                    self.ask(opening.id, "intercept", Question::Intercept(opening, same));
                } else {
                    self.open_screen(stage, now, opening, same)?;
                }
                true
            }
            [Text("answer"), now, ticket, value] => self.answer(stage, nonnegative(now)?, integer(ticket)?, value)?,
            [Text(signal @ ("ready" | "withdraw")), ticket] => {
                let ticket = integer(ticket)?;
                let current = self.events().waiting.as_ref().is_some_and(|w| w.0 == ticket);
                if current {
                    if signal == "withdraw" {
                        self.events().waiting = None;
                    } else {
                        self.present_waiting(stage)?;
                    }
                }
                current
            }
            [Text("back"), Bool(animated), ref extra @ ..] => {
                let (options, _) = Screen::default().options(extra, self.main, self.always)?;
                self.request_back(options.requested.unwrap_or(Style::Pop), animated, None)
            }
            [Text("empty"), Bool(animated)] => {
                self.screens.contains_key(&self.root) && self.target(stage, "empty", None, animated)
            }
            [Text("shutdown"), window] => {
                let current = integer::<u64>(window)? == self.window && !self.events().closed;
                if current {
                    self.events().closed = true;
                }
                current
            }
            _ if self.stack.order.screens().is_empty() => return None,
            [Text("key"), Text(key)] => {
                self.key(match key {
                    "back" => "back",
                    "escape" => "escape",
                    "pointer" => "pointer",
                    "next" => "next",
                    "return" => "return",
                    _ => return None,
                });
                true
            }
            [Text("to")] => self.target(stage, "to", None, false),
            [Text("to"), index] => self.target(stage, "to", Some(integer(index)?), false),
            [Text("close"), Bool(animated)] => self.target(stage, "close", None, animated),
            [Text("removeFromStack" | "removeUntil" | "removeAll"), ..] => self.handle(surface, stage, args)?[0] != 0,
            [Text("field"), _, _, _, field @ Int(_)] => {
                if self.events().closed {
                    return self.events().reply(false, false);
                }
                let taken = !self.handle(surface, stage, args)?.is_empty();
                if taken {
                    let screen = self.identity(id);
                    self.events().focused = Some(screen);
                    self.send(screen, "focused", integer(field)?);
                }
                taken
            }
            [Text("covered"), Bool(_)] => {
                self.handle(surface, stage, args)?;
                true
            }
            [Text("scroll"), _, _, _, _, _] | [Text("scroll"), _, _, _, _, _, Null] => {
                let taken = self.handle(surface, stage, args)?[0] != 0;
                if taken && let Some(ticket) = self.decision {
                    self.send(self.identity(*self.stack.order.screens().last()?), "back?", ticket);
                }
                taken
            }
            [Text("leave"), _, Bool(_)] | [Text("abort")] => self.handle(surface, stage, args)?[0] != 0,
            _ => return None,
        };
        let stale = !taken && matches!(args.first(), Some(Text("answer" | "ready" | "withdraw" | "leave")));
        let reply = self.events().reply(taken, stale)?;
        if !stale && self.events().finish_after_drain.take() == Some(self.turns.number) {
            self.turns.finish(&self.stack);
        }
        Some(reply)
    }
}
