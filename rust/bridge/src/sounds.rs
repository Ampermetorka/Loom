#![forbid(unsafe_code)]

mod pulled;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use pulled::render;

use loom_audio_mixer::{Card, Clip, Engine, Pause, Renderer, Session, synth};
use loom_audio_payload::{Limits, Pcm};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const KEPT_BYTES: usize = 24 << 20;
const AT_ONCE_BYTES: usize = 384 << 10;
const MOST_MISSING: usize = 1024;
const SHORTEST_WAIT: f64 = 0.001;
const QUIET_FADE: f64 = 0.05;
const BUILTIN: &str = "builtin";
const PROGRAM: &str = "app";

pub type MakeCard = fn(&Arc<Mutex<Renderer>>) -> Box<dyn Card>;

type Key = (String, String);

static CARD: OnceLock<MakeCard> = OnceLock::new();
static SPEAKER: OnceLock<Arc<Speaker>> = OnceLock::new();
static LAST: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Speaker {
    state: Mutex<State>,
    changed: Condvar,
    began: Option<Instant>,
}

struct State {
    engine: Engine,
    bank: Bank,
    rooms: HashMap<u64, Room>,
    builds: HashMap<u64, Build>,
    worker: Option<mpsc::Sender<Order>>,
}

struct Build {
    key: Key,
    waiters: Vec<Waiter>,
    is_open: bool,
}

struct Order {
    build: u64,
    name: String,
    raw: Raw,
}

#[derive(Default)]
struct Room {
    scope: Option<String>,
    given: u64,
    missing: HashSet<String>,
    late: HashSet<String>,
    tickets: HashMap<String, u64>,
    silences: u64,
    is_watched: bool,
}

#[derive(Clone, Copy)]
struct Waiter {
    room: u64,
    given: u64,
}

struct Ticket {
    speaker: Arc<Speaker>,
    waiter: Waiter,
    key: Key,
    limits: Limits,
}

enum Raw {
    Builtin,
    File(Vec<u8>, Limits),
}

struct Entry {
    clip: Weak<Clip>,
    kept: Option<Arc<Clip>>,
    seconds: f64,
    serial: u64,
}

#[derive(Default)]
struct Bank {
    entries: HashMap<Key, Entry>,
    holds: HashMap<String, usize>,
    bytes: usize,
    serial: u64,
}

pub fn set_sound_card(make: MakeCard) {
    let _ = CARD.set(make);
}

pub fn sound_card_lost() {
    if let Some(speaker) = SPEAKER.get() {
        speaker.change(|state| state.engine.card_lost());
    }
}

fn size(clip: &Clip) -> usize {
    clip.frames() * clip.channels() * size_of::<f32>()
}

fn builtin(name: &str) -> Option<&str> {
    let name = name.strip_prefix("builtin:")?;
    synth::NAMES.contains(&name).then_some(name)
}

pub(crate) fn is_builtin(name: &str) -> bool {
    builtin(name).is_some()
}

fn is_long(name: &str) -> bool {
    matches!(builtin(name), Some("music1" | "music2"))
}

fn read(bytes: &[u8], limits: Limits) -> Option<Clip> {
    let sound = Pcm::parse(bytes, limits).ok()?.decode().ok()?;
    let (channels, rate) = (sound.channels.try_into().ok()?, sound.rate.try_into().ok()?);
    Clip::new(sound.samples, channels, rate).ok()
}

impl Raw {
    fn clip(&self, name: &str) -> Option<Arc<Clip>> {
        let clip = match self {
            Self::Builtin => synth::make(builtin(name)?),
            Self::File(bytes, limits) => read(bytes, *limits),
        };
        clip.map(Arc::new)
    }
}

impl Bank {
    fn clip(&self, key: &Key) -> Option<Arc<Clip>> {
        self.entries.get(key)?.clip.upgrade()
    }

    fn hold(&mut self, scope: &str) {
        *self.holds.entry(scope.to_owned()).or_default() += 1;
    }

    fn release(&mut self, scope: &str) {
        let Some(holds) = self.holds.get_mut(scope) else {
            return;
        };
        *holds -= 1;
        if *holds > 0 {
            return;
        }
        self.holds.remove(scope);
        let bytes = &mut self.bytes;
        self.entries.retain(|key, entry| {
            let stays = key.0 != scope;
            if !stays {
                *bytes -= entry.forget();
            }
            stays
        });
    }

    fn store(&mut self, key: &Key, clip: &Arc<Clip>) {
        let is_wanted =
            [BUILTIN, PROGRAM].contains(&key.0.as_str()) || self.holds.contains_key(&key.0);
        if !is_wanted {
            return;
        }
        if let Some(old) = self.entries.get_mut(key) {
            self.bytes -= old.forget();
        }
        let is_small = size(clip) <= KEPT_BYTES;
        while is_small && self.bytes + size(clip) > KEPT_BYTES {
            let kept = self
                .entries
                .values_mut()
                .filter(|entry| entry.kept.is_some());
            let Some(oldest) = kept.min_by_key(|entry| entry.serial) else {
                break;
            };
            self.bytes -= oldest.forget();
        }
        self.serial += 1;
        self.bytes += if is_small { size(clip) } else { 0 };
        let entry = Entry {
            clip: Arc::downgrade(clip),
            kept: is_small.then(|| clip.clone()),
            seconds: clip.frames() as f64 / f64::from(clip.rate()),
            serial: self.serial,
        };
        self.entries.insert(key.clone(), entry);
    }
}

impl Entry {
    fn forget(&mut self) -> usize {
        self.kept.take().map_or(0, |clip| size(&clip))
    }
}

impl Room {
    fn miss(&mut self, name: &str) {
        if self.missing.len() < MOST_MISSING {
            self.missing.insert(name.to_owned());
        }
    }
}

impl State {
    fn arrive(&mut self, room: u64, name: &str, clip: Option<&Arc<Clip>>) {
        if self.rooms.contains_key(&room) {
            self.engine.session(room).arrived(name, clip);
        }
    }

    fn change_source(&mut self, id: u64) -> Vec<u64> {
        let Some(room) = self.rooms.get_mut(&id) else {
            return Vec::new();
        };
        room.given += 1;
        let tickets = std::mem::take(&mut room.tickets);
        room.late.extend(room.missing.drain());
        for build in self.builds.values_mut() {
            let waiting = build.waiters.len();
            build.waiters.retain(|waiter| waiter.room != id);
            if build.waiters.len() < waiting {
                build.is_open &= build.key.0 == BUILTIN;
                room.late.insert(build.key.1.clone());
            }
        }
        let (names, tickets): (Vec<_>, Vec<_>) = tickets.into_iter().unzip();
        room.late.extend(names);
        tickets
    }

    fn is_current(&self, waiter: &Waiter) -> bool {
        let room = self.rooms.get(&waiter.room);
        room.is_some_and(|room| room.given == waiter.given)
    }

    fn finish(&mut self, key: &Key, clip: Option<Arc<Clip>>, waiters: &[Waiter]) {
        if let Some(clip) = &clip
            && waiters.iter().any(|waiter| self.is_current(waiter))
        {
            self.bank.store(key, clip);
        }
        self.give(&key.1, clip, waiters);
    }

    fn give(&mut self, name: &str, clip: Option<Arc<Clip>>, waiters: &[Waiter]) {
        for waiter in waiters {
            if !self.is_current(waiter) {
                continue;
            }
            if clip.is_none()
                && let Some(room) = self.rooms.get_mut(&waiter.room)
            {
                room.miss(name);
            }
            self.arrive(waiter.room, name, clip.as_ref());
        }
    }

    fn complete(&mut self, build: u64, clip: Option<Arc<Clip>>) {
        let Some(build) = self.builds.remove(&build) else {
            return;
        };
        if build.is_open {
            self.finish(&build.key, clip, &build.waiters);
        } else {
            self.give(&build.key.1, clip, &build.waiters);
        }
    }

    fn join(&mut self, key: &Key, waiter: Waiter) -> bool {
        let mut builds = self.builds.values_mut();
        let build = builds.find(|build| build.is_open && build.key == *key);
        build.map(|build| build.waiters.push(waiter)).is_some()
    }

    fn redeem(&mut self, id: u64, name: &str, ticket: u64) -> bool {
        let Some(room) = self.rooms.get_mut(&id) else {
            return false;
        };
        let is_open = room.tickets.get(name) == Some(&ticket);
        if is_open {
            room.tickets.remove(name);
        }
        is_open
    }

    fn hold(&mut self, room: u64, scope: &str) {
        let Some(room) = self.rooms.get_mut(&room) else {
            return;
        };
        if room.scope.as_deref() != Some(scope) {
            self.bank.hold(scope);
            if let Some(old) = room.scope.replace(scope.to_owned()) {
                self.bank.release(&old);
            }
        }
    }
}

impl Speaker {
    pub(crate) fn current() -> Arc<Self> {
        #[cfg(test)]
        if let Some(speaker) = tests::own() {
            return speaker;
        }
        let made = || {
            let card = CARD.get().copied().unwrap_or(pulled::card);
            let speaker = Self::new(Some(Instant::now()), Some(card));
            let turning = speaker.clone();
            let thread = thread::Builder::new().name("loom-sound".into());
            let _ = thread.spawn(move || turning.serve());
            speaker
        };
        SPEAKER.get_or_init(made).clone()
    }

    fn new(began: Option<Instant>, card: Option<MakeCard>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                engine: Engine::new(|renderer| card.map(|make| make(renderer))),
                bank: Bank::default(),
                rooms: HashMap::new(),
                builds: HashMap::new(),
                worker: None,
            }),
            changed: Condvar::new(),
            began,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self, engine: &mut Engine) -> Option<f64> {
        let now = self.began.map(|began| began.elapsed().as_secs_f64());
        engine.turn(now.unwrap_or(engine.now()))
    }

    fn serve(&self) {
        let mut state = self.lock();
        loop {
            state = match self.turn(&mut state.engine) {
                Some(next) => {
                    let wait = (next - state.engine.now()).max(SHORTEST_WAIT);
                    let wait = Duration::try_from_secs_f64(wait).unwrap_or(Duration::MAX);
                    let woken = self.changed.wait_timeout(state, wait);
                    woken.unwrap_or_else(PoisonError::into_inner).0
                }
                None => {
                    let woken = self.changed.wait(state);
                    woken.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }

    fn change<R>(&self, work: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.lock();
        self.turn(&mut state.engine);
        let result = work(&mut state);
        drop(state);
        self.changed.notify_one();
        result
    }

    pub(crate) fn open(&self) -> u64 {
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        self.lock().rooms.insert(id, Room::default());
        id
    }

    pub(crate) fn close(&self, id: u64) {
        let room = self.change(|state| {
            state.engine.close(id);
            let mut room = state.rooms.remove(&id)?;
            if let Some(scope) = room.scope.take() {
                state.bank.release(&scope);
            }
            if state.rooms.is_empty() {
                state.bank = Bank::default();
            }
            Some(room)
        });
        for ticket in room.into_iter().flat_map(|room| room.tickets.into_values()) {
            crate::free(ticket);
        }
    }

    pub(crate) fn with<R>(&self, id: u64, work: impl FnOnce(&mut Session<'_>) -> R) -> R {
        self.change(|state| work(&mut state.engine.session(id)))
    }

    pub(crate) fn silences(&self, id: u64) -> u64 {
        self.lock().rooms.get(&id).map_or(0, |room| room.silences)
    }

    pub(crate) fn refuse(&self, id: u64, name: &str) {
        self.change(|state| state.arrive(id, name, None));
    }

    fn waiter(&self, room: u64) -> Waiter {
        let given = self.given(room);
        Waiter { room, given }
    }

    pub(crate) fn given(&self, id: u64) -> u64 {
        self.lock().rooms.get(&id).map_or(0, |room| room.given)
    }

    pub(crate) fn miss(&self, id: u64, name: &str) {
        let key = (PROGRAM.to_owned(), name.to_owned());
        let waiter = self.waiter(id);
        self.change(|state| state.finish(&key, None, &[waiter]));
    }

    pub(crate) fn is_missing(&self, id: u64, name: &str) -> bool {
        let state = self.lock();
        let room = state.rooms.get(&id);
        room.is_some_and(|room| room.missing.contains(name))
    }

    pub(crate) fn take_late(&self, id: u64) -> HashSet<String> {
        let mut state = self.lock();
        let room = state.rooms.get_mut(&id);
        room.map(|room| std::mem::take(&mut room.late))
            .unwrap_or_default()
    }

    pub(crate) fn make_builtin(self: &Arc<Self>, id: u64, name: &str) {
        let key = (BUILTIN.to_owned(), name.to_owned());
        let waiter = self.waiter(id);
        self.build(key, Raw::Builtin, waiter, !is_long(name));
    }

    pub(crate) fn seconds(&self, scope: Option<&str>, name: &str) -> Option<f64> {
        let scope = if is_builtin(name) {
            BUILTIN
        } else {
            scope.unwrap_or(PROGRAM)
        };
        let key = (scope.to_owned(), name.to_owned());
        Some(self.lock().bank.entries.get(&key)?.seconds)
    }

    fn build(self: &Arc<Self>, key: Key, raw: Raw, waiter: Waiter, at_once: bool) {
        let known = self.lock().bank.clip(&key);
        if at_once || known.is_some() {
            let clip = known.or_else(|| raw.clip(&key.1));
            return self.change(|state| state.finish(&key, clip, &[waiter]));
        }
        self.change(|state| self.order(state, key, raw, waiter));
    }

    fn order(self: &Arc<Self>, state: &mut State, key: Key, raw: Raw, waiter: Waiter) {
        if state.join(&key, waiter) {
            return;
        }
        let build = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let name = key.1.clone();
        let waiters = vec![waiter];
        let is_open = true;
        state.builds.insert(
            build,
            Build {
                key,
                waiters,
                is_open,
            },
        );
        let worker = state.worker.get_or_insert_with(|| self.worker());
        if worker.send(Order { build, name, raw }).is_err() {
            state.complete(build, None);
        }
    }

    fn worker(self: &Arc<Self>) -> mpsc::Sender<Order> {
        let (orders, received) = mpsc::channel::<Order>();
        let speaker = Arc::downgrade(self);
        let thread = thread::Builder::new().name("loom-sound-files".into());
        let _ = thread.spawn(move || {
            for order in received {
                let clip = order.raw.clip(&order.name);
                let Some(speaker) = speaker.upgrade() else {
                    return;
                };
                speaker.change(|state| state.complete(order.build, clip));
            }
        });
        orders
    }

    pub(crate) fn request(
        self: &Arc<Self>,
        id: u64,
        scope: Option<&str>,
        name: &str,
        limits: Limits,
    ) -> Option<u64> {
        let key = (scope.unwrap_or(PROGRAM).to_owned(), name.to_owned());
        let waiter = self.waiter(id);
        self.change(|state| {
            if let Some(scope) = scope {
                state.hold(id, scope);
            }
            if let Some(clip) = state.bank.clip(&key) {
                state.arrive(id, name, Some(&clip));
                return None;
            }
            if state.join(&key, waiter) {
                return None;
            }
            let room = state.rooms.get_mut(&id)?;
            if room.tickets.contains_key(name) {
                return None;
            }
            let speaker = self.clone();
            let ticket = crate::keep(
                |_| 0,
                || {
                    Some(Ticket {
                        speaker,
                        waiter,
                        key,
                        limits,
                    })
                },
            )
            .id;
            room.tickets.insert(name.to_owned(), ticket);
            Some(ticket)
        })
    }

    pub(crate) fn withdraw(&self, id: u64, name: &str, ticket: u64) -> bool {
        crate::free(ticket) && self.lock().redeem(id, name, ticket)
    }

    fn accept(&self, id: u64, name: &str, ticket: u64) -> bool {
        let is_open = {
            let state = self.lock();
            let room = state.rooms.get(&id);
            room.is_some_and(|room| room.tickets.get(name) == Some(&ticket))
        };
        crate::free(ticket) && is_open
    }

    fn receive(self: &Arc<Self>, id: u64, ticket: &Ticket, bytes: &[u8]) {
        let (key, waiter) = (&ticket.key, ticket.waiter);
        let known = self.lock().bank.clip(key);
        let is_long = known.is_none() && bytes.len() > AT_ONCE_BYTES;
        let raw = is_long.then(|| Raw::File(bytes.to_vec(), ticket.limits));
        let clip = if is_long || bytes.is_empty() {
            None
        } else {
            known.or_else(|| read(bytes, ticket.limits).map(Arc::new))
        };
        self.change(|state| {
            if !state.redeem(waiter.room, &key.1, id) {
                return;
            }
            match raw {
                Some(raw) => self.order(state, key.clone(), raw, waiter),
                None => state.finish(key, clip, &[waiter]),
            }
        });
    }

    pub(crate) fn answered(&self, id: u64) {
        if let Some(room) = self.lock().rooms.get_mut(&id) {
            room.is_watched = true;
        }
    }

    pub(crate) fn take_call(&self, id: u64) -> bool {
        let mut state = self.lock();
        let State { engine, rooms, .. } = &mut *state;
        let is_watched = rooms.get(&id).is_none_or(|room| room.is_watched);
        let is_alone = !is_watched && engine.has_session(id) && !engine.session(id).is_idle();
        engine.take_call() || is_alone
    }

    pub(crate) fn watch(
        &self,
        id: u64,
        is_changed: bool,
        is_allowed: bool,
        is_visible: bool,
    ) -> bool {
        let mut retired = Vec::new();
        let is_kept = self.change(|state| {
            if is_changed {
                retired = state.change_source(id);
            }
            let Some(room) = state.rooms.get_mut(&id) else {
                return false;
            };
            if !state.engine.has_session(id) {
                room.is_watched = false;
                return false;
            }
            let mut session = state.engine.session(id);
            if !is_allowed && !session.is_idle() {
                room.silences += 1;
                session.stop_all(QUIET_FADE);
                session.stop_song(QUIET_FADE);
            }
            let is_idle = session.is_idle();
            session.pause(Pause::Hidden, !is_visible && !is_idle);
            room.is_watched = !is_idle;
            !is_idle
        });
        for ticket in retired {
            crate::free(ticket);
        }
        is_kept
    }
}

pub(crate) fn deliver(ticket: u64, bytes: &[u8]) -> bool {
    let Some(kept) = crate::find::<Ticket>(ticket) else {
        return false;
    };
    let (room, name) = (kept.waiter.room, &kept.key.1);
    let is_open = kept.speaker.accept(room, name, ticket);
    if is_open {
        kept.speaker.receive(ticket, &kept, bytes);
    }
    is_open
}

pub(crate) fn sources(places: &mut [f32]) -> usize {
    let (places, _) = places.as_chunks_mut();
    pulled::offer_lanes(places.len());
    let speaker = SPEAKER.get();
    speaker.map_or(0, |speaker| speaker.lock().engine.sources(places))
}

pub(crate) fn watch(session: u64, is_changed: bool, is_allowed: bool, is_visible: bool) -> bool {
    Speaker::current().watch(session, is_changed, is_allowed, is_visible)
}
