mod menu;

use super::{activation, bus, stay};
use menu::{Identifiers, LoomTrayEntry, MenuEntry};
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
};
use zbus::{
    blocking::{Connection, MessageIterator, Proxy, fdo::DBusProxy},
    fdo, interface,
    message::{Message, Type},
    zvariant::{ObjectPath, OwnedValue, StructureBuilder, Value},
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/StatusNotifierItem/Menu";
const COUNT_LIMIT: usize = 256;

const APPEARED: u32 = 0;
const LOST: u32 = 1;
const ACTIVATED: u32 = 2;
const SECONDARY: u32 = 3;
const PICKED: u32 = 4;
const CLOSED: u32 = 5;
const LEFT: u32 = 6;

type Event = Arc<dyn Fn(u32, u32, &str) + Send + Sync>;
type Pixmap = (i32, i32, Vec<u8>);
type Properties = HashMap<String, OwnedValue>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Descriptor {
    id: String,
    title: String,
    icon: String,
    tooltip: String,
    menu: Vec<MenuEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    None,
    Register(u64, Descriptor),
    Update(Descriptor),
}

#[derive(Default)]
struct Lifecycle {
    desired: Option<Descriptor>,
    registered: Option<Descriptor>,
    attempt: Option<u64>,
    next_attempt: u64,
    started: bool,
}

impl Lifecycle {
    fn is_registered(&self) -> bool {
        self.registered.is_some()
    }

    fn is_attempt(&self, attempt: u64) -> bool {
        self.attempt == Some(attempt)
    }

    fn begin_register(&mut self) -> Action {
        let Some(item) = self.desired.clone() else {
            return Action::None;
        };
        if self.registered.is_some() {
            return Action::None;
        }
        self.started = true;
        self.next_attempt += 1;
        let id = self.next_attempt;
        self.attempt = Some(id);
        Action::Register(id, item)
    }

    fn publish(&mut self, item: Descriptor) -> Action {
        self.desired = Some(item.clone());
        if let Some(previous) = &self.registered {
            if *previous == item {
                return Action::None;
            }
            self.registered = Some(item.clone());
            return Action::Update(item);
        }
        if !self.started {
            return self.begin_register();
        }
        Action::None
    }

    fn watcher_available(&mut self) -> Action {
        if self.desired.is_none() || self.registered.is_some() {
            return Action::None;
        }
        self.begin_register()
    }

    fn watcher_lost(&mut self) {
        if self.desired.is_some() {
            self.started = true;
        }
        self.attempt = None;
        self.registered = None;
    }

    fn finish_register(&mut self, attempt: u64, descriptor: Descriptor, accepted: bool) -> Action {
        if self.attempt != Some(attempt) {
            return Action::None;
        }
        self.attempt = None;
        if !accepted {
            self.registered = None;
            return Action::None;
        }
        self.registered = Some(descriptor.clone());
        if let Some(latest) = &self.desired
            && *latest != descriptor
        {
            self.registered = Some(latest.clone());
            return Action::Update(latest.clone());
        }
        Action::None
    }

    fn withdraw(&mut self) -> bool {
        if self.desired.is_none() && !self.started && self.attempt.is_none() && self.registered.is_none() {
            return false;
        }
        self.desired = None;
        self.registered = None;
        self.attempt = None;
        self.started = false;
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: i32,
    parent: i32,
    label: Option<String>,
    checked: bool,
    enabled: bool,
}

impl Row {
    fn number(&self) -> i32 {
        self.id << 1 | i32::from(self.checked)
    }
}

fn published_id(number: i32) -> i32 {
    number >> 1
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Content {
    id: String,
    title: String,
    icon: String,
    tooltip: String,
    rows: Vec<Row>,
}

struct Tray {
    connection_id: u32,
    connection: Connection,
    event: Event,
    name: Option<String>,
    place: Place,
    lifecycle: Lifecycle,
    names: u32,
    revision: u32,
    identifiers: Identifiers,
    shown: Content,
}

enum Work {
    Register(u32, u64, Descriptor),
    Update(u32, Descriptor),
    Withdraw(u32),
    #[cfg(test)]
    Gate(mpsc::Sender<()>, mpsc::Receiver<()>),
    #[cfg(test)]
    Sync(mpsc::Sender<()>),
}

static TRAY: Mutex<Option<Tray>> = Mutex::new(None);
static CONNECTIONS: AtomicU32 = AtomicU32::new(0);
static WORKER: OnceLock<mpsc::Sender<Work>> = OnceLock::new();

fn lock() -> MutexGuard<'static, Option<Tray>> {
    TRAY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tray<T>(f: impl FnOnce(&mut Tray) -> T) -> Option<T> {
    lock().as_mut().map(f)
}

fn tray_for<T>(connection: u32, f: impl FnOnce(&mut Tray) -> T) -> Option<T> {
    lock().as_mut().filter(|t| t.connection_id == connection).map(f)
}

fn send(kind: u32) {
    if let Some((connection, event)) = tray(|t| t.lifecycle.is_registered().then(|| (t.connection_id, t.event.clone()))).flatten() {
        event(connection, kind, "");
    }
}

fn dispatch_pick(event: &Event, connection: u32, id: i32) {
    let name = tray(|t| {
        if t.connection_id == connection && Arc::ptr_eq(event, &t.event) && t.lifecycle.is_registered() {
            t.identifiers.name(id)
        } else {
            None
        }
    });
    if let Some(name) = name.flatten() {
        event(connection, PICKED, &name);
    }
}

fn owned(value: impl Into<Value<'static>>) -> Option<OwnedValue> {
    value.into().try_into().ok()
}

fn replace_str(dst: &mut String, src: &str) -> bool {
    if dst == src {
        return false;
    }
    dst.clear();
    dst.push_str(src);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Item(i32),
    Ignored,
    Missing,
}

impl Content {
    fn ancestors_enabled(&self, mut parent: i32) -> bool {
        let mut steps = 0;
        while parent != 0 && steps < self.rows.len() {
            let Some(row) = self.rows.iter().find(|row| row.id == parent) else {
                return false;
            };
            if row.label.is_none() || !row.enabled {
                return false;
            }
            parent = row.parent;
            steps += 1;
        }
        parent == 0
    }

    fn pick(&self, id: i32) -> Pick {
        if id == 0 {
            return Pick::Ignored;
        }
        let Some(row) = self.rows.iter().find(|row| row.number() == id) else {
            return Pick::Missing;
        };
        if row.label.is_some() && row.enabled && self.ancestors_enabled(row.parent) {
            Pick::Item(published_id(id))
        } else {
            Pick::Ignored
        }
    }

    fn children(&self, parent: i32) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(move |row| row.parent == published_id(parent))
    }

    fn properties(&self, id: i32) -> Option<Properties> {
        let mut properties = Properties::with_capacity(6);
        let mut insert = |name: &str, value: Option<OwnedValue>| {
            if let Some(value) = value {
                properties.insert(name.to_owned(), value);
            }
        };
        if id != 0 {
            let row = self.rows.iter().find(|row| row.number() == id)?;
            match &row.label {
                None => insert("type", owned("separator")),
                Some(label) => {
                    insert("label", owned(label.clone()));
                    insert("enabled", owned(row.enabled));
                }
            }
            if row.checked {
                insert("toggle-type", owned("checkmark"));
                insert("toggle-state", owned(1i32));
            }
        }
        if id == 0 || self.children(id).next().is_some() {
            insert("children-display", owned("submenu"));
        }
        Some(properties)
    }

    fn layout(&self, parent: i32, depth: i32) -> Option<(i32, Properties, Vec<OwnedValue>)> {
        self.layout_visited(parent, depth, &mut Vec::new())
    }

    fn layout_visited(&self, parent: i32, depth: i32, visited: &mut Vec<i32>) -> Option<(i32, Properties, Vec<OwnedValue>)> {
        let own = self.properties(parent)?;
        if depth == 0 {
            return Some((parent, own, Vec::new()));
        }
        visited.push(published_id(parent));
        let children: Vec<OwnedValue> = self
            .children(parent)
            .filter_map(|row| {
                if visited.contains(&published_id(row.number())) {
                    return None;
                }
                let (id, properties, children) = self.layout_visited(row.number(), depth.saturating_sub(1).max(-1), visited)?;
                let children: Vec<Value<'_>> = children.into_iter().map(Value::from).collect();
                Value::from(StructureBuilder::new().add_field(id).add_field(properties).add_field(children).build().ok()?).try_into().ok()
            })
            .collect();
        visited.pop();
        Some((parent, own, children))
    }
}

fn shown<T>(f: impl FnOnce(&Content) -> T) -> Option<T> {
    tray(|t| f(&t.shown))
}

fn missing(id: i32) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("no menu item {id}"))
}

struct Item;

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "Communications"
    }

    #[zbus(property)]
    fn id(&self) -> String {
        shown(|c| c.id.clone()).unwrap_or_default()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        shown(|c| c.title.clone()).unwrap_or_default()
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        shown(|c| c.icon.clone()).unwrap_or_default()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        let (title, text) = shown(|c| (c.title.clone(), c.tooltip.clone())).unwrap_or_default();
        (String::new(), Vec::new(), title, text)
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(MENU_PATH)
    }

    fn activate(&self, _x: i32, _y: i32) {
        send(ACTIVATED);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {
        send(SECONDARY);
    }

    fn provide_xdg_activation_token(&self, token: &str) {
        activation::clicked(token);
    }

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}
}

struct Menu;

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(out_args("revision", "layout"))]
    fn get_layout(&self, parent_id: i32, recursion_depth: i32, _property_names: Vec<String>) -> fdo::Result<(u32, (i32, Properties, Vec<OwnedValue>))> {
        tray(|t| Some((t.revision, t.shown.layout(parent_id, recursion_depth)?))).flatten().ok_or_else(|| missing(parent_id))
    }

    fn get_group_properties(&self, ids: Vec<i32>, _property_names: Vec<String>) -> Vec<(i32, Properties)> {
        shown(|c| {
            let ids = if ids.is_empty() { std::iter::once(0).chain(c.rows.iter().map(Row::number)).collect() } else { ids };
            ids.into_iter().take(COUNT_LIMIT + 1).filter_map(|id| Some((id, c.properties(id)?))).collect()
        })
        .unwrap_or_default()
    }

    fn get_property(&self, id: i32, name: &str) -> fdo::Result<OwnedValue> {
        shown(|c| c.properties(id)?.remove(name)).flatten().ok_or_else(|| missing(id))
    }

    fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) {
        if event_id == "clicked"
            && let Some((connection, event, Pick::Item(picked))) =
                tray(|t| t.lifecycle.is_registered().then(|| (t.connection_id, t.event.clone(), t.shown.pick(id)))).flatten()
        {
            dispatch_pick(&event, connection, picked);
        }
    }

    #[zbus(out_args("id_errors"))]
    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        let Some((connection, event, picked, errors)) = tray(|t| {
            if !t.lifecycle.is_registered() {
                return None;
            }
            let mut picked = Vec::new();
            let mut errors = Vec::new();
            for (id, name, _, _) in events.into_iter().take(COUNT_LIMIT) {
                if name == "clicked" {
                    match t.shown.pick(id) {
                        Pick::Item(item) => picked.push(item),
                        Pick::Ignored => {}
                        Pick::Missing => errors.push(id),
                    }
                }
            }
            Some((t.connection_id, t.event.clone(), picked, errors))
        })
        .flatten() else {
            return Vec::new();
        };
        for id in picked {
            dispatch_pick(&event, connection, id);
        }
        errors
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    #[zbus(out_args("updates_needed", "id_errors"))]
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        Default::default()
    }
}

fn has_tray(connection: &Connection) -> bool {
    let registered = bus::property(connection, WATCHER, WATCHER_PATH, WATCHER, "IsStatusNotifierHostRegistered");
    registered.ok().and_then(|value| bool::try_from(value).ok()).unwrap_or(false)
}

fn changes(message: &Message, watcher_owner: &mut String) -> &'static [u32] {
    let header = message.header();
    if message.message_type() != Type::Signal {
        return &[];
    }
    let sender = header.sender().map(|name| name.as_str());
    let path = header.path().map(|p| p.as_str());
    match (header.interface().map(|name| name.as_str()), header.member().map(|name| name.as_str())) {
        (Some(WATCHER), Some("StatusNotifierHostRegistered"))
            if !watcher_owner.is_empty() && sender == Some(watcher_owner.as_str()) && path == Some(WATCHER_PATH) =>
        {
            &[APPEARED]
        }
        (Some(WATCHER), Some("StatusNotifierHostUnregistered"))
            if !watcher_owner.is_empty() && sender == Some(watcher_owner.as_str()) && path == Some(WATCHER_PATH) =>
        {
            &[LEFT]
        }
        (Some(bus::BUS), Some("NameOwnerChanged")) if bus::replace_owner(message, WATCHER, watcher_owner).is_some() => {
            if watcher_owner.is_empty() { &[LOST] } else { &[LOST, APPEARED] }
        }
        _ => &[],
    }
}

#[derive(Default)]
struct Place {
    registered: bool,
    panel: bool,
    turn: u64,
}

impl Place {
    fn shown(&self) -> bool {
        self.registered && self.panel
    }

    fn hears(&mut self, change: u32, has_tray: bool) -> bool {
        self.panel = has_tray;
        self.registered &= change != LOST;
        self.turn += u64::from(!has_tray);
        change == LOST || change == APPEARED && has_tray
    }

    fn registers(&mut self, turn: u64) {
        if self.turn == turn {
            (self.registered, self.panel) = (true, true);
        }
    }

    fn leaves(&mut self) {
        self.registered = false;
        self.turn += 1;
    }
}

fn start<T>(
    slot: &Mutex<Option<T>>,
    entry: T,
    spawn: impl FnOnce(Box<dyn FnOnce() + Send + 'static>) -> io::Result<()>,
    listen: impl FnOnce() + Send + 'static,
) -> io::Result<()> {
    let (ready, gate) = mpsc::sync_channel(1);
    spawn(Box::new(move || {
        if gate.recv().is_ok() {
            listen();
        }
    }))?;
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(entry);
    let _ = ready.send(());
    Ok(())
}

fn connect(connection: Connection, event: impl Fn(u32, u32, &str) + Send + Sync + 'static) -> zbus::Result<u32> {
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    let rules = [
        format!("type='signal',sender='{WATCHER}',path='{WATCHER_PATH}',interface='{WATCHER}',member='StatusNotifierHostRegistered'"),
        format!("type='signal',sender='{WATCHER}',path='{WATCHER_PATH}',interface='{WATCHER}',member='StatusNotifierHostUnregistered'"),
        bus::owner_rule(WATCHER),
    ];
    for rule in &rules {
        bus.add_match_rule(rule.as_str().try_into()?)?;
    }
    let mut watcher_owner = bus.get_name_owner(WATCHER.try_into()?).map(|name| name.to_string()).unwrap_or_default();
    let event: Event = Arc::new(event);
    let connection_id = CONNECTIONS.fetch_add(1, Ordering::Relaxed) + 1;
    let entry = Tray {
        connection_id,
        connection: connection.clone(),
        event: event.clone(),
        name: None,
        place: Place::default(),
        lifecycle: Lifecycle::default(),
        names: 0,
        revision: 0,
        identifiers: Identifiers::default(),
        shown: Content::default(),
    };
    let spawn = |task: Box<dyn FnOnce() + Send + 'static>| {
        thread::Builder::new().name("loom-tray".into()).spawn(task).map(|_| ())
    };
    start(&TRAY, entry, spawn, move || {
        for message in messages {
            let Ok(message) = message else { break };
            for change in changes(&message, &mut watcher_owner) {
                let has_tray = *change != LOST && has_tray(&connection);
                let action = tray_for(connection_id, |t| {
                    let tells = t.place.hears(*change, has_tray);
                    stay::icon_shown(t.place.shown());
                    if !tells {
                        return Action::None;
                    }
                    match *change {
                        LOST => {
                            t.lifecycle.watcher_lost();
                            Action::None
                        }
                        APPEARED => t.lifecycle.watcher_available(),
                        _ => Action::None,
                    }
                });
                if let Some(Action::Register(attempt, descriptor)) = action {
                    let _ = worker().send(Work::Register(connection_id, attempt, descriptor));
                }
            }
        }
        let mut tray = lock();
        if tray.as_ref().is_some_and(|t| t.connection_id == connection_id) {
            tray.take();
            stay::icon_shown(false);
        }
        drop(tray);
        event(connection_id, CLOSED, "");
    })?;
    Ok(connection_id)
}

fn export(connection: &Connection, name: &str) -> zbus::Result<()> {
    connection.object_server().at(ITEM_PATH, Item)?;
    connection.object_server().at(MENU_PATH, Menu)?;
    connection.request_name(name)
}

fn apply_descriptor(connection_id: u32, descriptor: &Descriptor, emit: bool) -> bool {
    let Some(state) = tray_for(connection_id, |t| {
        let rows = t.identifiers.apply(&descriptor.menu)?;
        replace_str(&mut t.shown.id, &descriptor.id);
        replace_str(&mut t.shown.title, &descriptor.title);
        let icon_changed = replace_str(&mut t.shown.icon, &descriptor.icon);
        let tooltip_changed = replace_str(&mut t.shown.tooltip, &descriptor.tooltip);
        let rows_changed = t.shown.rows != rows;
        t.shown.rows = rows;
        t.revision = t.revision.wrapping_add(1);
        Some((emit && t.name.is_some()).then(|| (t.connection.clone(), icon_changed, tooltip_changed, rows_changed, t.revision)))
    }) else {
        return false;
    };
    let Some(Some((connection, icon_changed, tooltip_changed, rows_changed, revision))) = state else {
        return true;
    };
    let changed = [("NewIcon", icon_changed), ("NewToolTip", tooltip_changed)];
    let sent = changed
        .into_iter()
        .filter(|(_, changed)| *changed)
        .try_for_each(|(signal, _)| connection.emit_signal(None::<&str>, ITEM_PATH, ITEM, signal, &()))
        .and_then(|()| if !rows_changed { Ok(()) } else { connection.emit_signal(None::<&str>, MENU_PATH, MENU, "LayoutUpdated", &(revision, 0i32)) });
    if let Err(e) = sent {
        eprintln!("Loom tray: {e}");
    }
    true
}

fn register_connection(connection_id: u32) -> zbus::Result<bool> {
    let Some((connection, name, fresh, turn)) = tray_for(connection_id, |t| {
        let fresh = t.name.is_none();
        if fresh {
            t.names += 1;
        }
        let name = t.name.get_or_insert_with(|| format!("{ITEM}-{}-{}", std::process::id(), t.names)).clone();
        (t.connection.clone(), name, fresh, t.place.turn)
    }) else {
        return Ok(false);
    };
    if fresh && let Err(error) = export(&connection, &name) {
        let clear = tray_for(connection_id, |t| {
            if t.name.as_deref() == Some(name.as_str()) {
                t.name = None;
            }
            t.name.is_none()
        })
        .unwrap_or(false);
        if clear {
            let server = connection.object_server();
            let _ = server.remove::<Menu, _>(MENU_PATH);
            let _ = server.remove::<Item, _>(ITEM_PATH);
        }
        return Err(error);
    }
    if !has_tray(&connection) {
        return Ok(false);
    }
    Proxy::new(&connection, WATCHER, WATCHER_PATH, WATCHER)?.call_method("RegisterStatusNotifierItem", &(name,))?;
    tray_for(connection_id, |t| {
        t.place.registers(turn);
        stay::icon_shown(t.place.shown());
    });
    Ok(true)
}

fn withdraw_now(connection_id: u32) {
    let Some((connection, name)) = tray_for(connection_id, |t| {
        t.shown = Content::default();
        t.place.leaves();
        stay::icon_shown(t.place.shown());
        t.name.take().map(|name| (t.connection.clone(), name))
    })
    .flatten() else {
        return;
    };
    let server = connection.object_server();
    let removed = connection.release_name(name).and(server.remove::<Menu, _>(MENU_PATH)).and(server.remove::<Item, _>(ITEM_PATH));
    if let Err(e) = removed {
        eprintln!("Loom tray: {e}");
    }
}

fn worker() -> &'static mpsc::Sender<Work> {
    WORKER.get_or_init(|| {
        let (send, recv) = mpsc::channel::<Work>();
        let _ = thread::Builder::new().name("loom-tray-calls".into()).spawn(move || {
            for work in recv {
                match work {
                    Work::Register(connection, attempt, descriptor) => {
                        if tray_for(connection, |t| t.lifecycle.is_attempt(attempt)) != Some(true) {
                            continue;
                        }
                        let active = apply_descriptor(connection, &descriptor, false);
                        let accepted = active
                            && register_connection(connection).unwrap_or_else(|e| {
                                eprintln!("Loom tray: {e}");
                                false
                            });
                        let follow = tray_for(connection, |t| t.lifecycle.finish_register(attempt, descriptor, accepted));
                        if let Some(Action::Update(latest)) = follow {
                            apply_descriptor(connection, &latest, true);
                        }
                    }
                    Work::Update(connection, descriptor) => {
                        if tray_for(connection, |t| t.lifecycle.is_registered()) == Some(true) {
                            apply_descriptor(connection, &descriptor, true);
                        }
                    }
                    Work::Withdraw(connection) => withdraw_now(connection),
                    #[cfg(test)]
                    Work::Gate(entered, release) => {
                        let _ = entered.send(());
                        let _ = release.recv();
                    }
                    #[cfg(test)]
                    Work::Sync(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        send
    })
}

#[ffi_export]
pub fn loom_tray_connect(event: extern "C" fn(u32, u32, c_slice::Raw<u8>)) -> u32 {
    if let Some(current) = lock().as_ref().map(|t| t.connection_id) {
        return current;
    }
    let notify = move |connection, kind, name: &str| event(connection, kind, c_slice::Ref::from(name.as_bytes()).into());
    bus::session().and_then(|connection| connect(connection, notify)).unwrap_or(0)
}

#[ffi_export]
pub fn loom_tray_publish(
    connection: u32,
    id: char_p::Ref<'_>,
    title: char_p::Ref<'_>,
    icon: char_p::Ref<'_>,
    tooltip: char_p::Ref<'_>,
    entries: c_slice::Ref<'_, LoomTrayEntry>,
    text: c_slice::Ref<'_, u8>,
) -> bool {
    if connection == 0 {
        return false;
    }
    let Some(menu) = menu::parse(entries.as_slice(), text.as_slice()) else {
        return false;
    };
    let descriptor = Descriptor {
        id: id.to_str().to_owned(),
        title: title.to_str().to_owned(),
        icon: icon.to_str().to_owned(),
        tooltip: tooltip.to_str().to_owned(),
        menu,
    };
    let Some(action) = tray_for(connection, |t| t.lifecycle.publish(descriptor)) else {
        return false;
    };
    match action {
        Action::None => true,
        Action::Register(attempt, descriptor) => worker().send(Work::Register(connection, attempt, descriptor)).is_ok(),
        Action::Update(descriptor) => worker().send(Work::Update(connection, descriptor)).is_ok(),
    }
}

#[ffi_export]
pub fn loom_tray_withdraw(connection: u32) {
    if connection == 0 {
        return;
    }
    let withdrew = tray_for(connection, |t| {
        let withdrew = t.lifecycle.withdraw();
        if withdrew {
            t.place.leaves();
            stay::icon_shown(t.place.shown());
        }
        withdrew
    });
    if withdrew == Some(true) {
        let _ = worker().send(Work::Withdraw(connection));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bus::testing::{self, Running};
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };
    use zbus::blocking::connection::Builder;

    const WATCHER_BUS: &str = "LOOM_TEST_WATCHER_BUS";
    const NO_CHANGES: &[u32] = &[];
    static ONE_TRAY: Mutex<()> = Mutex::new(());

    struct Watcher(Arc<AtomicBool>);

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        fn register_status_notifier_item(&self, _name: String) {}

        #[zbus(property)]
        async fn is_status_notifier_host_registered(&self) -> bool {
            if !self.0.load(Ordering::SeqCst) {
                std::future::pending::<()>().await
            }
            true
        }
    }

    fn watcher(address: &str, answers: Arc<AtomicBool>) -> Connection {
        Builder::address(address).unwrap().serve_at(WATCHER_PATH, Watcher(answers)).unwrap().name(WATCHER).unwrap().build().unwrap()
    }

    struct Connected<'a> {
        connection: u32,
        daemon: Option<Running>,
        _one: MutexGuard<'a, ()>,
    }

    impl Drop for Connected<'_> {
        fn drop(&mut self) {
            self.daemon.take();
            let end = Instant::now() + bus::PATIENCE;
            while lock().is_some() && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            drain_worker();
        }
    }

    fn drain_worker() {
        let (tx, rx) = mpsc::channel();
        worker().send(Work::Sync(tx)).unwrap();
        rx.recv_timeout(bus::PATIENCE * 2).unwrap();
    }

    fn connected(daemon: Running, address: &str) -> Connected<'static> {
        connected_with(daemon, address, |_, _, _| {})
    }

    fn connected_with(daemon: Running, address: &str, event: impl Fn(u32, u32, &str) + Send + Sync + 'static) -> Connected<'static> {
        let one = ONE_TRAY.lock().unwrap_or_else(PoisonError::into_inner);
        let connection = connect(testing::client(address), event).unwrap();
        Connected { connection, daemon: Some(daemon), _one: one }
    }

    fn registers(connection: u32) -> bool {
        let (send, answer) = mpsc::channel();
        thread::spawn(move || send.send(register_connection(connection).unwrap_or(false)));
        answer.recv_timeout(bus::PATIENCE * 2).expect("the tray still waits for the watcher")
    }

    #[test]
    #[ignore = "the watcher process of a_frozen_watcher_does_not_hold_the_tray"]
    fn serve_a_watcher() {
        let Ok(address) = std::env::var(WATCHER_BUS) else { return };
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        println!("watching");
        thread::sleep(bus::PATIENCE * 10);
    }

    #[test]
    fn a_frozen_watcher_does_not_hold_the_tray() {
        let (daemon, address) = testing::daemon();
        let serve = format!("{}::serve_a_watcher", module_path!().split_once("::").unwrap().1);
        let mut process = Command::new(std::env::current_exe().unwrap());
        process.args([serve.as_str(), "--exact", "--ignored", "--nocapture"]).env(WATCHER_BUS, &address).stdout(Stdio::piped());
        let mut process = Running(process.spawn().unwrap());
        let mut lines = BufReader::new(process.0.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().ends_with("watching")));
        let tray = connected(daemon, &address);
        process.signal("-STOP");
        assert!(!registers(tray.connection));
        process.signal("-CONT");
        assert!(registers(tray.connection));
    }

    #[test]
    fn a_property_that_never_answers_does_not_hold_the_tray() {
        let (daemon, address) = testing::daemon();
        let answers = Arc::new(AtomicBool::new(false));
        let _watcher = watcher(&address, answers.clone());
        let tray = connected(daemon, &address);
        assert!(!registers(tray.connection));
        answers.store(true, Ordering::SeqCst);
        assert!(registers(tray.connection));
    }

    fn row(id: i32, parent: i32, label: Option<&str>, checked: bool) -> Row {
        Row { id, parent, label: label.map(str::to_owned), checked, enabled: true }
    }

    fn content() -> Content {
        let rows = vec![row(7, 0, Some("Mute"), true), row(8, 0, None, false), row(9, 0, Some("Accounts"), false), row(12, 9, Some("First"), false)];
        Content { rows, ..Content::default() }
    }

    fn names(id: i32) -> Option<Vec<String>> {
        let mut names: Vec<_> = content().properties(id)?.into_keys().collect();
        names.sort();
        Some(names)
    }

    #[test]
    fn rows_are_found_by_their_numbers() {
        assert_eq!(names(0).unwrap(), ["children-display"]);
        assert_eq!(names(15).unwrap(), ["enabled", "label", "toggle-state", "toggle-type"]);
        assert_eq!(names(16).unwrap(), ["type"]);
        assert_eq!(names(18).unwrap(), ["children-display", "enabled", "label"]);
        assert_eq!(names(24).unwrap(), ["enabled", "label"]);
        for id in [1, 7, 14, -1, i32::MIN, i32::MAX] {
            assert_eq!(names(id), None);
        }
    }

    #[test]
    fn a_row_gets_a_new_number_when_its_check_mark_changes() {
        let numbers = |checked: bool| {
            let content = Content { rows: vec![row(7, 0, Some("Mute"), checked), row(8, 7, Some("1 hour"), false), row(9, 0, Some("Quit"), false)], ..Content::default() };
            let (_, _, children) = content.layout(0, -1).unwrap();
            children.into_iter().map(|child| <(i32, Properties, Vec<OwnedValue>)>::try_from(child).unwrap()).map(|(id, _, children)| (id, children.len())).collect::<Vec<_>>()
        };
        let (off, on) = (numbers(false), numbers(true));
        assert_ne!(off[0].0, on[0].0);
        assert_eq!((off[0].1, on[0].1, off[1]), (1, 1, on[1]));
        assert_eq!([off[0].0, on[0].0, off[1].0].map(published_id), [7, 7, 9]);
    }

    #[test]
    fn the_layout_stops_at_the_requested_depth() {
        fn nested(parent: i32, depth: i32) -> Option<Vec<usize>> {
            let (_, _, children) = content().layout(parent, depth)?;
            let count = |child: OwnedValue| Some(<(i32, Properties, Vec<OwnedValue>)>::try_from(child).ok()?.2.len());
            Some(children.into_iter().filter_map(count).collect())
        }
        assert_eq!(nested(0, -1).unwrap(), [0, 0, 1]);
        assert_eq!(nested(0, 2).unwrap(), [0, 0, 1]);
        assert_eq!(nested(0, 1).unwrap(), [0, 0, 0]);
        assert!(nested(0, 0).unwrap().is_empty());
        assert_eq!(nested(18, -1).unwrap(), [0]);
        assert_eq!(nested(1, -1), None);
    }

    #[derive(Debug, PartialEq)]
    struct Node(i32, Vec<Node>);

    fn tree(value: OwnedValue) -> Node {
        let (id, _, children) = <(i32, Properties, Vec<OwnedValue>)>::try_from(value).unwrap();
        Node(id, children.into_iter().map(tree).collect())
    }

    fn layout_tree(content: &Content, parent: i32, depth: i32) -> Option<Node> {
        let (id, _, children) = content.layout(parent, depth)?;
        Some(Node(id, children.into_iter().map(tree).collect()))
    }

    #[test]
    fn the_layout_terminates_on_a_self_loop() {
        let content = Content { rows: vec![row(1, 0, Some("Self"), false), row(1, 1, Some("Self"), false)], ..Content::default() };
        assert_eq!(layout_tree(&content, 0, -1), Some(Node(0, vec![Node(2, vec![])])));
        let toggled = Content { rows: vec![row(1, 0, Some("Self"), false), row(1, 1, Some("Self"), true)], ..Content::default() };
        assert_eq!(layout_tree(&toggled, 0, -1), Some(Node(0, vec![Node(2, vec![])])));
    }

    #[test]
    fn the_layout_terminates_on_a_two_node_cycle() {
        let content = Content {
            rows: vec![row(1, 0, Some("One"), false), row(2, 1, Some("Two"), false), row(1, 2, Some("One"), false)],
            ..Content::default()
        };
        assert_eq!(layout_tree(&content, 0, -1), Some(Node(0, vec![Node(2, vec![Node(4, vec![])])])));
    }

    #[test]
    fn the_layout_terminates_on_a_cycle_back_to_root() {
        let content = Content { rows: vec![row(0, 0, Some("Root"), false)], ..Content::default() };
        assert_eq!(layout_tree(&content, 0, -1), Some(Node(0, vec![])));
    }

    #[test]
    fn the_layout_keeps_siblings_with_the_same_published_id() {
        let content = Content { rows: vec![row(1, 0, Some("Off"), false), row(1, 0, Some("On"), true)], ..Content::default() };
        assert_eq!(layout_tree(&content, 0, -1), Some(Node(0, vec![Node(2, vec![]), Node(3, vec![])])));
    }

    #[test]
    fn an_icon_counts_while_it_is_registered_and_a_panel_shows_it() {
        let mut place = Place::default();
        place.registers(0);
        for (change, has_tray, shown, tells) in [
            (LEFT, true, true, false),
            (LEFT, false, false, false),
            (APPEARED, true, true, true),
            (APPEARED, false, false, false),
            (LOST, false, false, true),
            (APPEARED, true, false, true),
        ] {
            assert_eq!((place.hears(change, has_tray), place.shown()), (tells, shown), "{change} {has_tray}");
        }
    }

    #[test]
    fn an_answer_from_before_the_panel_left_does_not_count() {
        for leave in [|place: &mut Place| _ = place.hears(LOST, false), |place: &mut Place| _ = place.hears(LEFT, false), Place::leaves] {
            let mut place = Place::default();
            let turn = place.turn;
            leave(&mut place);
            place.registers(turn);
            assert!(!place.shown());
            place.registers(place.turn);
            assert!(place.shown());
        }
    }

    #[test]
    fn replace_str_reuses_buffer_and_reports_changes() {
        let mut value = String::with_capacity(32);
        value.push_str("alpha");
        let ptr = value.as_ptr();
        assert!(!replace_str(&mut value, "alpha"));
        assert_eq!(value.as_ptr(), ptr);
        assert!(replace_str(&mut value, "beta"));
        assert_eq!(value, "beta");
        assert_eq!(value.as_ptr(), ptr);
    }

    #[test]
    fn start_leaves_slot_empty_and_emits_nothing_when_spawn_fails() {
        let slot = Mutex::new(None);
        let emitted = Arc::new(AtomicBool::new(false));
        let emitted_in = emitted.clone();
        let result = start(
            &slot,
            (),
            |_| Err(io::Error::new(io::ErrorKind::WouldBlock, "spawn failed")),
            move || {
                emitted_in.store(true, Ordering::SeqCst);
            },
        );
        assert!(result.is_err());
        assert!(slot.lock().unwrap().is_none());
        assert!(!emitted.load(Ordering::SeqCst));
    }

    #[test]
    fn start_installs_slot_before_reader_emits_any_event() {
        static SLOT: Mutex<Option<()>> = Mutex::new(None);
        *SLOT.lock().unwrap() = None;
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let result = start(
            &SLOT,
            (),
            |task| {
                thread::spawn(move || {
                    started_tx.send(()).unwrap();
                    task();
                });
                started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                thread::sleep(Duration::from_millis(20));
                Ok(())
            },
            move || {
                let installed = SLOT.lock().unwrap().is_some();
                done_tx.send((installed, CLOSED, 0)).unwrap();
            },
        );
        assert!(result.is_ok());
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(5)), Ok((true, CLOSED, 0)));
        assert!(SLOT.lock().unwrap().is_some());
    }

    fn host_signal(member: &str, path: &str, sender: Option<&str>) -> Message {
        let builder = Message::signal(path, WATCHER, member).unwrap();
        let builder = match sender {
            Some(sender) => builder.sender(sender).unwrap(),
            None => builder,
        };
        builder.build(&()).unwrap()
    }

    fn owner_changed(path: &str, sender: Option<&str>, name: &str, old: &str, new: &str) -> Message {
        let builder = Message::signal(path, "org.freedesktop.DBus", "NameOwnerChanged").unwrap();
        let builder = match sender {
            Some(sender) => builder.sender(sender).unwrap(),
            None => builder,
        };
        builder.build(&(name, old, new)).unwrap()
    }

    #[test]
    fn host_signals_require_matching_watcher_owner_and_path() {
        for (member, expected) in [("StatusNotifierHostRegistered", &[APPEARED][..]), ("StatusNotifierHostUnregistered", &[LEFT][..])] {
            let mut empty = String::new();
            assert_eq!(changes(&host_signal(member, WATCHER_PATH, Some(":1.5")), &mut empty), NO_CHANGES);
            assert_eq!(empty, "");

            let mut owner = ":1.5".to_owned();
            assert_eq!(changes(&host_signal(member, WATCHER_PATH, Some(":1.9")), &mut owner), NO_CHANGES);
            assert_eq!(changes(&host_signal(member, WATCHER_PATH, None), &mut owner), NO_CHANGES);
            assert_eq!(changes(&host_signal(member, "/other", Some(":1.5")), &mut owner), NO_CHANGES);
            assert_eq!(changes(&host_signal(member, WATCHER_PATH, Some(":1.5")), &mut owner), expected);
            assert_eq!(owner, ":1.5");
        }
    }

    #[test]
    fn spoofed_and_wrong_service_owner_changes_are_ignored() {
        let mut owner = ":1.5".to_owned();
        assert_eq!(changes(&owner_changed("/other", Some("org.freedesktop.DBus"), WATCHER, ":1.5", ""), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some(":1.9"), WATCHER, ":1.5", ""), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", None, WATCHER, ":1.5", ""), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "org.other.Watcher", ":1.5", ""), &mut owner), NO_CHANGES);
        assert_eq!(owner, ":1.5");
    }

    #[test]
    fn stale_and_duplicate_owner_changes_are_ignored() {
        let mut owner = ":1.5".to_owned();
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.4", ""), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.4", ":1.6"), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.4", ":1.5"), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, "", ":1.6"), &mut owner), NO_CHANGES);
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.5", ":1.5"), &mut owner), NO_CHANGES);
        assert_eq!(owner, ":1.5");

        let mut empty = String::new();
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, "", ""), &mut empty), NO_CHANGES);
        assert_eq!(empty, "");
    }

    #[test]
    fn genuine_owner_changes_update_watcher_owner() {
        let mut owner = String::new();
        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, "", ":1.5"), &mut owner), &[LOST, APPEARED]);
        assert_eq!(owner, ":1.5");
        assert_eq!(changes(&host_signal("StatusNotifierHostRegistered", WATCHER_PATH, Some(":1.5")), &mut owner), &[APPEARED]);

        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.5", ":1.6"), &mut owner), &[LOST, APPEARED]);
        assert_eq!(owner, ":1.6");
        assert_eq!(changes(&host_signal("StatusNotifierHostRegistered", WATCHER_PATH, Some(":1.5")), &mut owner), NO_CHANGES);
        assert_eq!(changes(&host_signal("StatusNotifierHostUnregistered", WATCHER_PATH, Some(":1.6")), &mut owner), &[LEFT]);

        assert_eq!(changes(&owner_changed("/org/freedesktop/DBus", Some("org.freedesktop.DBus"), WATCHER, ":1.6", ""), &mut owner), &[LOST]);
        assert_eq!(owner, "");
        assert_eq!(changes(&host_signal("StatusNotifierHostRegistered", WATCHER_PATH, Some(":1.6")), &mut owner), NO_CHANGES);
    }

    fn publish_menu(connection: u32, entries: &[LoomTrayEntry], text: &[u8]) {
        assert!(loom_tray_publish(connection, c"tray".into(), c"Tray".into(), c"".into(), c"".into(), entries.into(), text.into()));
        drain_worker();
    }

    #[test]
    fn menu_events_only_pick_enabled_command_rows() {
        let (daemon, address) = testing::daemon();
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |_, kind, name| {
            let _ = send.send((kind, name.to_owned()));
        });
        let take_events = || events.try_iter().collect::<Vec<_>>();
        let (entries, text) = menu::batch(&[("old", None, 0); 6]);
        publish_menu(connected.connection, &entries, &text);
        publish_menu(connected.connection, &[], &[]);
        let items = [
            ("disabled", Some("Disabled"), 0),
            ("", None, 0),
            ("mute", Some("Mute"), 0),
            ("toggle", Some("Off"), 0),
            ("toggle", Some("On"), 0),
        ];
        let (mut entries, text) = menu::batch(&items);
        entries[0].enabled = false;
        entries[2].checked = true;
        entries[3].enabled = false;
        entries[4].checked = true;
        publish_menu(connected.connection, &entries, &text);
        let numbers = tray(|t| t.shown.rows.iter().map(Row::number).collect::<Vec<_>>()).unwrap();
        assert_eq!(numbers, [14, 16, 19, 20, 21]);
        let menu = Menu;
        for id in [14, 16, 0, 18, 99, 9, 20] {
            menu.event(id, "clicked", Value::U32(0), 0);
        }
        menu.event(19, "hovered", Value::U32(0), 0);
        assert!(take_events().is_empty());

        menu.event(19, "clicked", Value::U32(0), 0);
        menu.event(21, "clicked", Value::U32(0), 0);
        assert_eq!(take_events(), vec![(PICKED, "mute".to_owned()), (PICKED, "toggle".to_owned())]);

        let group = vec![
            (14, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (16, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (0, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (18, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (99, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (20, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (19, "hovered".to_owned(), owned(0u32).unwrap(), 0),
            (19, "clicked".to_owned(), owned(0u32).unwrap(), 0),
            (21, "clicked".to_owned(), owned(0u32).unwrap(), 0),
        ];
        let errors = menu.event_group(group);
        assert_eq!(take_events(), vec![(PICKED, "mute".to_owned()), (PICKED, "toggle".to_owned())]);
        assert_eq!(errors, vec![18, 99]);
    }

    #[test]
    fn menu_callbacks_can_remove_the_next_command_in_a_group() {
        let (daemon, address) = testing::daemon();
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |connection, kind, name| {
            if kind == PICKED {
                assert!(TRAY.try_lock().is_ok());
                send.send(name.to_owned()).unwrap();
                apply_descriptor(
                    connection,
                    &Descriptor {
                        id: "tray".into(),
                        title: "Tray".into(),
                        icon: String::new(),
                        tooltip: String::new(),
                        menu: Vec::new(),
                    },
                    false,
                );
            }
        });
        let (entries, text) = menu::batch(&[("first", Some("One"), 0), ("second", Some("Two"), 0)]);
        publish_menu(connected.connection, &entries, &text);
        loom_tray_withdraw(connected.connection);
        drain_worker();
        publish_menu(connected.connection, &entries, &text);
        let stale: Event = Arc::new(|_, _, _| panic!("event from another connection"));
        dispatch_pick(&stale, connected.connection, 1);
        let group = [2, 4].map(|id| (id, "clicked".to_owned(), owned(0u32).unwrap(), 0));
        assert!(Menu.event_group(group.into()).is_empty());
        assert_eq!(events.try_iter().collect::<Vec<_>>(), ["first"]);
    }

    #[test]
    fn stale_closed_does_not_clear_newer_connection() {
        let _one = ONE_TRAY.lock().unwrap_or_else(PoisonError::into_inner);
        let (first_daemon, first_address) = testing::daemon();
        let (closed_tx, closed_rx) = mpsc::channel();
        let first = connect(testing::client(&first_address), move |connection, kind, _| {
            if kind == CLOSED {
                let _ = closed_tx.send(connection);
            }
        })
        .unwrap();
        assert_eq!(tray(|t| t.connection_id), Some(first));
        drop(first_daemon);
        assert_eq!(closed_rx.recv_timeout(bus::PATIENCE), Ok(first));
        assert!(lock().is_none());

        let (second_daemon, second_address) = testing::daemon();
        let second = connect(testing::client(&second_address), |_, _, _| {}).unwrap();
        assert_ne!(first, second);
        assert_eq!(tray(|t| t.connection_id), Some(second));
        assert_eq!(loom_tray_connect(ignored_tray), second);
        drop(second_daemon);
        let end = Instant::now() + bus::PATIENCE;
        while lock().is_some() && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
    }

    extern "C" fn ignored_tray(_: u32, _: u32, _: c_slice::Raw<u8>) {}

    #[test]
    fn stale_queued_operations_do_not_touch_newer_tray() {
        let _one = ONE_TRAY.lock().unwrap_or_else(PoisonError::into_inner);
        let (first_daemon, first_address) = testing::daemon();
        let (events_tx, events_rx) = mpsc::channel();
        let tx_first = events_tx.clone();
        let first = connect(testing::client(&first_address), move |connection, kind, name| {
            let _ = tx_first.send((connection, kind, name.to_owned()));
        })
        .unwrap();

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        worker().send(Work::Gate(entered_tx, release_rx)).unwrap();
        entered_rx.recv_timeout(bus::PATIENCE).unwrap();

        let (entries, text) = menu::batch(&[("open", Some("Open"), 0), ("sep", None, 0)]);
        assert!(loom_tray_publish(first, c"first".into(), c"First".into(), c"".into(), c"".into(), entries.as_slice().into(), text.as_slice().into()));
        assert!(loom_tray_publish(first, c"first".into(), c"First".into(), c"icon".into(), c"".into(), entries.as_slice().into(), text.as_slice().into()));
        loom_tray_withdraw(first);

        drop(first_daemon);
        let end = Instant::now() + bus::PATIENCE;
        while lock().is_some() && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(lock().is_none());

        let (second_daemon, second_address) = testing::daemon();
        let _watcher = watcher(&second_address, Arc::new(AtomicBool::new(true)));
        let second = connect(testing::client(&second_address), move |connection, kind, name| {
            let _ = events_tx.send((connection, kind, name.to_owned()));
        })
        .unwrap();
        assert_ne!(first, second);
        assert!(loom_tray_publish(second, c"second".into(), c"Second".into(), c"".into(), c"".into(), entries.as_slice().into(), text.as_slice().into()));
        assert_eq!(tray(|t| t.shown.id.clone()), Some(String::new()));

        release_tx.send(()).unwrap();
        drain_worker();

        let received: Vec<_> = events_rx.try_iter().collect();
        assert_eq!(received, vec![(first, CLOSED, String::new())]);
        assert_eq!(tray(|t| (t.shown.id.clone(), t.shown.rows.len(), t.lifecycle.is_registered())), Some(("second".into(), 2, true)));

        drop(second_daemon);
        let end = Instant::now() + bus::PATIENCE;
        while lock().is_some() && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        drain_worker();
    }

    #[test]
    fn menu_events_keep_original_names() {
        let (daemon, address) = testing::daemon();
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |_, kind, name| {
            if kind == PICKED {
                let _ = send.send(name.as_bytes().to_vec());
            }
        });
        let original = ["e\u{301}\0x", "", "old"];
        let (entries, text) = menu::batch(&[("e\u{301}\0x", Some("One"), 0), ("", Some("Two"), 0), ("old", Some("Three"), 0)]);
        publish_menu(connected.connection, &entries, &text);
        let numbers = tray(|t| t.shown.rows.iter().map(Row::number).collect::<Vec<_>>()).unwrap();
        for id in numbers {
            Menu.event(id, "clicked", Value::U32(0), 0);
        }
        let received: Vec<_> = events.try_iter().collect();
        assert_eq!(received, original.iter().map(|s| s.as_bytes().to_vec()).collect::<Vec<_>>());
    }

    fn descriptor(icon: &str, tooltip: &str, items: &[(&str, Option<&str>, usize)]) -> Descriptor {
        let (entries, text) = menu::batch(items);
        Descriptor {
            id: "tg".into(),
            title: "Telegram".into(),
            icon: icon.into(),
            tooltip: tooltip.into(),
            menu: menu::parse(&entries, &text).unwrap(),
        }
    }

    #[test]
    fn disabled_submenu_ignores_child_actions() {
        let (daemon, address) = testing::daemon();
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |_, kind, name| {
            if kind == PICKED {
                let _ = send.send(name.to_owned());
            }
        });
        let (mut entries, text) = menu::batch(&[("mute", Some("Mute"), 1), ("children", Some("1 hour"), 0)]);
        entries[0].enabled = false;
        publish_menu(connected.connection, &entries, &text);
        let child_number = tray(|t| t.shown.rows[1].number()).unwrap();
        Menu.event(child_number, "clicked", Value::U32(0), 0);
        assert!(events.try_iter().next().is_none());

        entries[0].enabled = true;
        publish_menu(connected.connection, &entries, &text);
        let child_number = tray(|t| t.shown.rows[1].number()).unwrap();
        Menu.event(child_number, "clicked", Value::U32(0), 0);
        assert_eq!(events.try_iter().collect::<Vec<_>>(), ["children"]);
    }

    #[test]
    fn registers_and_handles_activation_and_menu_clicks() {
        let (daemon, address) = testing::daemon();
        let _watcher = watcher(&address, Arc::new(AtomicBool::new(true)));
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |_, kind, name| {
            let _ = send.send((kind, name.to_owned()));
        });
        let (mut entries, text) = menu::batch(&[
            ("open", Some("Open"), 0),
            ("sep", None, 0),
            ("mute", Some("Mute"), 1),
            ("children", Some("Child"), 0),
            ("disabled", Some("Disabled"), 0),
        ]);
        entries[2].checked = true;
        entries[4].enabled = false;
        assert!(loom_tray_publish(connected.connection, c"tg".into(), c"Telegram".into(), c"tg".into(), c"Telegram".into(), entries.as_slice().into(), text.as_slice().into()));
        drain_worker();
        assert_eq!(tray(|t| t.lifecycle.is_registered()), Some(true));
        Item.activate(0, 0);
        Item.secondary_activate(0, 0);
        let numbers: Vec<_> = tray(|t| t.shown.rows.iter().map(Row::number).collect()).unwrap();
        Menu.event(numbers[0], "clicked", Value::U32(0), 0);
        Menu.event(numbers[3], "clicked", Value::U32(0), 0);
        Menu.event(numbers[4], "clicked", Value::U32(0), 0);
        Menu.event(numbers[1], "clicked", Value::U32(0), 0);
        Menu.event(999, "clicked", Value::U32(0), 0);
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                (ACTIVATED, String::new()),
                (SECONDARY, String::new()),
                (PICKED, "open".into()),
                (PICKED, "children".into()),
            ]
        );
    }

    #[test]
    fn updates_icon_tooltip_menu_only_when_available_and_changed() {
        let mut lifecycle = Lifecycle::default();
        let initial = descriptor("old", "", &[]);
        let Action::Register(attempt, reg) = lifecycle.publish(initial.clone()) else { panic!("expected register") };
        assert!(!lifecycle.is_registered());
        assert_eq!(lifecycle.finish_register(attempt, reg, true), Action::None);
        assert!(lifecycle.is_registered());

        let new_icon = descriptor("new", "", &[]);
        assert_eq!(lifecycle.publish(new_icon.clone()), Action::Update(new_icon.clone()));
        assert_eq!(lifecycle.publish(new_icon), Action::None);

        let new_tooltip = descriptor("new", "status", &[]);
        assert_eq!(lifecycle.publish(new_tooltip.clone()), Action::Update(new_tooltip.clone()));
        assert_eq!(lifecycle.publish(new_tooltip), Action::None);

        let new_menu = descriptor("new", "status", &[("open", Some("Open"), 0)]);
        assert_eq!(lifecycle.publish(new_menu.clone()), Action::Update(new_menu.clone()));
        assert_eq!(lifecycle.publish(new_menu), Action::None);
    }

    #[test]
    fn no_tray_keeps_item_silent_and_panel_restart_registers_again() {
        let mut lifecycle = Lifecycle::default();
        let old = descriptor("old", "", &[]);
        let Action::Register(a1, d1) = lifecycle.publish(old) else { panic!("expected register") };
        assert_eq!(lifecycle.finish_register(a1, d1, false), Action::None);
        assert!(!lifecycle.is_registered());

        let updated = descriptor("new", "", &[]);
        assert_eq!(lifecycle.publish(updated.clone()), Action::None);
        let Action::Register(a2, d2) = lifecycle.watcher_available() else { panic!("expected re-register") };
        assert_eq!(d2.icon, "new");
        assert_eq!(lifecycle.finish_register(a2, d2, true), Action::None);
        assert!(lifecycle.is_registered());

        assert_eq!(lifecycle.watcher_available(), Action::None);
        assert!(lifecycle.is_registered());

        lifecycle.watcher_lost();
        assert!(!lifecycle.is_registered());
        let after = descriptor("new", "after restart", &[]);
        assert_eq!(lifecycle.publish(after), Action::None);
        let Action::Register(_, d3) = lifecycle.watcher_available() else { panic!("expected register after restart") };
        assert_eq!(d3.tooltip, "after restart");
    }

    #[test]
    fn late_acceptance_and_old_rejection_across_restarts() {
        let mut lifecycle = Lifecycle::default();
        let Action::Register(a1, d1) = lifecycle.publish(descriptor("v1", "", &[])) else { panic!("expected register") };
        lifecycle.watcher_lost();
        assert_eq!(lifecycle.publish(descriptor("v2", "", &[])), Action::None);
        assert_eq!(lifecycle.finish_register(a1, d1.clone(), true), Action::None);
        assert!(!lifecycle.is_registered());

        let Action::Register(a2, d2) = lifecycle.watcher_available() else { panic!("expected register") };
        assert_eq!(d2.icon, "v2");
        assert_eq!(lifecycle.finish_register(a2, d2, true), Action::None);
        assert!(lifecycle.is_registered());

        assert_eq!(lifecycle.finish_register(a1, d1, false), Action::None);
        assert!(lifecycle.is_registered());
        let live = descriptor("v2", "still live", &[]);
        assert_eq!(lifecycle.publish(live.clone()), Action::Update(live));
    }

    #[test]
    fn old_reply_cannot_resolve_new_pending_registration() {
        let mut lifecycle = Lifecycle::default();
        let Action::Register(a1, d1) = lifecycle.publish(descriptor("", "", &[])) else { panic!("expected register") };
        lifecycle.watcher_lost();
        let Action::Register(a2, d2) = lifecycle.watcher_available() else { panic!("expected register") };
        let latest = descriptor("", "latest", &[]);
        assert_eq!(lifecycle.publish(latest.clone()), Action::None);

        assert_eq!(lifecycle.finish_register(a1, d1, true), Action::None);
        assert!(!lifecycle.is_registered());

        assert_eq!(lifecycle.finish_register(a2, d2, true), Action::Update(latest));
        assert!(lifecycle.is_registered());
    }

    #[test]
    fn only_first_reply_resolves_each_registration() {
        let mut lifecycle = Lifecycle::default();
        let Action::Register(a1, d1) = lifecycle.publish(descriptor("", "", &[])) else { panic!("expected register") };
        assert_eq!(lifecycle.finish_register(a1, d1.clone(), true), Action::None);
        assert_eq!(lifecycle.finish_register(a1, d1, false), Action::None);
        assert!(lifecycle.is_registered());

        lifecycle.watcher_lost();
        let Action::Register(a2, d2) = lifecycle.watcher_available() else { panic!("expected register") };
        assert_eq!(lifecycle.finish_register(a2, d2.clone(), false), Action::None);
        assert_eq!(lifecycle.finish_register(a2, d2, true), Action::None);
        assert!(!lifecycle.is_registered());
    }

    #[test]
    fn change_while_registration_pending_updates_only_when_accepted() {
        let mut accepted = Lifecycle::default();
        let Action::Register(a1, d1) = accepted.publish(descriptor("old", "", &[])) else { panic!("expected register") };
        assert_eq!(accepted.publish(descriptor("new", "", &[])), Action::None);
        let ready = descriptor("new", "ready", &[]);
        assert_eq!(accepted.publish(ready.clone()), Action::None);
        assert_eq!(accepted.finish_register(a1, d1, true), Action::Update(ready));
        assert!(accepted.is_registered());

        let mut rejected = Lifecycle::default();
        let Action::Register(a2, d2) = rejected.publish(descriptor("old", "", &[])) else { panic!("expected register") };
        assert_eq!(rejected.publish(descriptor("new", "", &[])), Action::None);
        assert_eq!(rejected.finish_register(a2, d2, false), Action::None);
        assert!(!rejected.is_registered());
    }

    #[test]
    fn removal_invalidates_pending_registration_and_is_idempotent() {
        for accept_first in [false, true] {
            let mut lifecycle = Lifecycle::default();
            let Action::Register(a1, d1) = lifecycle.publish(descriptor("", "", &[("open", Some("Open"), 0)])) else { panic!("expected register") };
            if accept_first {
                assert_eq!(lifecycle.finish_register(a1, d1.clone(), true), Action::None);
            } else {
                assert_eq!(lifecycle.publish(descriptor("", "pending", &[("open", Some("Open"), 0)])), Action::None);
            }
            assert!(lifecycle.withdraw());
            assert!(!lifecycle.withdraw());
            if !accept_first {
                assert_eq!(lifecycle.finish_register(a1, d1, true), Action::None);
            }
            assert_eq!(lifecycle.watcher_available(), Action::None);
            assert!(!lifecycle.is_registered());
        }
    }

    #[test]
    fn input_requires_an_active_registration_and_reregisters_when_watcher_appears() {
        let (daemon, address) = testing::daemon();
        let (send, events) = mpsc::channel();
        let connected = connected_with(daemon, &address, move |_, kind, name| {
            let _ = send.send((kind, name.to_owned()));
        });
        let (entries, text) = menu::batch(&[("open", Some("Open"), 0)]);
        publish_menu(connected.connection, &entries, &text);
        assert_eq!(tray(|t| t.lifecycle.is_registered()), Some(false));

        let number = tray(|t| t.shown.rows[0].number()).unwrap();
        Item.activate(0, 0);
        Item.secondary_activate(0, 0);
        Menu.event(number, "clicked", Value::U32(0), 0);
        assert!(events.try_iter().next().is_none());

        let (entries, text) = menu::batch(&[("latest", Some("Latest"), 0)]);
        assert!(loom_tray_publish(connected.connection, c"tray".into(), c"Tray".into(), c"new".into(), c"ready".into(), entries.as_slice().into(), text.as_slice().into()));
        drain_worker();
        assert_eq!(tray(|t| t.lifecycle.is_registered()), Some(false));

        let watcher_conn = watcher(&address, Arc::new(AtomicBool::new(true)));
        let deadline = Instant::now() + bus::PATIENCE * 2;
        while tray(|t| t.lifecycle.is_registered()) != Some(true) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(tray(|t| (t.lifecycle.is_registered(), t.shown.icon.clone(), t.shown.tooltip.clone())), Some((true, "new".into(), "ready".into())));

        let number = tray(|t| t.shown.rows[0].number()).unwrap();
        Item.activate(0, 0);
        Item.secondary_activate(0, 0);
        Menu.event(number, "clicked", Value::U32(0), 0);
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                (ACTIVATED, String::new()),
                (SECONDARY, String::new()),
                (PICKED, "latest".into()),
            ]
        );

        drop(watcher_conn);
        let deadline = Instant::now() + bus::PATIENCE * 2;
        while tray(|t| t.lifecycle.is_registered()) != Some(false) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(tray(|t| t.lifecycle.is_registered()), Some(false));
        Item.activate(0, 0);
        Menu.event(number, "clicked", Value::U32(0), 0);
        assert!(events.try_iter().next().is_none());
    }
}
