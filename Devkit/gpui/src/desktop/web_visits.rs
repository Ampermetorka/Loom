use super::{
    page_json::{Json, Parts, quoted},
    web_address::{is_script, origin, read, rooted},
    web_page::{CANCELLED, INTERRUPTED, OTHER, WebPage, loads},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

const HOST_NOT_FOUND: u32 = 3;
const RELOAD: i32 = 0;
const HISTORY: i32 = 1;
const MAIN_FRAME: i32 = 0;
const NEW_WINDOW: i32 = 1;
const SUBFRAME: i32 = 2;
const LEAVE: i32 = 3;
const DROPPED: i32 = 9;
const DOWNLOAD_PATIENCE: Duration = Duration::from_millis(200);
const NO_ANSWER: &str = "The page didn't answer.";
const NO_WORLD: &str = "The page has no separate world.";

#[cfg_attr(target_os = "linux", allow(dead_code))]
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Address,
    Started,
    Redirected,
    Committed,
    Finished,
    Failed,
    Title,
    Progress,
    Back,
    Items,
    Decide,
    Message,
    Window,
    Alert,
    Confirm,
    Permission,
    Resource,
    Answer,
    Closed,
    Focused,
    Left,
    Pressed,
}

pub struct Event {
    pub kind: Kind,
    pub number: u64,
    pub value: i32,
    pub first: String,
    pub second: String,
}

impl Event {
    pub fn new(kind: Kind) -> Self {
        Self { kind, number: 0, value: 0, first: String::new(), second: String::new() }
    }
}

pub enum Act {
    Navigate(String),
    Reload,
    Stop,
    Call { number: u64, method: String, values: String },
}

pub trait Shell {
    fn act(&self, page: u32, act: Act);
    fn tell(&self, page: u32, event: Event);
    fn later(&self, time: Duration, then: Box<dyn FnOnce()>);
}

#[derive(Clone)]
pub struct Navigation {
    pub id: u64,
    pub url: String,
    pub kind: i32,
    pub user: bool,
    pub redirect: bool,
    pub body: bool,
}

#[derive(Clone)]
struct Visit {
    id: u64,
    load: u32,
    referrer: Option<String>,
    is_requested: bool,
    is_started: bool,
    is_committed: bool,
    is_refused: bool,
    is_held: bool,
}

struct Request {
    load: u32,
    url: String,
    referrer: Option<String>,
}

enum Question {
    Now(Option<bool>),
    Later(u32, Navigation, Visit),
}

pub type Reply = Box<dyn FnOnce(Option<String>)>;

#[derive(Default)]
struct Page {
    has_engine: bool,
    web: WebPage,
    items: Vec<i64>,
    visit: Option<Visit>,
    request: Option<Request>,
    approval: Option<(String, Visit)>,
    not_links: [Option<String>; 2],
    not_link_ids: HashSet<u64>,
    is_stopping: bool,
    asked: u32,
    questions: HashMap<u64, Question>,
    calls: BTreeMap<u64, Reply>,
    own_loads: u32,
}

impl Page {
    fn next_question(&mut self) -> u32 {
        self.questions.retain(|_, question| matches!(question, Question::Now(_)));
        self.asked += 1;
        self.asked
    }

    fn is_link(&mut self, navigation: &Navigation, is_main: bool) -> bool {
        let is_named = !navigation.redirect && self.not_links[usize::from(is_main)].take().as_ref() == Some(&navigation.url);
        if navigation.user && !navigation.redirect && (is_named || navigation.body) {
            self.not_link_ids.insert(navigation.id);
        }
        navigation.user && !self.not_link_ids.contains(&navigation.id)
    }

    fn running(&self, id: u64) -> Option<&Visit> {
        self.visit.as_ref().filter(|visit| visit.id == id && visit.is_started && !visit.is_refused)
    }
}

pub struct Setup {
    pub folder: String,
    pub profile: String,
    pub is_private: bool,
    pub is_inspectable: bool,
    pub is_transparent: bool,
    pub schemes: Vec<String>,
    pub scripts: Vec<String>,
}

thread_local! {
    static SHELL: RefCell<Option<Rc<dyn Shell>>> = const { RefCell::new(None) };
    static PAGES: RefCell<HashMap<u32, Page>> = RefCell::default();
    static TICKET: Cell<u64> = const { Cell::new(0) };
}

fn bridge(name: &str) -> String {
    format!(
        r#"(() => {{
    const channel = window.chrome && window.chrome.webview;
    if (!channel) return;
    const send = channel.postMessage.bind(channel), text = JSON.stringify, origin = String(self.origin);
    delete window.chrome.webview;
    const postMessage = body => {{
        const fields = {{__proto__: null}};
        if (body !== null && typeof body === "object" && !Array.isArray(body))
            for (const key of Object.keys(body)) if (typeof body[key] === "string") fields[key] = body[key];
        send(text({{__proto__: null, origin, fields}}));
    }};
    window.navigation?.addEventListener("navigate", event => {{
        if (event.destination.sameDocument) return;
        const source = event.sourceElement, name = source?.localName;
        const isForm = !!event.formData || name === "form" || !!source?.form;
        const isLink = name === "a" || name === "area" || event.userInitiated && !isForm;
        send(text({{__proto__: null, notLink: isLink ? "" : event.destination.url}}));
    }});
    const handlers = Object.freeze({{[{name}]: Object.freeze({{postMessage}})}});
    Object.defineProperty(window, "webkit", {{value: Object.freeze({{messageHandlers: handlers}})}});
}})();"#
    )
}

fn wrapped(script: &Parts) -> String {
    let source = script.text("source").unwrap_or_default();
    let source = if script.flag("end") == Some(true) { format!("document.addEventListener(\"DOMContentLoaded\", () => {{\n{source}\n}}, {{once: true}});") } else { source };
    if script.flag("main") == Some(true) { format!("if (window === window.top) {{\n{source}\n}}") } else { source }
}

pub fn setup(options: &Parts) -> Setup {
    let texts = |name: &str| options.list(name).iter().filter_map(Json::text).collect::<Vec<_>>();
    let (store, schemes) = (options.text("store").unwrap_or_default(), texts("schemes"));
    let scripts = options.list("scripts");
    let message = options.get("message").map_or_else(|| quoted(""), Json::source);
    Setup {
        folder: folder(&options.text("folder").unwrap_or_default(), &schemes),
        is_private: store == "private",
        profile: if ["private", "shared"].contains(&store.as_str()) { String::new() } else { store },
        is_inspectable: options.flag("inspectable") == Some(true),
        is_transparent: options.flag("transparent") == Some(true),
        schemes,
        scripts: std::iter::once(bridge(&message)).chain(scripts.iter().filter_map(Json::parts).map(|script| wrapped(&script))).collect(),
    }
}

pub fn folder(place: &str, schemes: &[String]) -> String {
    let name = std::iter::once("pages").chain(schemes.iter().map(String::as_str)).collect::<Vec<_>>().join("-");
    format!("{place}/{name}").replace('/', "\\")
}

pub fn listen(shell: Rc<dyn Shell>) {
    SHELL.set(Some(shell));
}

pub fn ticket() -> u64 {
    TICKET.set(TICKET.get() + 1);
    TICKET.get()
}

fn with<T>(id: u32, change: impl FnOnce(&mut Page) -> T) -> Option<T> {
    PAGES.with_borrow_mut(|pages| pages.get_mut(&id).map(change))
}

fn is_open(id: u32) -> bool {
    with(id, |_| ()).is_some()
}

fn shell() -> Option<Rc<dyn Shell>> {
    SHELL.with_borrow(Option::clone)
}

fn act(id: u32, act: Act) {
    if let Some(shell) = shell().filter(|_| with(id, |page| page.has_engine) == Some(true)) {
        shell.act(id, act);
    }
}

fn tell(id: u32, event: Event) {
    if let Some(shell) = shell().filter(|_| is_open(id)) {
        shell.tell(id, event);
    }
}

fn later(time: Duration, then: impl FnOnce() + 'static) {
    if let Some(shell) = shell() {
        shell.later(time, Box::new(then));
    }
}

fn move_to(id: u32, address: Option<String>) {
    if with(id, |page| page.web.moves(&address)) == Some(true) {
        tell(id, Event { first: address.unwrap_or_default(), ..Event::new(Kind::Address) });
    }
}

fn move_back(id: u32) {
    move_to(id, with(id, |page| page.web.shown.clone()).flatten());
}

pub fn retitle(id: u32, title: String) {
    if with(id, |page| page.web.renames(&title)) == Some(true) {
        tell(id, Event { first: title, ..Event::new(Kind::Title) });
    }
}

fn progress(id: u32, percent: i32) {
    tell(id, Event { value: percent, ..Event::new(Kind::Progress) });
}

fn fail(id: u32, reason: u32, is_committed: bool) {
    tell(id, Event { number: is_committed.into(), value: reason as i32, ..Event::new(Kind::Failed) });
}

fn fail_visit(id: u32, reason: u32) {
    let goes_back = with(id, |page| {
        (page.visit, page.is_stopping) = (None, false);
        page.request.is_none()
    });
    if goes_back == Some(true) {
        move_back(id);
    }
    fail(id, reason, false);
}

pub fn open(id: u32, has_engine: bool) {
    PAGES.with_borrow_mut(|pages| pages.insert(id, Page { has_engine, ..Page::default() }));
}

#[must_use]
pub fn close(id: u32) -> Vec<Reply> {
    let closed = PAGES.with_borrow_mut(|pages| pages.remove(&id));
    closed.map_or_else(Vec::new, |page| page.calls.into_values().collect())
}

pub fn drop_calls(calls: Vec<Reply>) {
    for reply in calls {
        reply(None);
    }
}

fn clear_pending(id: u32) {
    let held = with(id, |page| {
        page.next_question();
        page.approval = None;
        page.visit.take_if(|visit| visit.is_held).map(|visit| (visit.is_started, page.request.is_none()))
    });
    let Some((is_started, goes_back)) = held.flatten() else { return };
    if goes_back {
        move_back(id);
    }
    if is_started {
        fail(id, CANCELLED, false);
    }
}

pub fn load(id: u32, load: u32, url: String, referrer: Option<String>) {
    let Some(has_engine) = with(id, |page| page.has_engine) else { return };
    if !has_engine || is_script(&url) {
        return later(Duration::ZERO, move || fail(id, OTHER, false));
    }
    with(id, |page| page.request = Some(Request { load, url: url.clone(), referrer: referrer.clone() }));
    move_to(id, Some(url.clone()));
    clear_pending(id);
    navigate(id, url, referrer);
}

fn navigate(id: u32, url: String, referrer: Option<String>) {
    let Some(referrer) = referrer else { return act(id, Act::Navigate(url)) };
    let Some(asked) = with(id, |page| page.asked) else { return };
    let values = format!("{{\"url\":{},\"referrer\":{}}}", quoted(&url), quoted(&referrer));
    call(id, "Page.navigate", values, move |answer| {
        if answer.is_none() && with(id, |page| page.asked) == Some(asked) {
            act(id, Act::Navigate(url));
        }
    });
}

pub fn reload(id: u32) {
    clear_pending(id);
    act(id, Act::Reload);
}

pub fn stop(id: u32) {
    let goes_back = with(id, |page| page.request.take().is_some() && page.visit.as_ref().is_none_or(|visit| !visit.is_started || visit.is_committed));
    if goes_back == Some(true) {
        move_back(id);
    }
    clear_pending(id);
    with(id, |page| page.is_stopping |= page.visit.as_ref().is_some_and(|visit| visit.is_started && !visit.is_refused));
    act(id, Act::Stop);
}

fn go(id: u32, item: i64) {
    if with(id, |page| page.items.contains(&item)) == Some(true) {
        clear_pending(id);
        call(id, "Page.navigateToHistoryEntry", format!("{{\"entryId\":{item}}}"), |_| {});
    }
}

fn call(id: u32, method: &str, values: String, reply: impl FnOnce(Option<String>) + 'static) {
    let (number, mut reply) = (ticket(), Some(Box::new(reply) as Reply));
    with(id, |page| {
        if let Some(reply) = reply.take_if(|_| page.has_engine) {
            page.calls.insert(number, reply);
        }
    });
    match reply {
        Some(reply) => reply(None),
        None => act(id, Act::Call { number, method: method.to_owned(), values }),
    }
}

pub fn called(id: u32, number: u64, answer: Option<String>) {
    if let Some(reply) = with(id, |page| page.calls.remove(&number)).flatten() {
        reply(answer);
    }
}

type Outcome = Result<Option<String>, String>;

fn respond(id: u32, ticket: u64, outcome: Outcome) {
    let (value, first) = outcome.map_or_else(|error| (0, error), |value| (1, value.unwrap_or_default()));
    if let Some(shell) = shell() {
        shell.tell(id, Event { number: ticket, value, first, ..Event::new(Kind::Answer) });
    }
}

fn result(answer: Option<&str>) -> Outcome {
    let Some(answer) = answer.and_then(Parts::read) else { return Err(NO_ANSWER.into()) };
    if let Some(details) = answer.get("exceptionDetails").and_then(Json::parts) {
        let thrown = details.get("exception").and_then(Json::parts);
        let said = thrown.as_ref().and_then(|thrown| {
            let is_null = || thrown.sorted().iter().any(|(name, _)| name == "value").then(|| "<null>".into());
            thrown.text("description").or_else(|| thrown.text("value")).or_else(|| thrown.get("value").map(Json::source)).or_else(is_null)
        });
        let message = said.or_else(|| details.text("text")).unwrap_or_default();
        return Err(message.split("\n    at ").next().unwrap_or_default().into());
    }
    Ok(answer.get("result").and_then(Json::parts).and_then(|result| result.get("value").map(Json::source)))
}

fn evaluate(id: u32, expression: &str, world: Option<i64>, then: impl FnOnce(Outcome) + 'static) {
    let world = world.map_or_else(String::new, |world| format!(",\"contextId\":{world}"));
    let values = format!("{{\"expression\":{},\"awaitPromise\":true,\"returnByValue\":true{world}}}", quoted(expression));
    call(id, "Runtime.evaluate", values, move |answer| then(result(answer.as_deref())));
}

fn function(body: &str, arguments: &Parts) -> String {
    let arguments = arguments.sorted();
    let (names, values): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
    format!("(async function({}) {{\n{body}\n}}).apply(undefined, [{}])", names.join(", "), values.join(","))
}

fn evaluate_apart(id: u32, expression: String, then: impl FnOnce(Outcome) + 'static) {
    call(id, "Page.getFrameTree", "{}".into(), move |answer| {
        let tree = answer.as_deref().and_then(Parts::read).and_then(|answer| answer.get("frameTree")?.parts());
        let Some(frame) = tree.and_then(|tree| tree.get("frame")?.parts()?.text("id")) else { return then(Err(NO_WORLD.into())) };
        let values = format!("{{\"frameId\":{},\"worldName\":\"telegram\"}}", quoted(&frame));
        call(id, "Page.createIsolatedWorld", values, move |answer| {
            let world = answer.as_deref().and_then(Parts::read).and_then(|answer| answer.get("executionContextId")?.whole());
            match world {
                Some(world) => evaluate(id, &expression, Some(world), then),
                None => then(Err(NO_WORLD.into())),
            }
        });
    });
}

pub fn ask(id: u32, ticket: u64, action: &str, source: &str) -> bool {
    let Some(values) = Parts::read(source) else { return false };
    let text = |name: &str| values.text(name).unwrap_or_default();
    if action == "loads" {
        return loads(&text("scheme"));
    }
    if !is_open(id) {
        return false;
    }
    let then = move |outcome| respond(id, ticket, outcome);
    match action {
        "go" => values.get("item").and_then(Json::whole).into_iter().for_each(|item| go(id, item)),
        "run" => evaluate(id, &text("script"), None, then),
        "call" => {
            let Some(arguments) = values.get("arguments").and_then(Json::parts) else { return false };
            let expression = function(&text("function"), &arguments);
            if values.flag("isolated") == Some(true) {
                evaluate_apart(id, expression, then);
            } else {
                evaluate(id, &expression, None, then);
            }
        }
        "find" if text("text").is_empty() => then(Ok(Some("false".into()))),
        "find" => {
            let found = function("return window.find(text, false, backwards, true)", &values);
            evaluate_apart(id, found, move |outcome| then(Ok(Some((outcome == Ok(Some("true".into()))).to_string()))));
        }
        method => call(id, method, source.to_owned(), |_| {}),
    }
    true
}

fn matches(url: &str, address: &str) -> bool {
    url == address || read(address).as_deref() == Some(url) || rooted(url).as_deref() == Some(address)
}

pub fn allows(id: u32, navigation: Navigation) -> bool {
    let current = with(id, |page| page.visit.clone().filter(|visit| navigation.redirect && visit.id == navigation.id));
    if let Some(current) = current.flatten() {
        return !current.is_refused && decide(id, navigation, current);
    }
    let approved = with(id, |page| {
        let (_, visit) = page.approval.take_if(|(url, _)| *url == navigation.url)?;
        page.visit = None;
        Some(Visit { id: navigation.id, ..visit })
    });
    if let Some(next) = approved.flatten() {
        return proceed(id, next, &navigation.url);
    }
    clear_pending(id);
    end_previous(id);
    let next = with(id, |page| {
        let requested = page.request.take().filter(|request| matches(&request.url, &navigation.url));
        page.own_loads += u32::from(requested.is_none());
        let (load, is_requested, referrer) = requested.map_or((u32::MAX - page.own_loads, false, None), |request| (request.load, true, request.referrer));
        Visit { id: navigation.id, load, referrer, is_requested, is_started: false, is_committed: false, is_refused: false, is_held: false }
    });
    next.is_some_and(|next| decide(id, navigation, next))
}

fn end_previous(id: u32) {
    let ended = with(id, |page| {
        let ended = page.visit.take_if(|visit| visit.is_started && !visit.is_committed && !visit.is_refused).is_some();
        page.is_stopping &= !ended;
        ended
    });
    if ended == Some(true) {
        fail(id, CANCELLED, false);
    }
}

fn question(id: u32, ticket: u64, address: Option<String>, is_link: bool, target: i32) -> Option<bool> {
    with(id, |page| page.questions.insert(ticket, Question::Now(None)));
    tell(id, Event { number: ticket, value: i32::from(is_link) | target << 1, first: address.unwrap_or_default(), ..Event::new(Kind::Decide) });
    match with(id, |page| page.questions.remove(&ticket)).flatten() {
        Some(Question::Now(answer)) => answer,
        _ => None,
    }
}

fn decide(id: u32, navigation: Navigation, next: Visit) -> bool {
    let address = read(&navigation.url);
    if next.is_started || navigation.kind == HISTORY {
        move_to(id, address.clone());
    }
    let is_new = ![RELOAD, HISTORY].contains(&navigation.kind) && !next.is_requested;
    let Some((is_link, asked)) = with(id, |page| (page.is_link(&navigation, true) && is_new, page.next_question())) else { return false };
    let ticket = ticket();
    let answer = question(id, ticket, address, is_link, MAIN_FRAME);
    if with(id, |page| page.asked) != Some(asked) {
        return false;
    }
    match answer {
        Some(true) => return proceed(id, next, &navigation.url),
        Some(false) => refuse(id, next),
        None => {
            with(id, |page| {
                page.visit = Some(Visit { is_refused: true, is_held: true, ..next.clone() });
                page.questions.insert(ticket, Question::Later(asked, navigation, next));
            });
        }
    }
    false
}

pub fn answer(id: u32, ticket: u64, is_allowed: bool) -> bool {
    let later = with(id, |page| match page.questions.get_mut(&ticket)? {
        Question::Now(answer) => {
            answer.get_or_insert(is_allowed);
            Some(None)
        }
        Question::Later(..) => Some(page.questions.remove(&ticket)),
    });
    let Some(later) = later.flatten() else { return false };
    let Some(Question::Later(asked, navigation, next)) = later else { return true };
    if with(id, |page| page.asked) != Some(asked) {
        return true;
    }
    if !is_allowed || navigation.body {
        refuse(id, next);
    } else {
        let referrer = next.referrer.clone();
        with(id, |page| page.approval = Some((navigation.url.clone(), next)));
        navigate(id, navigation.url, referrer);
    }
    true
}

fn refuse(id: u32, next: Visit) {
    let is_started = next.is_started;
    with(id, |page| page.visit = Some(Visit { is_refused: true, ..next }));
    move_back(id);
    if is_started {
        fail(id, INTERRUPTED, false);
    }
}

fn proceed(id: u32, next: Visit, address: &str) -> bool {
    let started = Event { number: next.load.into(), ..Event::new(if next.is_started { Kind::Redirected } else { Kind::Started }) };
    with(id, |page| page.visit = Some(Visit { is_started: true, ..next }));
    move_to(id, read(address));
    tell(id, started);
    progress(id, 10);
    is_open(id)
}

pub fn allows_frame(id: u32, navigation: &Navigation) -> bool {
    if ["about:blank", "about:srcdoc"].contains(&navigation.url.as_str()) {
        return is_open(id);
    }
    let Some(is_link) = with(id, |page| page.is_link(navigation, false)) else { return false };
    question(id, ticket(), read(&navigation.url), is_link, SUBFRAME) == Some(true) && is_open(id)
}

pub fn open_window(id: u32, address: &str, is_user: bool) {
    let url = read(address);
    if question(id, ticket(), url.clone(), is_user, NEW_WINDOW) == Some(true)
        && let Some(first) = url
    {
        tell(id, Event { first, ..Event::new(Kind::Window) });
    }
}

pub fn commit(id: u32, navigation: u64) {
    let load = with(id, |page| {
        page.running(navigation).filter(|visit| !visit.is_committed)?;
        let visit = page.visit.as_mut()?;
        visit.is_committed = true;
        (page.not_links, page.is_stopping) = ([None, None], false);
        page.not_link_ids.clear();
        page.web.shown.clone_from(&page.web.url);
        Some(visit.load)
    });
    let Some(load) = load.flatten() else { return };
    retitle(id, String::new());
    progress(id, 50);
    tell(id, Event { number: load.into(), ..Event::new(Kind::Committed) });
}

fn reason(status: Option<i32>) -> u32 {
    match status {
        Some(13) => HOST_NOT_FOUND,
        Some(14) => CANCELLED,
        _ => OTHER,
    }
}

pub fn complete(id: u32, navigation: u64, status: Option<i32>) {
    let current = with(id, |page| page.running(navigation).map(|visit| (visit.is_committed, page.is_stopping)));
    let Some((is_committed, is_stopping)) = current.flatten() else { return };
    if is_committed {
        with(id, |page| (page.visit, page.is_stopping) = (None, false));
        if is_stopping || status == Some(DROPPED) {
            return fail(id, CANCELLED, true);
        }
        if status.is_some_and(|status| status != 0) {
            return fail(id, reason(status), true);
        }
        progress(id, 100);
        return tell(id, Event::new(Kind::Finished));
    }
    if is_stopping {
        return fail_visit(id, CANCELLED);
    }
    if status != Some(DROPPED) {
        return fail_visit(id, reason(status));
    }
    later(DOWNLOAD_PATIENCE, move || {
        if with(id, |page| page.visit.as_ref().is_some_and(|visit| visit.id == navigation)) == Some(true) {
            fail_visit(id, OTHER);
        }
    });
}

pub fn download(id: u32) {
    if with(id, |page| page.visit.as_ref().is_some_and(|visit| visit.is_started && !visit.is_committed && !visit.is_refused)) == Some(true) {
        fail_visit(id, INTERRUPTED);
    }
}

pub fn show(id: u32, address: &str) {
    let Some(address) = read(address) else { return };
    let moves = with(id, |page| {
        if page.visit.as_ref().is_some_and(|visit| visit.is_started && !visit.is_committed) {
            return false;
        }
        page.web.shown = Some(address.clone());
        page.request.take_if(|request| matches(&request.url, &address));
        page.request.is_none()
    });
    if moves == Some(true) {
        move_to(id, Some(address));
    }
}

pub fn history(id: u32, can_go_back: bool) {
    if with(id, |page| page.web.turns(can_go_back)) == Some(true) {
        tell(id, Event { value: can_go_back.into(), ..Event::new(Kind::Back) });
    }
    call(id, "Page.getNavigationHistory", "{}".into(), move |answer| {
        let Some(answer) = answer.as_deref().and_then(Parts::read) else { return };
        let Some(current) = answer.get("currentIndex").and_then(Json::whole).and_then(|current| i32::try_from(current).ok()) else { return };
        if answer.get("entries").is_none() {
            return;
        }
        let items: Vec<i64> = answer.list("entries").iter().filter_map(|entry| entry.parts()?.get("id")?.whole()).collect();
        let first = items.iter().map(i64::to_string).collect::<Vec<_>>().join(" ");
        with(id, |page| page.items = items);
        tell(id, Event { value: current, first, ..Event::new(Kind::Items) });
    });
}

pub fn message(id: u32, text: &str, source: String, is_main: bool) {
    let body = Parts::read(text);
    if let Some(address) = body.as_ref().and_then(|body| body.text("notLink")) {
        with(id, |page| page.not_links[usize::from(is_main)] = Some(address));
        return;
    }
    let (sender, named) = (origin(Some(&source)), body.as_ref().and_then(|body| origin(body.text("origin").as_deref())));
    let first = body.and_then(|body| body.get("fields").map(Json::source)).unwrap_or_default();
    let second = if is_main && sender.is_some() && sender == named { source } else { String::new() };
    tell(id, Event { value: is_main.into(), first, second, ..Event::new(Kind::Message) });
}

pub fn dialog(id: u32, kind: i32) -> Result<Kind, bool> {
    match kind {
        0 if is_open(id) => Ok(Kind::Alert),
        1 if is_open(id) => Ok(Kind::Confirm),
        _ => Err(kind == LEAVE),
    }
}

pub fn asks_permission(id: u32, kind: i32) -> bool {
    is_open(id) && [1, 2].contains(&kind)
}

pub fn serves(id: u32) -> bool {
    is_open(id)
}

pub fn crash(id: u32) {
    drop_calls(with(id, |page| std::mem::take(&mut page.calls)).unwrap_or_default().into_values().collect());
    later(Duration::ZERO, move || end(id));
}

fn end(id: u32) {
    let is_committed = with(id, |page| {
        let is_committed = page.request.is_none() && page.visit.as_ref().is_none_or(|visit| visit.is_committed);
        (page.visit, page.request, page.approval, page.not_links) = (None, None, None, [None, None]);
        page.not_link_ids.clear();
        page.next_question();
        is_committed
    });
    let Some(is_committed) = is_committed else { return };
    if !is_committed {
        move_back(id);
    }
    fail(id, OTHER, is_committed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "https://a.test/one";
    const TWO: &str = "https://a.test/two";
    const THREE: &str = "https://b.test/three";
    const REASONS: [&str; 5] = ["other", "cancelled", "interrupted", "hostNotFound", "fileNotFound"];
    const NEW: i32 = 2;

    type Decision = Box<dyn Fn(&str) -> Option<bool>>;

    #[derive(Default)]
    struct Heard {
        log: RefCell<Vec<String>>,
        calls: RefCell<Vec<String>>,
        answers: RefCell<HashMap<&'static str, &'static str>>,
        decision: RefCell<Option<Decision>>,
        questions: RefCell<Vec<u64>>,
        loads: RefCell<Vec<u64>>,
        messages: RefCell<Vec<(bool, String, String)>>,
        outcomes: RefCell<Vec<(u64, Outcome)>>,
        items: RefCell<Vec<(i32, String)>>,
        url: RefCell<Option<String>>,
        waiting: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl Shell for Heard {
        fn act(&self, page: u32, act: Act) {
            let line = match act {
                Act::Navigate(url) => format!("navigate {url}"),
                Act::Reload => "reload".into(),
                Act::Stop => "stop".into(),
                Act::Call { number, method, values } => {
                    self.calls.borrow_mut().push(format!("{method} {values}"));
                    let answer = self.answers.borrow().get(method.as_str()).map(|answer| answer.to_string());
                    return called(page, number, answer);
                }
            };
            self.calls.borrow_mut().push(line);
        }

        fn tell(&self, page: u32, event: Event) {
            let Event { kind, number, value, first, second } = event;
            let line = match kind {
                Kind::Decide => {
                    let (target, link) = (["mainFrame", "newWindow", "subframe"][value as usize >> 1], if value & 1 == 1 { " link" } else { "" });
                    self.log.borrow_mut().push(format!("decide {first} {target}{link}"));
                    let decision = self.decision.borrow().as_ref().map_or(Some(true), |decision| decision(&first));
                    match decision {
                        Some(is_allowed) => assert!(answer(page, number, is_allowed) || !is_open(page)),
                        None => self.questions.borrow_mut().push(number),
                    }
                    return;
                }
                Kind::Address => {
                    *self.url.borrow_mut() = Some(first.clone()).filter(|url| !url.is_empty());
                    if first.is_empty() {
                        return;
                    }
                    format!("address {first}")
                }
                Kind::Redirected | Kind::Committed => {
                    self.loads.borrow_mut().push(number);
                    if kind == Kind::Committed { "committed" } else { "redirected" }.into()
                }
                Kind::Started => "started".into(),
                Kind::Finished => "finished".into(),
                Kind::Failed => format!("failed {}{}", REASONS[value as usize], if number == 1 { " shown" } else { "" }),
                Kind::Title => format!("title {first}"),
                Kind::Back => format!("back {}", value == 1),
                Kind::Window => format!("window {first}"),
                Kind::Message => return self.messages.borrow_mut().push((value == 1, first, second)),
                Kind::Answer => {
                    let outcome = if value == 1 { Ok(Some(first).filter(|first| !first.is_empty())) } else { Err(first) };
                    return self.outcomes.borrow_mut().push((number, outcome));
                }
                Kind::Items => return self.items.borrow_mut().push((value, first)),
                _ => return,
            };
            self.log.borrow_mut().push(line);
        }

        fn later(&self, _: Duration, then: Box<dyn FnOnce()>) {
            self.waiting.borrow_mut().push(then);
        }
    }

    struct Browser {
        page: u32,
        heard: Rc<Heard>,
        loads: u32,
    }

    impl Browser {
        fn with_engine(has_engine: bool) -> Self {
            thread_local!(static LAST: Cell<u32> = const { Cell::new(0) });
            let (page, heard) = (LAST.get() + 1, Rc::<Heard>::default());
            LAST.set(page);
            listen(heard.clone());
            open(page, has_engine);
            Self { page, heard, loads: 0 }
        }

        fn new() -> Self {
            Self::with_engine(true)
        }

        fn shown() -> Self {
            let browser = Self::new();
            browser.show(1, ONE);
            browser.take();
            browser
        }

        fn navigation(id: u64, url: &str) -> Navigation {
            Navigation { id, url: url.into(), kind: NEW, user: true, redirect: false, body: false }
        }

        fn start(&self, id: u64, url: &str) -> bool {
            allows(self.page, Self::navigation(id, url))
        }

        fn redirect(&self, id: u64, url: &str) -> bool {
            allows(self.page, Navigation { redirect: true, ..Self::navigation(id, url) })
        }

        fn show(&self, id: u64, url: &str) {
            self.start(id, url);
            commit(self.page, id);
            complete(self.page, id, None);
        }

        fn load(&mut self, url: &str) -> u64 {
            self.loads += 1;
            load(self.page, self.loads, url.into(), None);
            self.loads.into()
        }

        fn begin(&mut self, id: u64, url: &str) -> u64 {
            let load = self.load(url);
            assert!(self.start(id, url));
            self.take();
            load
        }

        fn decides(&self, decision: impl Fn(&str) -> Option<bool> + 'static) {
            *self.heard.decision.borrow_mut() = Some(Box::new(decision));
        }

        fn answers(&self, method: &'static str, answer: &'static str) {
            self.heard.answers.borrow_mut().insert(method, answer);
        }

        fn name(&self, not_link: &str, is_main: bool) {
            message(self.page, &format!("{{\"notLink\": \"{not_link}\"}}"), ONE.into(), is_main);
        }

        fn question(&self, index: usize) -> u64 {
            self.heard.questions.borrow()[index]
        }

        fn take(&self) -> Vec<String> {
            self.heard.log.take()
        }

        fn calls(&self) -> Vec<String> {
            self.heard.calls.borrow().clone()
        }

        fn last_call(&self) -> String {
            self.heard.calls.borrow().last().cloned().unwrap_or_default()
        }

        fn url(&self) -> Option<String> {
            self.heard.url.borrow().clone()
        }

        fn loads(&self) -> Vec<u64> {
            self.heard.loads.borrow().clone()
        }

        fn settle(&self) {
            for then in self.heard.waiting.take() {
                then();
            }
        }

        fn end(&self) {
            crash(self.page);
            self.settle();
        }

        fn close(&self) {
            drop_calls(close(self.page));
        }

        fn ask(&self, ticket: u64, action: &str, values: &str) -> Option<Outcome> {
            assert!(ask(self.page, ticket, action, values));
            self.heard.outcomes.borrow_mut().pop().filter(|(answered, _)| *answered == ticket).map(|(_, outcome)| outcome)
        }
    }

    impl Drop for Browser {
        fn drop(&mut self) {
            self.close();
        }
    }

    fn value(text: &str) -> Option<Outcome> {
        Some(Ok(Some(text.into())))
    }

    fn error(text: &str) -> Option<Outcome> {
        Some(Err(text.into()))
    }

    #[test]
    fn a_load_follows_the_order_of_the_contract_and_brings_its_own_token() {
        let mut browser = Browser::new();
        let load = browser.load(ONE);
        assert_eq!(browser.take(), [format!("address {ONE}")]);
        assert_eq!(browser.calls(), [format!("navigate {ONE}")]);
        assert!(browser.start(1, ONE));
        assert_eq!(browser.take(), [format!("decide {ONE} mainFrame"), "started".into()]);
        commit(browser.page, 1);
        retitle(browser.page, "One".into());
        complete(browser.page, 1, None);
        assert_eq!(browser.take(), ["committed", "title One", "finished"]);
        assert_eq!(browser.loads(), [load]);
    }

    #[test]
    fn the_root_slash_comes_before_the_query_and_fragment() {
        for (requested, actual) in [
            ("https://a.test", "https://a.test/"),
            ("http://a.test?q=1", "http://a.test/?q=1"),
            ("https://a.test:8443#part", "https://a.test:8443/#part"),
            ("https://a.test?start=x%2Fy#section", "https://a.test/?start=x%2Fy#section"),
            ("site://a.test/page", "site://a.test/page/"),
        ] {
            let mut browser = Browser::new();
            let load = browser.load(requested);
            assert!(browser.start(1, actual));
            assert_eq!(browser.take(), [format!("address {requested}"), format!("decide {actual} mainFrame"), format!("address {actual}"), "started".into()]);
            assert_eq!(browser.url().as_deref(), Some(actual));
            assert!(browser.redirect(1, THREE));
            commit(browser.page, 1);
            assert_eq!(browser.take(), [format!("address {THREE}"), format!("decide {THREE} mainFrame"), "redirected".into(), "committed".into()]);
            assert_eq!(browser.loads(), [load, load]);
        }
    }

    #[test]
    fn a_changed_address_does_not_take_the_requested_load() {
        for (requested, actual) in [
            (ONE, "https://a.test/one/"),
            ("https://a.test/one?q", "https://a.test/one/?q"),
            ("https://a.test/?q=x", "https://a.test/?q=x/"),
            ("https://a.test/#x", "https://a.test/#x/"),
            ("https://a.test?x=%2F", "https://a.test/?x=/"),
            ("https://a.test?x", "https://b.test/?x"),
            ("https://a.test?x", "http://a.test/?x"),
            ("https://a.test:8443#x", "https://a.test:8444/#x"),
        ] {
            let mut browser = Browser::new();
            let load = browser.load(requested);
            browser.show(1, actual);
            assert!(browser.take().contains(&format!("decide {actual} mainFrame link")), "{requested}");
            assert_eq!(browser.loads().len(), 1);
            assert_ne!(browser.loads(), [load]);
        }
    }

    #[test]
    fn a_refused_root_address_does_not_commit() {
        let mut browser = Browser::shown();
        browser.decides(|_| Some(false));
        browser.load("https://a.test?q");
        assert!(!browser.start(2, "https://a.test/?q"));
        commit(browser.page, 2);
        assert_eq!(browser.take(), ["address https://a.test?q".into(), "decide https://a.test/?q mainFrame".into(), format!("address {ONE}")]);
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_fragment_at_the_root_clears_only_its_own_request() {
        let mut browser = Browser::new();
        browser.show(1, "https://a.test/");
        browser.load("https://a.test#next");
        browser.take();
        show(browser.page, "https://a.test/#other");
        assert!(browser.take().is_empty());
        assert_eq!(browser.url().as_deref(), Some("https://a.test#next"));
        show(browser.page, "https://a.test/#next");
        show(browser.page, "https://a.test/#last");
        assert_eq!(browser.take(), ["address https://a.test/#next", "address https://a.test/#last"]);
    }

    #[test]
    fn an_answer_with_an_error_status_still_finishes() {
        let mut browser = Browser::new();
        browser.begin(1, ONE);
        commit(browser.page, 1);
        complete(browser.page, 1, Some(0));
        assert_eq!(browser.take(), ["committed", "finished"]);
    }

    #[test]
    fn a_clicked_link_is_asked_about_while_the_old_address_stands() {
        let browser = Browser::shown();
        retitle(browser.page, "One".into());
        browser.take();
        let (heard, asked) = (browser.heard.clone(), Rc::new(RefCell::new(None)));
        let seen = asked.clone();
        browser.decides(move |_| {
            seen.replace(heard.url.borrow().clone());
            Some(true)
        });
        assert!(browser.start(2, TWO));
        assert_eq!(asked.take().as_deref(), Some(ONE));
        commit(browser.page, 2);
        assert_eq!(browser.take(), [format!("decide {TWO} mainFrame link"), format!("address {TWO}"), "started".into(), "title ".into(), "committed".into()]);
        browser.decides(|_| None);
    }

    #[test]
    fn a_script_or_a_form_after_a_click_is_not_a_link() {
        for is_main in [true, false] {
            let (browser, target) = (Browser::shown(), if is_main { "mainFrame" } else { "subframe" });
            let start = |navigation: Navigation, is_main: bool| if is_main { allows(browser.page, navigation) } else { allows_frame(browser.page, &navigation) };
            let new = Browser::navigation;
            let redirect = |id, url| Navigation { redirect: true, ..new(id, url) };
            let decisions = || browser.take().into_iter().filter(|line| line.starts_with("decide")).collect::<Vec<_>>();
            browser.name(TWO, is_main);
            browser.name(THREE, is_main);
            assert!(start(new(2, THREE), is_main));
            browser.name(ONE, false);
            assert!(start(new(5, ONE), false) && start(redirect(2, TWO), is_main));
            assert!(start(Navigation { body: true, ..new(3, THREE) }, is_main) && start(redirect(3, TWO), is_main));
            let expected = [(THREE, target), (ONE, "subframe"), (TWO, target), (THREE, target), (TWO, target)];
            assert_eq!(decisions(), expected.map(|(url, target)| format!("decide {url} {target}")));
            assert!(start(new(4, THREE), is_main) && start(redirect(4, TWO), is_main));
            assert_eq!(decisions(), [THREE, TWO].map(|url| format!("decide {url} {target} link")));
            assert!(browser.heard.messages.borrow().is_empty());
        }
    }

    #[test]
    fn what_the_page_does_not_name_stays_a_link() {
        let cases: [fn(&Browser); 4] = [
            |browser| {
                browser.name(THREE, true);
                browser.name(TWO, true);
            },
            |browser| {
                browser.name(THREE, true);
                browser.name("", true);
            },
            |browser| browser.name(THREE, false),
            |browser| {
                browser.start(2, TWO);
                browser.name(THREE, true);
                commit(browser.page, 2);
            },
        ];
        for prepare in cases {
            let browser = Browser::shown();
            prepare(&browser);
            assert!(browser.start(3, THREE));
            assert!(browser.take().contains(&format!("decide {THREE} mainFrame link")));
        }
    }

    #[test]
    fn reload_and_history_are_not_links() {
        let browser = Browser::shown();
        let start = |id, url, kind| allows(browser.page, Navigation { kind, user: false, ..Browser::navigation(id, url) });
        assert!(start(2, ONE, RELOAD));
        commit(browser.page, 2);
        complete(browser.page, 2, None);
        assert_eq!(browser.take(), [format!("decide {ONE} mainFrame"), "started".into(), "committed".into(), "finished".into()]);
        assert!(start(3, TWO, HISTORY));
        assert_eq!(browser.take(), [format!("address {TWO}"), format!("decide {TWO} mainFrame"), "started".into()]);
        for kind in [RELOAD, HISTORY] {
            assert!(allows(browser.page, Navigation { kind, ..Browser::navigation(4, THREE) }));
            assert!(browser.take().contains(&format!("decide {THREE} mainFrame")));
        }
    }

    #[test]
    fn a_refused_first_hop_brings_the_old_address_back() {
        let mut browser = Browser::shown();
        browser.decides(|_| Some(false));
        browser.load(TWO);
        assert!(!browser.start(2, TWO));
        complete(browser.page, 2, Some(14));
        assert_eq!(browser.take(), [format!("address {TWO}"), format!("decide {TWO} mainFrame"), format!("address {ONE}")]);
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_redirect_is_asked_about_and_keeps_the_token() {
        let mut browser = Browser::new();
        let load = browser.begin(1, ONE);
        assert!(browser.redirect(1, THREE));
        commit(browser.page, 1);
        assert_eq!(browser.take(), [format!("address {THREE}"), format!("decide {THREE} mainFrame"), "redirected".into(), "committed".into()]);
        assert_eq!(browser.loads(), [load, load]);
    }

    #[test]
    fn a_refused_redirect_is_interrupted_once() {
        let mut browser = Browser::shown();
        browser.begin(2, TWO);
        browser.decides(|_| Some(false));
        assert!(!browser.redirect(2, THREE));
        assert!(!browser.redirect(2, THREE));
        complete(browser.page, 2, Some(14));
        browser.settle();
        assert_eq!(browser.take(), [format!("address {THREE}"), format!("decide {THREE} mainFrame"), format!("address {ONE}"), "failed interrupted".into()]);
    }

    #[test]
    fn a_late_yes_starts_the_navigation_again_without_a_second_question() {
        let mut browser = Browser::new();
        browser.decides(|_| None);
        let load = browser.load(ONE);
        assert!(!browser.start(1, ONE));
        complete(browser.page, 1, Some(14));
        assert!(answer(browser.page, browser.question(0), true));
        assert!(!answer(browser.page, browser.question(0), true));
        assert_eq!(browser.calls(), [format!("navigate {ONE}"), format!("navigate {ONE}")]);
        assert!(browser.start(2, ONE));
        commit(browser.page, 2);
        complete(browser.page, 2, None);
        assert_eq!(browser.take(), [format!("address {ONE}"), format!("decide {ONE} mainFrame"), "started".into(), "committed".into(), "finished".into()]);
        assert_eq!(browser.loads(), [load]);
    }

    #[test]
    fn an_approval_is_used_up_by_one_navigation() {
        let browser = Browser::shown();
        browser.decides(|_| None);
        assert!(!browser.start(2, TWO));
        assert!(answer(browser.page, browser.question(0), true));
        assert!(browser.start(3, TWO));
        commit(browser.page, 3);
        complete(browser.page, 3, None);
        browser.take();
        assert!(!browser.start(4, TWO));
        assert_eq!(browser.take(), [format!("decide {TWO} mainFrame link")]);
        assert!(!browser.start(5, TWO));
        assert!(!answer(browser.page, browser.question(1), true));
        assert!(answer(browser.page, browser.question(2), false));
        assert!(!browser.start(6, TWO));
    }

    #[test]
    fn an_approval_counts_for_its_address_only() {
        let browser = Browser::shown();
        browser.decides(|_| None);
        assert!(!browser.start(2, TWO));
        answer(browser.page, browser.question(0), true);
        browser.take();
        assert!(!browser.start(3, THREE));
        assert_eq!(browser.take(), [format!("decide {THREE} mainFrame link")]);
        assert!(!browser.start(4, TWO));
        assert_eq!(browser.heard.questions.borrow().len(), 3);
    }

    #[test]
    fn a_late_yes_cannot_repeat_a_sent_form() {
        let browser = Browser::shown();
        browser.decides(|_| None);
        assert!(!allows(browser.page, Navigation { body: true, ..Browser::navigation(2, TWO) }));
        answer(browser.page, browser.question(0), true);
        assert!(browser.calls().is_empty());
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_dropped_or_outdated_question_loads_nothing() {
        let browser = Browser::shown();
        browser.decides(|_| None);
        assert!(!browser.start(2, TWO));
        answer(browser.page, browser.question(0), false);
        assert!(!browser.start(3, TWO));
        stop(browser.page);
        answer(browser.page, browser.question(1), true);
        assert_eq!(browser.calls(), ["stop"]);
    }

    #[test]
    fn stopping_an_open_redirect_question_cancels_the_load() {
        let mut browser = Browser::shown();
        browser.begin(2, TWO);
        browser.decides(|_| None);
        assert!(!browser.redirect(2, THREE));
        browser.take();
        stop(browser.page);
        complete(browser.page, 2, Some(14));
        assert_eq!(browser.take(), [format!("address {ONE}"), "failed cancelled".into()]);
    }

    #[test]
    fn stop_brings_the_old_address_back_and_cancels() {
        let mut browser = Browser::shown();
        browser.begin(2, TWO);
        stop(browser.page);
        complete(browser.page, 2, Some(9));
        assert_eq!(browser.take(), [format!("address {ONE}"), "failed cancelled".into()]);
    }

    #[test]
    fn stopping_a_shown_page_keeps_its_address() {
        let mut browser = Browser::new();
        browser.begin(1, ONE);
        commit(browser.page, 1);
        browser.take();
        stop(browser.page);
        complete(browser.page, 1, Some(9));
        assert_eq!(browser.take(), ["failed cancelled shown"]);
        assert_eq!(browser.url().as_deref(), Some(ONE));
    }

    #[test]
    fn a_second_load_cancels_the_first() {
        let mut browser = Browser::new();
        browser.begin(1, ONE);
        let second = browser.load(TWO);
        complete(browser.page, 1, Some(9));
        assert!(browser.start(2, TWO));
        commit(browser.page, 2);
        browser.settle();
        assert_eq!(browser.take(), [format!("address {TWO}"), "failed cancelled".into(), format!("decide {TWO} mainFrame"), "started".into(), "committed".into()]);
        assert_eq!(browser.loads().last(), Some(&second));
    }

    #[test]
    fn a_download_is_interrupted_and_a_lost_connection_is_not() {
        let browser = Browser::shown();
        assert!(browser.start(2, TWO));
        browser.take();
        complete(browser.page, 2, Some(9));
        download(browser.page);
        browser.settle();
        assert_eq!(browser.take(), [format!("address {ONE}"), "failed interrupted".into()]);
        assert!(browser.start(3, TWO));
        browser.take();
        complete(browser.page, 3, Some(9));
        assert!(browser.take().is_empty());
        browser.settle();
        assert_eq!(browser.take(), [format!("address {ONE}"), "failed other".into()]);
    }

    #[test]
    fn an_unknown_host_is_reported_as_such() {
        let mut browser = Browser::new();
        browser.begin(1, ONE);
        complete(browser.page, 1, Some(13));
        assert_eq!(browser.take(), ["failed hostNotFound"]);
    }

    #[test]
    fn a_page_may_change_its_own_address() {
        let mut browser = Browser::shown();
        show(browser.page, "https://a.test/one#part");
        assert_eq!(browser.take(), ["address https://a.test/one#part"]);
        browser.load("https://a.test/one#next");
        show(browser.page, "https://a.test/one#next");
        show(browser.page, "https://a.test/one#last");
        assert_eq!(browser.take(), ["address https://a.test/one#next", "address https://a.test/one#last"]);
    }

    #[test]
    fn a_message_names_the_origin_only_when_engine_and_page_agree() {
        let browser = Browser::new();
        let text = r#"{"origin": "https://a.test", "fields": {"event": "ready", "count": 3}}"#;
        for (text, source, is_main) in [(text, ONE, true), (text, THREE, true), (r#"{"origin": "null", "fields": {}}"#, ONE, true), (text, ONE, false), ("[1]", ONE, true)] {
            message(browser.page, text, source.into(), is_main);
        }
        let fields = r#"{"event": "ready", "count": 3}"#;
        let expected = [(true, fields, ONE), (true, fields, ""), (true, "{}", ""), (false, fields, ""), (true, "", "")];
        assert_eq!(browser.heard.messages.take(), expected.map(|(is_main, fields, source)| (is_main, fields.to_owned(), source.to_owned())));
    }

    #[test]
    fn frames_and_new_windows_need_an_answer_at_once() {
        let browser = Browser::new();
        let frame = |id, url| allows_frame(browser.page, &Navigation { user: false, ..Browser::navigation(id, url) });
        browser.decides(|url| Some(url.starts_with("https://a.test/")));
        assert!(frame(1, "about:blank") && frame(1, "about:srcdoc"));
        assert!(browser.take().is_empty());
        assert!(frame(2, ONE));
        assert!(!frame(3, THREE));
        open_window(browser.page, TWO, true);
        open_window(browser.page, THREE, false);
        let expected = [format!("decide {ONE} subframe"), format!("decide {THREE} subframe"), format!("decide {TWO} newWindow link"), format!("window {TWO}"), format!("decide {THREE} newWindow")];
        assert_eq!(browser.take(), expected);
        browser.decides(|_| None);
        assert!(!frame(4, ONE));
        assert!(!answer(browser.page, browser.question(0), true));
        browser.take();
        open_window(browser.page, TWO, true);
        assert!(!answer(browser.page, browser.question(1), true));
        assert_eq!(browser.take(), [format!("decide {TWO} newWindow link")]);
    }

    #[test]
    fn dialogs_and_permissions() {
        let browser = Browser::new();
        assert_eq!([0, 1, 2, 3, 4].map(|kind| dialog(browser.page, kind)), [Ok(Kind::Alert), Ok(Kind::Confirm), Err(false), Err(true), Err(false)]);
        assert_eq!([2, 1, 0].map(|kind| asks_permission(browser.page, kind)), [true, true, false]);
    }

    #[test]
    fn scripts_answer_with_values_and_errors() {
        let browser = Browser::new();
        browser.answers("Runtime.evaluate", r#"{"result": {"type": "number", "value": 5}}"#);
        let call = |ticket, isolated| browser.ask(ticket, "call", &format!(r#"{{"function":"return a + b","arguments":{{"b":2,"a":"x\"</script>"}},"isolated":{isolated}}}"#));
        assert_eq!(call(1, false), value("5"));
        let script = r#"(async function(a, b) {\u000areturn a + b\u000a}).apply(undefined, [\"x\\\"</script>\",2])"#;
        assert_eq!(browser.last_call(), format!("Runtime.evaluate {{\"expression\":\"{script}\",\"awaitPromise\":true,\"returnByValue\":true}}"));
        assert_eq!(browser.ask(2, "run", "{\"script\":\"a\"}"), value("5"));
        assert_eq!(browser.last_call(), r#"Runtime.evaluate {"expression":"a","awaitPromise":true,"returnByValue":true}"#);
        for (answer, expected) in [
            (r#"{"result": {}, "exceptionDetails": {"text": "Uncaught", "exception": {"description": "Error: no\n    at <anonymous>:1:1"}}}"#, error("Error: no")),
            (r#"{"exceptionDetails": {"text": "Uncaught", "exception": {"value": 1}}}"#, error("1")),
            (r#"{"exceptionDetails": {"text": "Uncaught", "exception": {"value": "no"}}}"#, error("no")),
            (r#"{"exceptionDetails": {"text": "Uncaught", "exception": {"value": null}}}"#, error("<null>")),
            (r#"{"exceptionDetails": {"text": "Uncaught"}}"#, error("Uncaught")),
            (r#"{"exceptionDetails": {}}"#, error("")),
            (r#"{"result": {"value": null}}"#, Some(Ok(None))),
            (r#"{"result": {"type": "undefined"}}"#, Some(Ok(None))),
            ("no", error("The page didn't answer.")),
        ] {
            browser.answers("Runtime.evaluate", answer);
            assert_eq!(call(3, false), expected, "{answer}");
        }
        assert_eq!(call(4, true), error("The page has no separate world."));
        browser.heard.answers.borrow_mut().clear();
        assert_eq!(call(5, false), error("The page didn't answer."));
    }

    #[test]
    fn an_isolated_call_runs_in_its_own_world() {
        let browser = Browser::new();
        let find = |text: &str| browser.ask(1, "find", &format!("{{\"text\":\"{text}\",\"backwards\":false}}"));
        browser.answers("Page.getFrameTree", r#"{"frameTree": {"frame": {"id": "F"}}}"#);
        assert_eq!(find("text"), value("false"));
        browser.answers("Page.createIsolatedWorld", r#"{"executionContextId": 7}"#);
        browser.answers("Runtime.evaluate", r#"{"result": {"value": true}}"#);
        browser.heard.calls.take();
        assert_eq!(find("text"), value("true"));
        let calls = browser.calls();
        assert_eq!(calls[..2], ["Page.getFrameTree {}", r#"Page.createIsolatedWorld {"frameId":"F","worldName":"telegram"}"#]);
        assert!(calls.len() == 3 && calls[2].contains(r#""contextId":7"#) && calls[2].contains(r#"[false,\"text\"]"#));
        assert_eq!(find(""), value("false"));
        assert_eq!(browser.calls().len(), 3);
    }

    #[test]
    fn the_history_is_read_after_each_change_and_leads_only_to_its_own_items() {
        let browser = Browser::new();
        let go = |item: i64| ask(browser.page, 0, "go", &format!("{{\"item\":{item}}}"));
        browser.answers("Page.getNavigationHistory", r#"{"currentIndex": 1, "entries": [{"id": 4}, {"id": 5}, {"id": 9}]}"#);
        history(browser.page, true);
        history(browser.page, true);
        assert_eq!(browser.take(), ["back true"]);
        assert_eq!(browser.heard.items.take(), [(1, "4 5 9".into()), (1, "4 5 9".into())]);
        go(9);
        assert_eq!(browser.last_call(), r#"Page.navigateToHistoryEntry {"entryId":9}"#);
        browser.answers("Page.getNavigationHistory", r#"{"currentIndex": 0, "entries": [{"id": 4}]}"#);
        history(browser.page, false);
        go(9);
        assert_eq!(browser.last_call(), "Page.getNavigationHistory {}");
        browser.answers("Page.getNavigationHistory", "{}");
        browser.heard.items.take();
        history(browser.page, false);
        assert!(browser.heard.items.borrow().is_empty());
    }

    #[test]
    fn the_store_and_the_scripts_reach_the_engine() {
        let options = r#"{"folder":"C:/a/Web","store":"0f","message":"a\"b","schemes":["site","ton"],"inspectable":true,"transparent":false,
            "scripts":[{"source":"one()","end":false,"main":false},{"source":"two()","end":true,"main":true}]}"#;
        let known = setup(&Parts::read(options).unwrap());
        assert_eq!((known.folder.as_str(), known.profile.as_str(), known.is_private), ("C:\\a\\Web\\pages-site-ton", "0f", false));
        assert_eq!((known.is_inspectable, known.is_transparent, known.schemes), (true, false, vec!["site".into(), "ton".into()]));
        let [bridge, one, two] = known.scripts.as_slice() else { panic!() };
        assert!(bridge.contains(r#"["a\"b"]"#) && bridge.contains("delete window.chrome.webview") && bridge.contains("if (event.destination.sameDocument) return;"));
        assert_eq!(bridge.matches("text({__proto__: null, ").count(), 2);
        assert_eq!(one, "one()");
        assert_eq!(two, "if (window === window.top) {\ndocument.addEventListener(\"DOMContentLoaded\", () => {\ntwo()\n}, {once: true});\n}");
        let store = |name: &str| setup(&Parts::read(&format!("{{\"store\":\"{name}\",\"message\":\"a\"}}")).unwrap());
        assert_eq!((store("private").is_private, store("private").profile), (true, String::new()));
        assert_eq!((store("shared").is_private, store("shared").profile), (false, String::new()));
    }

    #[test]
    fn a_missing_engine_loads_nothing() {
        let mut browser = Browser::with_engine(false);
        browser.load(ONE);
        assert!(browser.take().is_empty());
        browser.settle();
        assert_eq!(browser.take(), ["failed other"]);
        assert_eq!(browser.ask(1, "run", "{\"script\":\"1\"}"), error("The page didn't answer."));
        assert_eq!(browser.ask(2, "call", "{\"function\":\"\",\"arguments\":{},\"isolated\":true}"), error("The page has no separate world."));
        assert_eq!(browser.ask(3, "find", "{\"text\":\"a\"}"), value("false"));
        reload(browser.page);
        stop(browser.page);
        assert!(browser.calls().is_empty() && browser.take().is_empty() && browser.url().is_none());
    }

    #[test]
    fn a_script_address_is_never_loaded() {
        let mut browser = Browser::new();
        browser.load("javascript:alert(1)");
        browser.settle();
        assert_eq!(browser.take(), ["failed other"]);
        assert!(browser.calls().is_empty() && browser.url().is_none());
    }

    #[test]
    fn a_crash_ends_the_load() {
        let mut browser = Browser::new();
        browser.begin(1, ONE);
        browser.end();
        complete(browser.page, 1, Some(9));
        browser.settle();
        assert_eq!(browser.take(), ["failed other"]);
    }

    #[test]
    fn a_crash_tells_whether_a_page_was_shown() {
        let mut browser = Browser::new();
        browser.load(ONE);
        browser.end();
        assert_eq!(browser.take(), [format!("address {ONE}"), "failed other".into()]);
        assert_eq!(browser.url(), None);
        browser.show(1, ONE);
        browser.decides(|_| None);
        assert!(!browser.start(2, TWO));
        browser.take();
        browser.end();
        answer(browser.page, browser.question(0), true);
        assert_eq!(browser.take(), ["failed other"]);
        assert_eq!(browser.calls(), [format!("navigate {ONE}")]);
        browser.decides(|_| Some(true));
        browser.show(3, TWO);
        browser.take();
        browser.end();
        assert_eq!(browser.take(), ["failed other shown"]);
    }

    #[test]
    fn a_closed_page_sends_nothing_and_refuses_everything() {
        let mut browser = Browser::shown();
        browser.decides(|_| None);
        assert!(!browser.start(2, TWO));
        browser.take();
        browser.close();
        assert!(!answer(browser.page, browser.question(0), true));
        assert!(!browser.start(3, ONE));
        assert!(!allows_frame(browser.page, &Browser::navigation(4, "about:blank")));
        assert_eq!([0, 1, 2, 3].map(|kind| dialog(browser.page, kind)), [Err(false), Err(false), Err(false), Err(true)]);
        assert!(!asks_permission(browser.page, 2) && !serves(browser.page));
        browser.load(ONE);
        reload(browser.page);
        stop(browser.page);
        browser.end();
        message(browser.page, "{}", ONE.into(), true);
        assert!(["run", "call", "find", "go"].iter().all(|action| !ask(browser.page, 9, action, "{\"item\":1}")));
        assert!(browser.calls().is_empty() && browser.take().is_empty() && browser.heard.messages.borrow().is_empty());
    }

    #[test]
    fn a_call_that_the_page_never_answers_fails_with_the_page() {
        struct Silent(Rc<Heard>);
        impl Shell for Silent {
            fn act(&self, _: u32, _: Act) {}
            fn tell(&self, page: u32, event: Event) {
                self.0.tell(page, event);
            }
            fn later(&self, time: Duration, then: Box<dyn FnOnce()>) {
                self.0.later(time, then);
            }
        }
        let browser = Browser::new();
        listen(Rc::new(Silent(browser.heard.clone())));
        let calls = |ticket| {
            assert!(ask(browser.page, ticket, "run", "{\"script\":\"1\"}"));
            assert!(ask(browser.page, ticket + 1, "call", "{\"function\":\"\",\"arguments\":{},\"isolated\":true}"));
            assert!(browser.heard.outcomes.borrow().is_empty());
        };
        let failed = |ticket| vec![(ticket, Err("The page didn't answer.".into())), (ticket + 1, Err("The page has no separate world.".into()))];
        calls(1);
        crash(browser.page);
        assert_eq!(browser.heard.outcomes.take(), failed(1));
        calls(3);
        browser.close();
        assert_eq!(browser.heard.outcomes.take(), failed(3));
    }

    #[test]
    fn a_referrer_is_sent_and_a_page_that_refuses_it_is_opened_without_it() {
        let browser = Browser::new();
        load(browser.page, 1, ONE.into(), Some(TWO.into()));
        let asked = format!("Page.navigate {{\"url\":\"{ONE}\",\"referrer\":\"{TWO}\"}}");
        assert_eq!(browser.calls(), [asked.clone(), format!("navigate {ONE}")]);
        browser.answers("Page.navigate", "{}");
        browser.decides(|_| None);
        assert!(!browser.start(1, ONE));
        answer(browser.page, browser.question(0), true);
        assert_eq!(browser.calls()[2..], [asked]);
    }

    #[test]
    fn closing_in_the_middle_of_a_question_is_safe() {
        let mut browser = Browser::new();
        let page = browser.page;
        browser.decides(move |_| {
            drop_calls(close(page));
            Some(true)
        });
        browser.load(ONE);
        assert!(!browser.start(1, ONE));
        assert_eq!(browser.take(), [format!("address {ONE}"), format!("decide {ONE} mainFrame")]);
    }
}
