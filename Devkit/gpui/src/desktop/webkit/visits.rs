use super::{
    events::{Event, LoomWebkitEventKind as Kind, Parts, tell},
    pages::{Arrived, arrive, pass, with},
};
use crate::desktop::web_address::{is_part, is_script, origin, read, same};
use std::collections::BTreeMap;

const CANCELLED: u32 = 1;
const INTERRUPTED: u32 = 2;
const SCHEMES: [&str; 9] = ["http", "https", "file", "about", "data", "blob", "javascript", "ws", "wss"];

#[derive(Clone)]
struct Visit {
    load: u32,
    url: Option<String>,
    is_committed: bool,
    is_cancelled: bool,
}

struct Question {
    url: Option<String>,
    opens_window: bool,
}

#[derive(Default)]
pub struct Visits {
    url: Option<String>,
    shown: Option<String>,
    title: String,
    can_go_back: bool,
    reported: String,
    request: Option<(u32, String)>,
    approved: Option<(String, Option<u32>)>,
    visit: Option<Visit>,
    questions: BTreeMap<u32, Question>,
    own_loads: u32,
}

impl Visits {
    fn stands(&self) -> bool {
        self.visit.as_ref().is_none_or(|visit| visit.is_committed)
    }

    fn change_shown(&mut self, address: Option<String>) {
        if origin(address.as_deref()) == origin(self.shown.as_deref()) {
            self.shown = address;
        }
    }

    fn approve(&mut self, address: String) {
        let Some((load, _)) = self.request.take_if(|(_, url)| same(url, &address)) else {
            if self.approved.as_ref().is_none_or(|(_, load)| load.is_none()) {
                self.approved = Some((address, None));
            }
            return;
        };
        if is_part(&address, self.shown.as_deref()) {
            self.shown = Some(address);
        } else {
            self.approved = Some((address, Some(load)));
        }
    }

    fn rejects(&mut self, address: &str) -> bool {
        let goes_back = self.stands() && self.url.as_ref().is_some_and(|url| same(url, address));
        if goes_back {
            self.request = None;
        }
        goes_back
    }

    fn enter(&mut self, kind: Kind) -> Option<(Visit, bool)> {
        let address = read(&self.reported);
        if kind == Kind::Started {
            let next = self.approved.take();
            if next.as_ref().zip(address.as_ref()).is_some_and(|((url, _), address)| same(url, address)) {
                self.request = None;
            }
            let (url, load) = next.map_or((address.clone(), None), |(url, load)| (Some(url), load));
            let load = load.unwrap_or_else(|| {
                self.own_loads += 1;
                u32::MAX - self.own_loads
            });
            self.visit = Some(Visit { load, url, is_committed: false, is_cancelled: false });
        }
        let visit = self.visit.as_mut()?;
        if matches!(kind, Kind::Redirected | Kind::Committed) {
            visit.url = address;
        }
        visit.is_committed |= kind == Kind::Committed;
        let current = visit.clone();
        if kind == Kind::Finished {
            self.visit = None;
        }
        Some((current, kind != Kind::Finished && self.request.is_none()))
    }
}

pub fn loads(scheme: &str) -> bool {
    SCHEMES.iter().any(|known| scheme.eq_ignore_ascii_case(known))
}

fn on<T>(id: u32, change: impl FnOnce(&mut Visits) -> T) -> Option<T> {
    with(id, |page| change(&mut page.visits))
}

fn send(event: Event) {
    if with(event.page, |_| ()).is_some() {
        tell(event);
    }
}

fn move_to(id: u32, address: Option<String>) {
    let moved = on(id, |visits| {
        let moved = visits.url != address;
        visits.url.clone_from(&address);
        moved
    });
    if moved == Some(true) {
        tell(Event { text: address, ..Event::new(Kind::Address, id) });
    }
}

fn move_back(id: u32) {
    move_to(id, on(id, |visits| visits.shown.clone()).flatten());
}

fn retitle(id: u32, title: String) {
    let changed = on(id, |visits| {
        let changed = visits.title != title;
        visits.title.clone_from(&title);
        changed
    });
    if changed == Some(true) {
        tell(Event { text: Some(title), ..Event::new(Kind::Title, id) });
    }
}

fn fail(id: u32, reason: u32, is_committed: bool) {
    send(Event { code: reason, flag: is_committed, ..Event::new(Kind::Failed, id) });
}

pub fn refuse(id: u32) {
    let open = on(id, |visits| std::mem::take(&mut visits.questions)).unwrap_or_default();
    for ticket in open.into_keys() {
        pass(id, "answer", ticket, "{\"value\":false}");
    }
}

fn cancel(id: u32) {
    on(id, |visits| {
        if let Some(visit) = visits.visit.as_mut() {
            visit.is_cancelled = true;
        }
    });
    refuse(id);
}

pub fn leave(id: u32) {
    on(id, |visits| (visits.request, visits.approved) = (None, None));
    cancel(id);
}

pub fn load(id: u32, load: u32, values: &str) -> bool {
    let Some(url) = Parts::read(values).and_then(|values| values.text("url")) else { return false };
    if is_script(&url) {
        arrive(Arrived::Refused(id));
        return true;
    }
    on(id, |visits| (visits.request, visits.approved) = (Some((load, url.clone())), None));
    move_to(id, Some(url));
    let sent = pass(id, "load", 0, values);
    cancel(id);
    sent
}

pub fn refused(id: u32) {
    fail(id, 0, false);
}

pub fn stop(id: u32) -> bool {
    leave(id);
    let sent = pass(id, "stop", 0, "{}");
    if on(id, |visits| visits.stands()) == Some(true) {
        move_back(id);
    }
    sent
}

pub fn answer(id: u32, ticket: u32, values: &str) -> Option<bool> {
    let question = on(id, |visits| visits.questions.remove(&ticket))??;
    let is_allowed = Parts::read(values).and_then(|values| values.flag("value")).unwrap_or(false);
    if let Some(url) = question.url.filter(|_| !question.opens_window) {
        if is_allowed {
            on(id, |visits| visits.approve(url));
        } else if on(id, |visits| visits.rejects(&url)) == Some(true) {
            move_back(id);
        }
    }
    Some(pass(id, "answer", ticket, if is_allowed { "{\"value\":true}" } else { "{\"value\":false}" }))
}

pub fn crash(id: u32) {
    let is_committed = on(id, |visits| visits.request.is_none() && visits.stands()).unwrap_or(true);
    on(id, |visits| (visits.request, visits.approved, visits.visit) = (None, None, None));
    refuse(id);
    if !is_committed {
        move_back(id);
    }
    fail(id, 0, is_committed);
}

fn reach(id: u32, kind: Kind) {
    let Some((visit, moves)) = on(id, |visits| visits.enter(kind)).flatten() else { return };
    if moves {
        move_to(id, visit.url.clone());
    }
    if kind == Kind::Committed {
        on(id, |visits| visits.shown = visit.url);
        retitle(id, String::new());
    }
    send(Event { code: visit.load, ..Event::new(kind, id) });
}

fn end(id: u32, reason: u32) {
    let Some((visit, is_pending)) = on(id, |visits| visits.visit.take().map(|visit| (visit, visits.request.is_some()))).flatten() else { return };
    if !visit.is_committed && !is_pending {
        let is_left = on(id, |visits| {
            let is_left = visits.url == visit.url;
            if !is_left {
                visits.change_shown(visits.url.clone());
            }
            is_left
        });
        if is_left == Some(true) {
            move_back(id);
        }
    }
    fail(id, if visit.is_cancelled && reason == INTERRUPTED { CANCELLED } else { reason }, visit.is_committed);
}

fn show(id: u32, address: String) {
    let next = on(id, |visits| {
        if visits.reported == address {
            return None;
        }
        visits.reported = address;
        let address = read(&visits.reported).filter(|_| visits.request.is_none())?;
        if visits.stands() {
            visits.change_shown(Some(address.clone()));
        }
        Some(address)
    });
    if let Some(address) = next.flatten() {
        move_to(id, Some(address));
    }
}

pub fn receive(mut event: Event) {
    let id = event.page;
    let text = event.text.clone().unwrap_or_default();
    match event.kind {
        Kind::Started | Kind::Redirected | Kind::Committed | Kind::Finished => reach(id, event.kind),
        Kind::Failed => end(id, event.code),
        Kind::Address => show(id, text),
        Kind::Title => retitle(id, text),
        Kind::Decide => {
            on(id, |visits| visits.questions.insert(event.ticket, Question { url: read(&text), opens_window: event.code != 0 }));
            tell(event);
        }
        Kind::History => {
            let can_go_back = !event.back.is_empty();
            event.flag = on(id, |visits| std::mem::replace(&mut visits.can_go_back, can_go_back) != can_go_back) == Some(true);
            event.code = can_go_back.into();
            tell(event);
        }
        Kind::Message => {
            let sender = origin(event.detail.as_deref());
            if event.flag && on(id, |visits| origin(visits.shown.as_deref()) != sender) == Some(true) {
                event.detail = None;
            }
            tell(event);
        }
        Kind::Window => {
            if let Some(url) = read(&text) {
                tell(Event { text: Some(url), ..event });
            }
        }
        _ => {
            tell(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            events::{Json, listen, quoted},
            pages::{
                loom_webkit_close,
                tests::{Helper, asks, send},
            },
        },
        *,
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
        sync::Arc,
    };

    const ONE: &str = "https://a.test/one";
    const TWO: &str = "https://a.test/two";
    const THREE: &str = "https://b.test/three";
    const REASONS: [&str; 5] = ["other", "cancelled", "interrupted", "hostNotFound", "fileNotFound"];
    const FORMS: [(&str, &str); 5] = [
        ("https://bot.test#data=1", "https://bot.test/#data=1"),
        ("https://bot.test?user=1", "https://bot.test/?user=1"),
        ("https://BOT.Test/a", "https://bot.test/a"),
        ("HTTPS://bot.test:443/a", "https://bot.test/a"),
        ("https://bot.test/a/../b", "https://bot.test/b"),
    ];

    type Answer = Box<dyn Fn(&str) -> Option<bool>>;

    #[derive(Default)]
    struct Heard {
        log: RefCell<Vec<String>>,
        url: RefCell<Option<String>>,
        loads: RefCell<Vec<u32>>,
        origins: RefCell<Vec<Option<String>>>,
        tickets: RefCell<Vec<u32>>,
        answer: RefCell<Option<Answer>>,
    }

    thread_local!(static HEARD: RefCell<Option<Rc<Heard>>> = const { RefCell::new(None) });

    fn note(event: Event) -> bool {
        let Some(heard) = HEARD.with_borrow(Option::clone) else { return false };
        let text = event.text.unwrap_or_default();
        let line = match event.kind {
            Kind::Decide => {
                let target = ["mainFrame", "newWindow"][event.code as usize];
                heard.log.borrow_mut().push(format!("decide {text} {target}{}", if event.flag { " link" } else { "" }));
                heard.tickets.borrow_mut().push(event.ticket);
                let answer = heard.answer.borrow().as_ref().map_or(Some(true), |answer| answer(&text));
                if let Some(value) = answer {
                    send(event.page, "answer", event.ticket, &format!("{{\"value\":{value}}}"));
                }
                return true;
            }
            Kind::Address => {
                *heard.url.borrow_mut() = Some(text.clone()).filter(|text| !text.is_empty());
                if text.is_empty() {
                    return true;
                }
                format!("address {text}")
            }
            Kind::Started => "started".into(),
            Kind::Redirected | Kind::Committed => {
                heard.loads.borrow_mut().push(event.code);
                if event.kind == Kind::Committed { "committed" } else { "redirected" }.into()
            }
            Kind::Finished => "finished".into(),
            Kind::Title => format!("title {text}"),
            Kind::Failed => format!("failed {}{}", REASONS[event.code as usize], if event.flag { " shown" } else { "" }),
            Kind::History if event.flag => format!("back {}", event.code != 0),
            Kind::Window => format!("window {text}"),
            Kind::Message => {
                heard.origins.borrow_mut().push(event.detail);
                return true;
            }
            _ => return true,
        };
        heard.log.borrow_mut().push(line);
        true
    }

    struct Browser {
        helper: Helper,
        page: u32,
        heard: Rc<Heard>,
        commands: Vec<String>,
        loads: u32,
        questions: u32,
    }

    impl Browser {
        fn new() -> Self {
            let mut helper = Helper::new();
            let page = helper.open();
            let heard = Rc::<Heard>::default();
            HEARD.replace(Some(heard.clone()));
            listen(Arc::new(note));
            Self { helper, page, heard, commands: Vec::new(), loads: 0, questions: 0 }
        }

        fn showing(address: &str) -> Self {
            let mut browser = Self::new();
            browser.show(address);
            browser.take();
            browser.commands();
            browser
        }

        fn starting(url: &str, current: Option<&str>) -> Self {
            let mut browser = current.map_or_else(Self::new, Self::showing);
            browser.load(url);
            browser.enter(url);
            browser
        }

        fn say(&mut self, name: &str, rest: &str) {
            self.helper.hear(self.page, name, rest);
        }

        fn address(&mut self, url: &str) {
            self.say("address", &format!(",\"url\":{}", quoted(url)));
        }

        fn reach(&mut self, stage: &str, url: &str) {
            self.address(url);
            self.say(stage, "");
        }

        fn load(&mut self, url: &str) -> u32 {
            self.loads += 1;
            send(self.page, "load", self.loads, &format!("{{\"url\":{}}}", quoted(url)));
            self.address(url);
            self.loads
        }

        fn ask(&mut self, url: &str, is_link: bool, opens_window: bool) -> Vec<bool> {
            self.questions += 1;
            self.say("decide", &format!(",\"question\":{},\"url\":{},\"link\":{is_link},\"window\":{opens_window}", self.questions, quoted(url)));
            self.answers(self.questions)
        }

        fn asks_about(&mut self, url: &str) -> Vec<bool> {
            self.ask(url, false, false)
        }

        fn enter(&mut self, url: &str) {
            self.asks_about(url);
            self.reach("started", url);
        }

        fn fail(&mut self, reason: &str) {
            self.say("failed", &format!(",\"reason\":\"{reason}\""));
        }

        fn fail_at(&mut self, reason: &str, url: &str) {
            self.address(url);
            self.fail(reason);
            self.reach("finished", url);
        }

        fn show(&mut self, url: &str) {
            self.address(url);
            self.enter(url);
            self.reach("committed", url);
            self.reach("finished", url);
        }

        fn history(&mut self, back: &str) {
            self.say("history", &format!(",\"back\":[{back}],\"forward\":[]"));
        }

        fn post(&mut self, origin: &str, is_main: bool) -> Option<String> {
            self.say("message", &format!(",\"body\":{{}},\"main\":{is_main},\"origin\":{origin}"));
            self.heard.origins.borrow().last().cloned().flatten()
        }

        fn answer(&self, answer: impl Fn(&str) -> Option<bool> + 'static) {
            *self.heard.answer.borrow_mut() = Some(Box::new(answer));
        }

        fn reply(&self, index: usize, value: bool) {
            let ticket = self.heard.tickets.borrow()[index];
            send(self.page, "answer", ticket, &format!("{{\"value\":{value}}}"));
        }

        fn act(&self, action: &str) {
            send(self.page, action, 0, "{}");
        }

        fn url(&self) -> Option<String> {
            self.heard.url.borrow().clone()
        }

        fn take(&self) -> Vec<String> {
            self.heard.log.take()
        }

        fn last_load(&self) -> Option<u32> {
            self.heard.loads.borrow().last().copied()
        }

        fn read(&mut self) -> usize {
            let from = self.commands.len();
            assert!(send(0, "mark", 0, "{}"));
            loop {
                let command = self.helper.command();
                if command.contains("\"do\":\"mark\"") {
                    return from;
                }
                self.commands.push(command);
            }
        }

        fn commands(&mut self) -> Vec<String> {
            let from = self.read();
            self.commands[from..].to_vec()
        }

        fn answers(&mut self, question: u32) -> Vec<bool> {
            self.read();
            let read = |command: &String| {
                let command = Parts::read(command)?;
                (command.text("do")? == "answer" && command.get("question").and_then(Json::whole) == Some(question.into())).then(|| command.flag("value"))?
            };
            self.commands.iter().filter_map(read).collect()
        }
    }

    fn lines<const N: usize>(lines: [&str; N]) -> Vec<String> {
        lines.map(str::to_owned).to_vec()
    }

    fn at(word: &str, url: &str, rest: &str) -> String {
        format!("{word} {url}{rest}")
    }

    #[test]
    fn a_load_follows_the_order_of_the_contract_and_brings_its_own_token() {
        let mut browser = Browser::new();
        let load = browser.load(ONE);
        assert_eq!(browser.take(), [at("address", ONE, "")]);
        assert_eq!(browser.commands(), [asks(browser.page, "load", &format!(",\"url\":\"{ONE}\""))]);
        assert_eq!(browser.asks_about(ONE), [true]);
        browser.reach("started", ONE);
        assert_eq!(browser.take(), [at("decide", ONE, " mainFrame"), "started".into()]);
        browser.reach("committed", ONE);
        browser.reach("finished", ONE);
        browser.say("title", ",\"text\":\"One\"");
        browser.say("title", ",\"text\":\"One\"");
        assert_eq!(browser.take(), lines(["committed", "finished", "title One"]));
        assert_eq!(browser.last_load(), Some(load));
    }

    #[test]
    fn a_load_keeps_its_token_when_the_page_writes_its_address_another_way() {
        for (asked, address) in FORMS {
            let mut browser = Browser::showing(ONE);
            let load = browser.load(asked);
            browser.show(address);
            assert_eq!((browser.last_load(), browser.url().as_deref()), (Some(load), Some(address)), "{asked}");
            browser.ask(THREE, true, false);
            browser.reach("started", address);
            browser.reach("committed", THREE);
            assert_ne!(browser.last_load(), Some(load), "{asked}");
            assert_eq!(browser.url().as_deref(), Some(THREE), "{asked}");
        }
    }

    #[test]
    fn a_refused_load_goes_back_when_the_page_writes_its_address_another_way() {
        for (asked, address) in FORMS {
            let mut browser = Browser::showing(ONE);
            browser.answer(|_| Some(false));
            browser.load(asked);
            browser.address(address);
            assert_eq!(browser.asks_about(address), [false]);
            browser.address(ONE);
            assert_eq!(browser.url().as_deref(), Some(ONE), "{asked}");
            browser.address(TWO);
            assert_eq!(browser.url().as_deref(), Some(TWO), "{asked}");
        }
    }

    #[test]
    fn a_started_navigation_clears_a_pending_load_when_its_address_changes_form() {
        for (asked, address) in FORMS {
            let mut browser = Browser::showing(ONE);
            browser.load(TWO);
            browser.asks_about(asked);
            browser.reach("started", address);
            assert_eq!(browser.url().as_deref(), Some(asked));
            browser.address(THREE);
            assert_eq!(browser.url().as_deref(), Some(THREE), "{asked}");
        }
    }

    #[test]
    fn an_unknown_way_to_write_an_address_never_holds_the_address_back() {
        let mut browser = Browser::showing(ONE);
        let load = browser.load("https://bot.test/~a");
        browser.show("https://bot.test/%7Ea");
        assert_ne!(browser.last_load(), Some(load));
        assert_eq!(browser.url().as_deref(), Some("https://bot.test/%7Ea"));
        browser.show(THREE);
        assert_eq!(browser.url().as_deref(), Some(THREE));
    }

    #[test]
    fn a_redirect_to_another_host_keeps_the_token_of_a_bare_address() {
        let (mut browser, target) = (Browser::new(), "https://www.bot.test/?user=1");
        let load = browser.load("https://bot.test?user=1");
        browser.address("https://bot.test/?user=1");
        browser.enter("https://bot.test/?user=1");
        browser.address(target);
        browser.asks_about(target);
        browser.reach("redirected", target);
        browser.reach("committed", target);
        assert_eq!(*browser.heard.loads.borrow(), [load, load]);
        assert_eq!(browser.url().as_deref(), Some(target));
    }

    #[test]
    fn a_clicked_link_moves_the_address_before_it_starts() {
        let mut browser = Browser::showing(ONE);
        browser.say("title", ",\"text\":\"One\"");
        browser.take();
        let (asked, heard) = (Rc::<RefCell<Option<String>>>::default(), Rc::downgrade(&browser.heard));
        let seen = asked.clone();
        browser.answer(move |_| {
            *seen.borrow_mut() = heard.upgrade().unwrap().url.borrow().clone();
            Some(true)
        });
        assert_eq!(browser.ask(TWO, true, false), [true]);
        assert_eq!(asked.borrow().as_deref(), Some(ONE));
        browser.reach("started", ONE);
        browser.address(TWO);
        browser.reach("committed", TWO);
        assert_eq!(browser.take(), [at("decide", TWO, " mainFrame link"), at("address", TWO, ""), "started".into(), "title ".into(), "committed".into()]);
    }

    #[test]
    fn a_failed_link_brings_the_old_address_back() {
        let mut browser = Browser::showing(ONE);
        browser.ask(TWO, true, false);
        browser.reach("started", ONE);
        browser.take();
        browser.fail_at("hostNotFound", ONE);
        assert_eq!(browser.take(), [at("address", ONE, ""), "failed hostNotFound".into()]);
    }

    #[test]
    fn a_frame_that_navigates_does_not_take_the_token_of_a_load() {
        let mut browser = Browser::showing(ONE);
        let load = browser.load(TWO);
        for url in [THREE, TWO, THREE] {
            browser.asks_about(url);
        }
        browser.reach("started", TWO);
        assert_eq!(browser.url().as_deref(), Some(TWO));
        browser.reach("committed", TWO);
        assert_eq!(browser.last_load(), Some(load));
        browser.enter(THREE);
        browser.reach("committed", THREE);
        assert_ne!(browser.last_load(), Some(load));
    }

    #[test]
    fn a_refused_frame_leaves_the_page_alone() {
        let mut browser = Browser::showing(ONE);
        browser.load(TWO);
        browser.answer(|url| Some(url.contains("a.test")));
        assert_eq!(browser.asks_about(THREE), [false]);
        assert_eq!(browser.url().as_deref(), Some(TWO));
        assert_eq!(browser.take(), [at("address", TWO, ""), at("decide", THREE, " mainFrame")]);
    }

    #[test]
    fn history_is_like_a_load() {
        let mut browser = Browser::showing(ONE);
        assert!(send(browser.page, "go", 0, "{\"item\":4}"));
        assert_eq!(browser.commands(), [asks(browser.page, "go", ",\"item\":4")]);
        browser.address(TWO);
        browser.history("4");
        browser.history("4");
        browser.enter(TWO);
        browser.history("");
        assert_eq!(browser.take(), [at("address", TWO, ""), "back true".into(), at("decide", TWO, " mainFrame"), "started".into(), "back false".into()]);
    }

    #[test]
    fn a_back_that_fails_or_stops_leaves_the_old_page_shown() {
        for back in [THREE, TWO] {
            for end in ["fail", "stop", "early stop"] {
                let mut browser = Browser::showing(ONE);
                let shown = |browser: &mut Browser| ["\"https://a.test\"", "\"HTTPS://A.TEST\"", "\"https://b.test\""].map(|origin| browser.post(origin, true).is_some());
                browser.act("go");
                browser.address(back);
                assert_eq!(shown(&mut browser), [true, true, false], "{back} {end}");
                if end != "early stop" {
                    browser.enter(back);
                    assert_eq!(browser.post("\"https://b.test\"", true), None);
                }
                if end != "fail" {
                    browser.act("stop");
                }
                browser.address(ONE);
                match end {
                    "fail" => browser.fail("hostNotFound"),
                    "stop" => browser.fail("cancelled"),
                    _ => {}
                }
                assert_eq!(shown(&mut browser), [true, true, false], "{back} {end}");
                browser.answer(|_| Some(false));
                browser.load("https://c.test/");
                browser.asks_about("https://c.test/");
                assert_eq!(browser.url().as_deref(), Some(ONE), "{back} {end}");
            }
        }
    }

    #[test]
    fn a_back_that_arrives_shows_its_page() {
        let mut browser = Browser::showing(ONE);
        browser.act("go");
        browser.show(THREE);
        assert_eq!(["\"https://a.test\"", "\"https://b.test\""].map(|origin| browser.post(origin, true)), [None, Some("https://b.test".into())]);
    }

    #[test]
    fn a_refused_first_hop_brings_the_old_address_back_once() {
        let part = format!("{ONE}#part");
        for address in [TWO, &part] {
            let mut browser = Browser::showing(ONE);
            browser.answer(|_| Some(false));
            browser.load(address);
            assert_eq!(browser.asks_about(address), [false]);
            browser.address(address);
            if address == TWO {
                browser.address(ONE);
            }
            assert_eq!(browser.take(), [at("address", address, ""), at("decide", address, " mainFrame"), at("address", ONE, "")]);
            assert_eq!(browser.url().as_deref(), Some(ONE));
        }
    }

    #[test]
    fn a_redirect_is_asked_about_and_keeps_the_token() {
        let mut browser = Browser::new();
        let load = browser.load(ONE);
        browser.enter(ONE);
        browser.take();
        browser.address(THREE);
        assert_eq!(browser.asks_about(THREE), [true]);
        browser.reach("redirected", THREE);
        browser.reach("committed", THREE);
        assert_eq!(browser.take(), [at("address", THREE, ""), at("decide", THREE, " mainFrame"), "redirected".into(), "committed".into()]);
        assert_eq!(*browser.heard.loads.borrow(), [load, load]);
    }

    #[test]
    fn a_refused_redirect_is_interrupted_once() {
        let mut browser = Browser::starting(TWO, Some(ONE));
        browser.address(THREE);
        browser.take();
        browser.answer(|_| Some(false));
        assert_eq!(browser.asks_about(THREE), [false]);
        browser.fail_at("interrupted", ONE);
        assert_eq!(browser.take(), [at("decide", THREE, " mainFrame"), at("address", ONE, ""), "failed interrupted".into()]);
    }

    #[test]
    fn a_late_answer_counts_once() {
        let mut browser = Browser::new();
        browser.answer(|_| None);
        let load = browser.load(ONE);
        assert!(browser.asks_about(ONE).is_empty());
        browser.reply(0, true);
        browser.reply(0, false);
        assert_eq!(browser.answers(1), [true]);
        browser.reach("started", ONE);
        browser.reach("committed", ONE);
        assert_eq!(browser.take(), [at("address", ONE, ""), at("decide", ONE, " mainFrame"), "started".into(), "committed".into()]);
        assert_eq!(browser.last_load(), Some(load));
    }

    #[test]
    fn stopping_answers_an_open_question_with_no() {
        let mut browser = Browser::showing(ONE);
        browser.answer(|_| None);
        browser.load(TWO);
        browser.asks_about(TWO);
        let question = browser.questions;
        browser.act("stop");
        browser.reply(1, true);
        assert_eq!(browser.answers(question), [false]);
        assert_eq!(browser.take(), [at("address", TWO, ""), at("decide", TWO, " mainFrame"), at("address", ONE, "")]);
    }

    #[test]
    fn a_new_load_ends_the_question_of_the_old_one() {
        for next in ["load", "reload", "go"] {
            let mut browser = Browser::showing(ONE);
            browser.answer(|_| None);
            browser.asks_about(TWO);
            let question = browser.questions;
            if next == "load" {
                browser.load(THREE);
            } else {
                browser.act(next);
            }
            browser.reply(1, true);
            assert_eq!(browser.answers(question), [false], "{next}");
        }
    }

    #[test]
    fn stop_brings_the_old_address_back_and_cancels() {
        let mut browser = Browser::starting(TWO, Some(ONE));
        browser.take();
        browser.act("stop");
        browser.fail_at("cancelled", ONE);
        assert_eq!(browser.take(), [at("address", ONE, ""), "failed cancelled".into()]);
    }

    #[test]
    fn stopping_an_open_redirect_question_cancels_the_load() {
        let mut browser = Browser::starting(TWO, Some(ONE));
        browser.answer(|_| None);
        browser.address(THREE);
        browser.asks_about(THREE);
        let question = browser.questions;
        browser.take();
        browser.act("stop");
        assert_eq!(browser.answers(question), [false]);
        browser.fail_at("interrupted", ONE);
        assert_eq!(browser.take(), [at("address", ONE, ""), "failed cancelled".into()]);
    }

    #[test]
    fn stopping_a_shown_page_keeps_its_address() {
        let mut browser = Browser::starting(ONE, None);
        browser.reach("committed", ONE);
        browser.take();
        browser.act("stop");
        browser.fail_at("cancelled", ONE);
        assert_eq!(browser.take(), lines(["failed cancelled shown"]));
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_second_load_cancels_the_first() {
        let mut browser = Browser::starting(ONE, Some(THREE));
        browser.take();
        let second = browser.load(TWO);
        browser.fail_at("cancelled", TWO);
        browser.enter(TWO);
        browser.reach("committed", TWO);
        assert_eq!(browser.take(), [at("address", TWO, ""), "failed cancelled".into(), at("decide", TWO, " mainFrame"), "started".into(), "committed".into()]);
        assert_eq!(browser.last_load(), Some(second));
    }

    #[test]
    fn two_loads_at_once_keep_the_address_of_the_second() {
        let mut browser = Browser::showing(THREE);
        browser.load(ONE);
        let second = browser.load(TWO);
        browser.address(THREE);
        browser.asks_about(ONE);
        browser.asks_about(TWO);
        browser.reach("started", THREE);
        browser.address(TWO);
        browser.reach("committed", TWO);
        let decisions = [at("decide", ONE, " mainFrame"), at("decide", TWO, " mainFrame")];
        assert_eq!(browser.take(), [[at("address", ONE, ""), at("address", TWO, "")], decisions, ["started".into(), "committed".into()]].concat());
        assert_eq!(browser.last_load(), Some(second));
    }

    #[test]
    fn a_page_may_change_its_own_address() {
        let mut browser = Browser::showing(ONE);
        let [part, next, last] = ["part", "next", "last"].map(|part| format!("{ONE}#{part}"));
        browser.address(&part);
        assert_eq!(browser.take(), [at("address", &part, "")]);
        browser.load(&next);
        browser.asks_about(&next);
        assert_eq!(browser.take(), [at("address", &next, ""), at("decide", &next, " mainFrame")]);
        browser.answer(|_| Some(false));
        browser.load(TWO);
        browser.asks_about(TWO);
        assert_eq!(browser.url(), Some(next.clone()));
        browser.address(&next);
        browser.address(&last);
        browser.load(TWO);
        browser.asks_about(TWO);
        assert_eq!(browser.url(), Some(last));
    }

    #[test]
    fn a_main_frame_names_its_origin_only_when_it_is_the_shown_page() {
        let mut browser = Browser::showing(ONE);
        let (a, b) = ("\"https://a.test\"", "\"https://b.test\"");
        let mut heard = [(a, true), ("null", true), (b, true), (b, false)].map(|(origin, is_main)| browser.post(origin, is_main)).to_vec();
        browser.ask(THREE, true, false);
        browser.reach("started", ONE);
        heard.push(browser.post(a, true));
        browser.reach("committed", THREE);
        heard.push(browser.post(a, true));
        let [a, b] = ["https://a.test", "https://b.test"].map(|origin| Some(origin.to_owned()));
        assert_eq!(heard, [a.clone(), None, None, b, a, None]);
    }

    #[test]
    fn a_new_window_is_asked_about_and_reported() {
        let mut browser = Browser::showing(ONE);
        assert_eq!(browser.ask(TWO, true, true), [true]);
        browser.say("window", &format!(",\"url\":\"{TWO}\""));
        browser.say("window", ",\"url\":\"\"");
        browser.answer(|_| Some(false));
        assert_eq!(browser.ask(ONE, false, true), [false]);
        assert_eq!(browser.take(), [at("decide", TWO, " newWindow link"), at("window", TWO, ""), at("decide", ONE, " newWindow")]);
        browser.reach("started", ONE);
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_script_address_is_never_loaded() {
        for url in ["javascript:alert(1)", "JavaScript:alert(1)"] {
            let mut browser = Browser::showing(ONE);
            assert!(send(browser.page, "load", 7, &format!("{{\"url\":\"{url}\"}}")));
            assert_eq!(browser.take(), lines([]));
            browser.helper.take();
            assert_eq!(browser.take(), lines(["failed other"]));
            assert_eq!((browser.commands(), browser.url().as_deref()), (vec![], Some(ONE)));
            send(browser.page, "load", 8, &format!("{{\"url\":\"{url}\"}}"));
            loom_webkit_close(browser.page);
            browser.helper.take();
            assert_eq!(browser.take(), lines([]));
        }
    }

    #[test]
    fn a_crash_tells_whether_a_page_was_shown() {
        let mut browser = Browser::showing(ONE);
        browser.load(TWO);
        browser.say("crashed", "");
        assert_eq!(browser.take(), [at("address", TWO, ""), at("address", ONE, ""), "failed other".into()]);
        browser.say("started", "");
        browser.say("finished", "");
        browser.take();
        browser.answer(|_| None);
        browser.asks_about(TWO);
        let question = browser.questions;
        browser.say("crashed", "");
        assert_eq!(browser.answers(question), [false]);
        assert_eq!(browser.take(), [at("decide", TWO, " mainFrame"), "failed other shown".into()]);
    }

    #[test]
    fn a_page_whose_helper_ends_crashes() {
        let mut browser = Browser::showing(ONE);
        browser.load(TWO);
        browser.take();
        browser.helper.quit();
        browser.helper.take();
        assert_eq!(browser.take(), [at("address", ONE, ""), "failed other".into()]);
    }

    #[test]
    fn a_closed_page_sends_nothing_and_refuses_its_questions() {
        let mut browser = Browser::showing(ONE);
        browser.answer(|_| None);
        browser.asks_about(TWO);
        let question = browser.questions;
        browser.take();
        loom_webkit_close(browser.page);
        browser.reply(1, true);
        assert_eq!(browser.answers(question), [false]);
        assert_eq!(browser.commands.last(), Some(&asks(browser.page, "close", "")));
        assert!(browser.asks_about(TWO).is_empty());
        browser.act("reload");
        loom_webkit_close(browser.page);
        assert_eq!(browser.commands(), lines([]));
        assert_eq!(browser.take(), lines([]));
    }

    #[test]
    fn closing_in_the_middle_of_an_event_is_safe() {
        let mut browser = Browser::new();
        let page = browser.page;
        browser.answer(move |_| {
            loom_webkit_close(page);
            Some(true)
        });
        browser.load(ONE);
        assert_eq!(browser.asks_about(ONE), [false]);
        browser.say("started", "");
        assert_eq!(browser.take(), [at("address", ONE, ""), at("decide", ONE, " mainFrame")]);
    }

    #[test]
    fn a_load_from_an_event_is_the_last_word() {
        let mut browser = Browser::showing(ONE);
        let (page, is_first) = (browser.page, Cell::new(true));
        browser.answer(move |_| {
            if is_first.replace(false) {
                send(page, "load", 9, &format!("{{\"url\":\"{THREE}\"}}"));
            }
            Some(true)
        });
        assert_eq!(browser.ask(TWO, true, false), [false]);
        assert_eq!(browser.url().as_deref(), Some(THREE));
        browser.show(THREE);
        assert_eq!(browser.last_load(), Some(9));
    }

    #[test]
    fn only_the_schemes_of_a_browser_load() {
        assert!(["HTTPS", "http", "file", "about", "data", "blob", "javascript", "ws", "wss"].iter().all(|scheme| loads(scheme)));
        assert!(send(0, "loads", 0, "{\"scheme\":\"https\"}"));
        assert!(["tonsite", "", "ftp", "tg"].iter().all(|scheme| !loads(scheme)));
    }
}
