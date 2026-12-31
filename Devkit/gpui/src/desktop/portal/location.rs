use super::events::Event;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    ops::RangeBounds,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zbus::{
    message::Message,
    zvariant::{ObjectPath, Value},
};

pub const INTERFACE: &str = "org.freedesktop.portal.Location";
pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const CODE_OK: u32 = 0;
pub const CODE_DENIED: u32 = 1;
pub const CODE_DISABLED: u32 = 2;
const BODY_LIMIT: usize = 64 << 10;
const UNKNOWN_ALTITUDE: f64 = f64::MIN;
const LAST_SECOND: u64 = 253_402_300_799;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomReading {
    value: f64,
    known: bool,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoomLocation {
    latitude: f64,
    longitude: f64,
    accuracy: f64,
    altitude: LoomReading,
    speed: LoomReading,
    heading: LoomReading,
    seconds: u64,
    microseconds: u64,
    dated: bool,
}

impl From<Option<f64>> for LoomReading {
    fn from(value: Option<f64>) -> Self {
        Self { value: value.unwrap_or_default(), known: value.is_some() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Success { id: u32, place: LoomLocation },
    Denied(u32),
    Disabled(u32),
    Unavailable(u32),
}

impl Outcome {
    pub fn into_event(self) -> Event {
        match self {
            Self::Success { id, place } => Event { code: CODE_OK, place, ..Event::answer(id) },
            Self::Denied(id) => Event { code: CODE_DENIED, ..Event::answer(id) },
            Self::Disabled(id) => Event { code: CODE_DISABLED, ..Event::answer(id) },
            Self::Unavailable(id) => Event::failure(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    CreateSession { id: u32, token: String, accuracy: u32 },
    Start { id: u32, session: String, token: String },
    CloseSession(String),
    Finish(Outcome),
}

enum Stage {
    Creating { deadline: Instant },
    Starting { session: String, response_handle: String, deadline: Instant },
    WaitingForResponse { session: String, response_handle: String },
    WaitingForFix { session: String, deadline: Instant },
}

impl Stage {
    fn session(&self) -> Option<&str> {
        match self {
            Self::Creating { .. } => None,
            Self::Starting { session, .. } | Self::WaitingForResponse { session, .. } | Self::WaitingForFix { session, .. } => Some(session),
        }
    }

    fn into_session(self) -> Option<String> {
        match self {
            Self::Creating { .. } => None,
            Self::Starting { session, .. } | Self::WaitingForResponse { session, .. } | Self::WaitingForFix { session, .. } => Some(session),
        }
    }

    fn response_handle(&self) -> Option<&str> {
        match self {
            Self::Starting { response_handle, .. } | Self::WaitingForResponse { response_handle, .. } => Some(response_handle),
            Self::Creating { .. } | Self::WaitingForFix { .. } => None,
        }
    }

    fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Creating { deadline } | Self::Starting { deadline, .. } | Self::WaitingForFix { deadline, .. } => Some(*deadline),
            Self::WaitingForResponse { .. } => None,
        }
    }
}

#[derive(Default)]
pub struct Manager {
    next_token: u64,
    requests: HashMap<u32, Stage>,
}

impl Manager {
    pub fn start(&mut self, id: u32, accuracy: u32, now: Instant) -> Vec<Action> {
        let mut actions = self.cancel(id);
        let token = self.make_token();
        self.requests.insert(id, Stage::Creating { deadline: now + TIMEOUT });
        actions.push(Action::CreateSession { id, token, accuracy });
        actions
    }

    pub fn create_replied(&mut self, id: u32, session: Option<String>, unique_name: &str, now: Instant) -> Vec<Action> {
        if !matches!(self.requests.get(&id), Some(Stage::Creating { .. })) {
            return session.map_or_else(Vec::new, |session| vec![Action::CloseSession(session)]);
        }
        self.requests.remove(&id);
        let Some(session) = session else {
            return vec![Action::Finish(Outcome::Disabled(id))];
        };
        let token = self.make_token();
        let response_handle = request_handle(unique_name, &token);
        self.requests.insert(id, Stage::Starting { session: session.clone(), response_handle, deadline: now + TIMEOUT });
        vec![Action::Start { id, session, token }]
    }

    pub fn start_replied(&mut self, id: u32, actual: Option<String>) -> Vec<Action> {
        if !matches!(self.requests.get(&id), Some(Stage::Starting { .. })) {
            return Vec::new();
        }
        let Some(Stage::Starting { session, .. }) = self.requests.remove(&id) else {
            return Vec::new();
        };
        let Some(response_handle) = actual else {
            return vec![Action::CloseSession(session), Action::Finish(Outcome::Unavailable(id))];
        };
        self.requests.insert(id, Stage::WaitingForResponse { session, response_handle });
        Vec::new()
    }

    pub fn on_response(&mut self, handle: &str, code: u32, now: Instant) -> Option<Vec<Action>> {
        let id = self.requests.iter().find_map(|(&id, stage)| (stage.response_handle() == Some(handle)).then_some(id))?;
        let session = self.requests.remove(&id)?.into_session()?;
        let actions = match code {
            0 => {
                self.requests.insert(id, Stage::WaitingForFix { session, deadline: now + TIMEOUT });
                Vec::new()
            }
            1 => vec![Action::CloseSession(session), Action::Finish(Outcome::Denied(id))],
            _ => vec![Action::CloseSession(session), Action::Finish(Outcome::Unavailable(id))],
        };
        Some(actions)
    }

    pub fn on_location(&mut self, session: &str, place: LoomLocation, received: Option<(u64, u64)>) -> Vec<Action> {
        let Some(id) = self.requests.iter().find_map(|(&id, stage)| (stage.session() == Some(session)).then_some(id)) else {
            return Vec::new();
        };
        let Some(open) = self.requests.remove(&id).and_then(Stage::into_session) else {
            return Vec::new();
        };
        vec![Action::CloseSession(open), Action::Finish(Outcome::Success { id, place: stamp(place, received) })]
    }

    pub fn on_session_closed(&mut self, session: &str) -> Option<Vec<Action>> {
        let id = self.requests.iter().find_map(|(&id, stage)| (stage.session() == Some(session)).then_some(id))?;
        self.requests.remove(&id);
        Some(vec![Action::Finish(Outcome::Unavailable(id))])
    }

    pub fn cancel(&mut self, id: u32) -> Vec<Action> {
        self.requests.remove(&id).and_then(Stage::into_session).map_or_else(Vec::new, |session| vec![Action::CloseSession(session)])
    }

    pub fn timeout_create(&mut self, id: u32) -> Vec<Action> {
        if !matches!(self.requests.get(&id), Some(Stage::Creating { .. })) {
            return Vec::new();
        }
        self.requests.remove(&id);
        vec![Action::Finish(Outcome::Unavailable(id))]
    }

    pub fn timeout_start(&mut self, id: u32) -> Vec<Action> {
        if !matches!(self.requests.get(&id), Some(Stage::Starting { .. })) {
            return Vec::new();
        }
        let mut actions = self.cancel(id);
        actions.push(Action::Finish(Outcome::Unavailable(id)));
        actions
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.requests.values().filter_map(Stage::deadline).min()
    }

    pub fn expire(&mut self, now: Instant) -> Vec<Action> {
        let mut expired: Vec<u32> = self
            .requests
            .iter()
            .filter_map(|(&id, stage)| stage.deadline().filter(|&deadline| deadline <= now).map(|_| id))
            .collect();
        expired.sort_unstable();
        let mut actions = Vec::new();
        for id in expired {
            if let Some(session) = self.requests.remove(&id).and_then(Stage::into_session) {
                actions.push(Action::CloseSession(session));
            }
            actions.push(Action::Finish(Outcome::Unavailable(id)));
        }
        actions
    }

    pub fn service_lost(&mut self) -> Vec<Action> {
        let mut ids: Vec<u32> = self.requests.drain().map(|(id, _)| id).collect();
        ids.sort_unstable();
        ids.into_iter().map(|id| Action::Finish(Outcome::Unavailable(id))).collect()
    }

    fn make_token(&mut self) -> String {
        self.next_token += 1;
        format!("loom_loc_{}", self.next_token)
    }
}

pub fn request_handle(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("{}/request/{sender}/{token}", super::PATH)
}

pub fn now_unix() -> Option<(u64, u64)> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| (elapsed.as_secs(), u64::from(elapsed.subsec_micros())))
}

fn stamp(mut place: LoomLocation, received: Option<(u64, u64)>) -> LoomLocation {
    if let Some((sec, usec)) = received {
        let clamped = (sec, usec.min(999_999));
        let (seconds, microseconds) = if place.dated {
            (place.seconds, place.microseconds).min(clamped)
        } else {
            clamped
        };
        place.seconds = seconds;
        place.microseconds = microseconds;
        place.dated = true;
    }
    place
}

fn number(place: &HashMap<&str, Value>, name: &str, range: impl RangeBounds<f64>) -> Option<f64> {
    place.get(name)?.downcast_ref::<f64>().ok().filter(|value| range.contains(value))
}

fn time(place: &HashMap<&str, Value>) -> Option<(u64, u64)> {
    let time = place.get("Timestamp")?.try_clone().ok()?.downcast::<(u64, u64)>().ok()?;
    (time.0 <= LAST_SECOND && time.1 < 1_000_000).then_some(time)
}

pub fn update(message: &Message) -> Option<(String, LoomLocation)> {
    let body = message.body();
    if body.data().len() > BODY_LIMIT {
        return None;
    }
    let (session, place): (ObjectPath, HashMap<&str, Value>) = body.deserialize().ok()?;
    let time = time(&place);
    let (seconds, microseconds) = time.unwrap_or_default();
    let location = LoomLocation {
        latitude: number(&place, "Latitude", -90.0..=90.0)?,
        longitude: number(&place, "Longitude", -180.0..=180.0)?,
        accuracy: number(&place, "Accuracy", 0.0..=f64::MAX)?,
        altitude: number(&place, "Altitude", UNKNOWN_ALTITUDE.next_up()..=f64::MAX).into(),
        speed: number(&place, "Speed", 0.0..=f64::MAX).into(),
        heading: number(&place, "Heading", 0.0..360.0).into(),
        seconds,
        microseconds,
        dated: time.is_some(),
    };
    Some((session.to_string(), location))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = "/org/freedesktop/portal/desktop/session/1_42/tg";
    const SENDER: &str = ":1.42";
    const RECEIVED: (u64, u64) = (1_700_000_000, 250_000);

    fn message(place: &[(&str, Value)]) -> Message {
        let place: HashMap<&str, &Value> = place.iter().map(|(name, value)| (*name, value)).collect();
        let session = ObjectPath::try_from(SESSION).unwrap();
        Message::signal("/", INTERFACE, "LocationUpdated").unwrap().build(&(session, place)).unwrap()
    }

    fn located(changes: &[(&str, Value<'static>)]) -> Option<LoomLocation> {
        let mut place = vec![("Latitude", Value::from(50.45)), ("Longitude", Value::from(30.52)), ("Accuracy", Value::from(25.0))];
        place.extend(changes.iter().map(|(name, value)| (*name, value.try_clone().unwrap())));
        update(&message(&place)).map(|(_, location)| location)
    }

    fn known(value: f64) -> LoomReading {
        LoomReading { value, known: true }
    }

    fn sample_place() -> LoomLocation {
        LoomLocation {
            latitude: 50.45,
            longitude: 30.52,
            accuracy: 25.0,
            altitude: known(120.0),
            speed: known(1.5),
            heading: known(90.0),
            seconds: 1_000,
            microseconds: 500_000,
            dated: true,
        }
    }

    fn open_session(manager: &mut Manager, id: u32, accuracy: u32, now: Instant) -> String {
        let actions = manager.start(id, accuracy, now);
        assert!(matches!(actions.as_slice(), [Action::CreateSession { id: got, accuracy: acc, .. }] if *got == id && *acc == accuracy));
        let actions = manager.create_replied(id, Some("s".into()), SENDER, now);
        match actions.as_slice() {
            [Action::Start { id: got, session, token }] if *got == id && session == "s" => request_handle(SENDER, token),
            other => panic!("unexpected actions: {other:?}"),
        }
    }

    fn begin_and_start(manager: &mut Manager, id: u32, now: Instant) -> String {
        let expected = open_session(manager, id, 3, now);
        assert_eq!(manager.start_replied(id, Some(expected.clone())), Vec::new());
        expected
    }

    fn assert_idle(manager: &Manager) {
        assert!(manager.requests.is_empty());
        assert_eq!(manager.next_deadline(), None);
    }

    #[test]
    fn a_place_keeps_every_value() {
        let place = [
            ("Latitude", Value::from(-90.0)),
            ("Longitude", Value::from(180.0)),
            ("Accuracy", Value::from(0.0)),
            ("Altitude", Value::from(-12.5)),
            ("Speed", Value::from(1.5)),
            ("Heading", Value::from(0.0)),
            ("Timestamp", Value::from((1_000u64, 999_999u64))),
            ("Description", Value::from("GPS")),
        ];
        let expected = LoomLocation {
            latitude: -90.0,
            longitude: 180.0,
            accuracy: 0.0,
            altitude: known(-12.5),
            speed: known(1.5),
            heading: known(0.0),
            seconds: 1_000,
            microseconds: 999_999,
            dated: true,
        };
        assert_eq!(update(&message(&place)), Some((SESSION.into(), expected)));
    }

    #[test]
    fn places_outside_the_earth_are_dropped() {
        for (name, limit) in [("Latitude", 90.0f64), ("Longitude", 180.0)] {
            for value in [limit.next_up(), -limit.next_up(), f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert_eq!(located(&[(name, Value::from(value))]), None);
            }
        }
        for value in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(located(&[("Accuracy", Value::from(value))]), None);
        }
    }

    #[test]
    fn incomplete_or_mistyped_places_are_dropped() {
        for name in ["Latitude", "Longitude", "Accuracy"] {
            assert_eq!(located(&[(name, Value::from("50"))]), None);
            assert_eq!(located(&[(name, Value::from(50u32))]), None);
        }
        assert_eq!(update(&message(&[("Latitude", Value::from(1.0)), ("Longitude", Value::from(1.0))])), None);
        assert_eq!(located(&[("Description", Value::from("a".repeat(BODY_LIMIT)))]), None);
        let text = Message::signal("/", INTERFACE, "LocationUpdated").unwrap().build(&(SESSION, HashMap::<&str, Value>::new())).unwrap();
        assert_eq!(update(&text), None);
    }

    #[test]
    fn unknown_and_broken_details_are_left_out() {
        let plain = located(&[]).unwrap();
        assert_eq!((plain.altitude.known, plain.speed.known, plain.heading.known, plain.dated), (false, false, false, false));
        for (name, value) in [
            ("Altitude", UNKNOWN_ALTITUDE),
            ("Altitude", f64::NAN),
            ("Altitude", f64::INFINITY),
            ("Speed", -1.0),
            ("Speed", f64::INFINITY),
            ("Heading", -1.0),
            ("Heading", 360.0),
            ("Heading", f64::NAN),
        ] {
            assert_eq!(located(&[(name, Value::from(value))]), Some(plain));
        }
        for time in [Value::from((LAST_SECOND + 1, 0u64)), Value::from((1u64, 1_000_000u64)), Value::from((1i64, 0i64)), Value::from(1u64)] {
            assert_eq!(located(&[("Timestamp", time)]), Some(plain));
        }
        assert_eq!(located(&[("Speed", Value::from("fast"))]), Some(plain));
    }

    #[test]
    fn an_allowed_request_returns_one_place_and_closes_the_session() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let expected = begin_and_start(&mut manager, 1, now);
        assert_eq!(manager.next_deadline(), None);
        assert_eq!(manager.on_response(&expected, 0, now), Some(Vec::new()));
        assert_eq!(manager.next_deadline(), Some(now + TIMEOUT));
        let place = sample_place();
        assert_eq!(
            manager.on_location("s", place, Some(RECEIVED)),
            vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Success { id: 1, place })]
        );
        assert_eq!(manager.on_location("s", place, Some(RECEIVED)), Vec::new());
        assert_idle(&manager);
    }

    #[test]
    fn street_accuracy_is_asked_for() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let actions = manager.start(1, 4, now);
        assert!(matches!(actions.as_slice(), [Action::CreateSession { id: 1, accuracy: 4, .. }]));
    }

    #[test]
    fn unknown_values_are_left_out_and_broken_places_are_skipped() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let _expected = begin_and_start(&mut manager, 1, now);
        let broken = [
            message(&[("Latitude", Value::from(91.0)), ("Longitude", Value::from(0.0)), ("Accuracy", Value::from(1.0))]),
            message(&[("Latitude", Value::from(1.0)), ("Accuracy", Value::from(1.0))]),
            message(&[("Latitude", Value::from(1.0)), ("Longitude", Value::from(1.0))]),
            message(&[("Latitude", Value::from(1.0)), ("Longitude", Value::from(1.0)), ("Accuracy", Value::from(-1.0))]),
        ];
        for msg in &broken {
            assert_eq!(update(msg), None);
        }
        assert_eq!(manager.requests.len(), 1);
        let raw = message(&[
            ("Latitude", Value::from(1.0)),
            ("Longitude", Value::from(2.0)),
            ("Altitude", Value::from(UNKNOWN_ALTITUDE)),
            ("Accuracy", Value::from(3.0)),
            ("Speed", Value::from(-1.0)),
            ("Heading", Value::from(-1.0)),
            ("Timestamp", Value::from((u64::MAX, u64::MAX))),
        ]);
        let (_, parsed) = update(&raw).unwrap();
        let actions = manager.on_location("s", parsed, Some(RECEIVED));
        let expected_place = LoomLocation {
            latitude: 1.0,
            longitude: 2.0,
            accuracy: 3.0,
            altitude: LoomReading::default(),
            speed: LoomReading::default(),
            heading: LoomReading::default(),
            seconds: RECEIVED.0,
            microseconds: RECEIVED.1,
            dated: true,
        };
        assert_eq!(actions, vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Success { id: 1, place: expected_place })]);
        assert_idle(&manager);

        let _expected = begin_and_start(&mut manager, 2, now);
        let future = LoomLocation { seconds: RECEIVED.0 + 60, microseconds: 999_999, dated: true, ..sample_place() };
        let actions = manager.on_location("s", future, Some(RECEIVED));
        let clamped = LoomLocation { seconds: RECEIVED.0, microseconds: RECEIVED.1, dated: true, ..sample_place() };
        assert_eq!(actions, vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Success { id: 2, place: clamped })]);
    }

    #[test]
    fn every_refusal_has_its_reason() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let _ = manager.start(1, 3, now);
        assert_eq!(manager.create_replied(1, None, SENDER, now), vec![Action::Finish(Outcome::Disabled(1))]);
        assert_idle(&manager);

        let mut closes = 0usize;
        for (index, (code, expected_outcome)) in [
            (1u32, Outcome::Denied(2)),
            (2u32, Outcome::Unavailable(3)),
            (7u32, Outcome::Unavailable(4)),
        ]
        .into_iter()
        .enumerate()
        {
            let id = index as u32 + 2;
            let expected = begin_and_start(&mut manager, id, now);
            let actions = manager.on_response(&expected, code, now).unwrap();
            assert_eq!(actions, vec![Action::CloseSession("s".into()), Action::Finish(expected_outcome)]);
            closes += 1;
            assert_idle(&manager);
        }

        let _expected = open_session(&mut manager, 5, 3, now);
        assert_eq!(manager.start_replied(5, None), vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(5))]);
        closes += 1;
        assert_eq!(closes, 4);
        assert_idle(&manager);
    }

    #[test]
    fn an_older_portal_may_answer_on_another_handle() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let expected = open_session(&mut manager, 1, 3, now);
        assert_eq!(manager.start_replied(1, Some("/other".into())), Vec::new());
        assert_eq!(manager.on_response(&expected, 0, now), None);
        assert_eq!(manager.next_deadline(), None);
        assert_eq!(manager.on_response(&expected, 1, now), None);
        assert_eq!(manager.requests.len(), 1);
        assert_eq!(manager.on_response("/other", 2, now), Some(vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(1))]));
        assert_idle(&manager);
    }

    #[test]
    fn only_the_new_handle_can_answer_during_the_switch() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let expected = open_session(&mut manager, 1, 3, now);
        assert_eq!(manager.start_replied(1, Some("/other".into())), Vec::new());
        assert_eq!(manager.on_response(&expected, 2, now), None);
        assert_eq!(manager.on_response("/other", 1, now), Some(vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Denied(1))]));
        assert_idle(&manager);
    }

    #[test]
    fn permission_during_subscription_starts_only_the_fix_timer() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let expected = open_session(&mut manager, 1, 3, t0);
        let t1 = t0 + Duration::from_secs(1);
        assert_eq!(manager.on_response(&expected, 0, t1), Some(Vec::new()));
        assert_eq!(manager.next_deadline(), Some(t1 + TIMEOUT));
        assert_eq!(manager.expire(t0 + TIMEOUT), Vec::new());
        assert_eq!(manager.expire(t1 + TIMEOUT), vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(1))]);
        assert_idle(&manager);
    }

    #[test]
    fn an_answer_before_the_start_reply_is_enough() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let expected = open_session(&mut manager, 1, 3, now);
        assert_eq!(manager.on_response(&expected, 1, now), Some(vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Denied(1))]));
        assert_eq!(manager.start_replied(1, Some(expected)), Vec::new());
        assert_idle(&manager);
    }

    #[test]
    fn missing_create_session_reply_times_out_and_closes_a_late_session() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let _ = manager.start(1, 3, t0);
        assert_eq!(manager.next_deadline(), Some(t0 + TIMEOUT));
        assert_eq!(manager.expire(t0 + TIMEOUT), vec![Action::Finish(Outcome::Unavailable(1))]);
        assert_idle(&manager);
        assert_eq!(manager.create_replied(1, Some("late".into()), SENDER, t0 + TIMEOUT), vec![Action::CloseSession("late".into())]);
        assert_idle(&manager);
    }

    #[test]
    fn missing_start_reply_times_out_and_closes_the_session() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let expected = open_session(&mut manager, 1, 3, t0);
        assert_eq!(manager.next_deadline(), Some(t0 + TIMEOUT));
        assert_eq!(manager.expire(t0 + TIMEOUT), vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(1))]);
        assert_idle(&manager);
        assert_eq!(manager.start_replied(1, Some(expected)), Vec::new());
        assert_idle(&manager);
    }

    #[test]
    fn transport_timers_do_not_end_the_permission_dialog_or_an_allowed_request() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let _ = manager.start(1, 3, t0);
        let t1 = t0 + Duration::from_secs(1);
        let actions = manager.create_replied(1, Some("s".into()), SENDER, t1);
        let expected = match actions.as_slice() {
            [Action::Start { token, .. }] => request_handle(SENDER, token),
            other => panic!("unexpected actions: {other:?}"),
        };
        assert_eq!(manager.timeout_create(1), Vec::new());
        assert_eq!(manager.start_replied(1, Some(expected.clone())), Vec::new());
        assert_eq!(manager.start_replied(1, Some("/late".into())), Vec::new());
        assert_eq!(manager.timeout_start(1), Vec::new());
        assert_eq!(manager.next_deadline(), None);
        assert_eq!(manager.expire(t0 + Duration::from_secs(120)), Vec::new());
        let t2 = t0 + Duration::from_secs(120);
        assert_eq!(manager.on_response(&expected, 0, t2), Some(Vec::new()));
        assert_eq!(manager.next_deadline(), Some(t2 + TIMEOUT));
        let place = sample_place();
        assert_eq!(
            manager.on_location("s", place, Some(RECEIVED)),
            vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Success { id: 1, place })]
        );
        assert_idle(&manager);
    }

    #[test]
    fn permission_before_the_start_reply_ends_the_transport_timer() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let expected = open_session(&mut manager, 1, 3, t0);
        let t1 = t0 + Duration::from_secs(5);
        assert_eq!(manager.on_response(&expected, 0, t1), Some(Vec::new()));
        assert_eq!(manager.on_response(&expected, 0, t1), None);
        assert_eq!(manager.on_response(&expected, 1, t1), None);
        assert_eq!(manager.start_replied(1, None), Vec::new());
        assert_eq!(manager.timeout_start(1), Vec::new());
        assert_eq!(manager.expire(t0 + TIMEOUT), Vec::new());
        assert_eq!(manager.next_deadline(), Some(t1 + TIMEOUT));
        assert_eq!(manager.expire(t1 + TIMEOUT), vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(1))]);
        assert_idle(&manager);
    }

    #[test]
    fn a_place_that_never_comes_ends_with_the_timeout() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let expected = begin_and_start(&mut manager, 1, t0);
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(manager.on_response(&expected, 0, t1), Some(Vec::new()));
        assert_eq!(manager.expire(t1 + TIMEOUT), vec![Action::CloseSession("s".into()), Action::Finish(Outcome::Unavailable(1))]);
        assert_idle(&manager);
    }

    #[test]
    fn a_closed_session_or_a_lost_service_ends_the_request() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let _expected = begin_and_start(&mut manager, 1, now);
        assert_eq!(manager.on_session_closed("s"), Some(vec![Action::Finish(Outcome::Unavailable(1))]));
        assert_idle(&manager);

        let _ = manager.start(2, 3, now);
        assert_eq!(manager.service_lost(), vec![Action::Finish(Outcome::Unavailable(2))]);
        assert_eq!(manager.create_replied(2, Some("late".into()), SENDER, now), vec![Action::CloseSession("late".into())]);
        assert_idle(&manager);
    }

    #[test]
    fn cancelling_can_release_a_pending_session_reply() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let _ = manager.start(1, 4, now);
        assert_eq!(manager.cancel(1), Vec::new());
        assert_idle(&manager);
        assert_eq!(manager.create_replied(1, Some("/late".into()), SENDER, now), vec![Action::CloseSession("/late".into())]);
        assert_idle(&manager);
    }

    #[test]
    fn cancelling_stops_at_every_stage() {
        let mut manager = Manager::default();
        let t0 = Instant::now();
        let _ = manager.start(1, 3, t0);
        assert_eq!(manager.cancel(1), Vec::new());
        assert_eq!(manager.timeout_create(1), Vec::new());
        assert_eq!(manager.create_replied(1, Some("early".into()), SENDER, t0), vec![Action::CloseSession("early".into())]);
        assert_idle(&manager);

        let _expected = begin_and_start(&mut manager, 2, t0);
        assert_eq!(manager.cancel(2), vec![Action::CloseSession("s".into())]);
        assert_eq!(manager.on_location("s", sample_place(), Some(RECEIVED)), Vec::new());
        assert_idle(&manager);

        let expected = begin_and_start(&mut manager, 3, t0);
        assert_eq!(manager.on_response(&expected, 0, t0), Some(Vec::new()));
        assert_eq!(manager.cancel(3), vec![Action::CloseSession("s".into())]);
        assert_eq!(manager.expire(t0 + TIMEOUT * 2), Vec::new());
        assert_idle(&manager);
    }

    #[test]
    fn a_cancelled_request_is_not_delivered_later() {
        let mut manager = Manager::default();
        let now = Instant::now();
        let _ = manager.start(1, 4, now);
        assert_eq!(manager.cancel(1), Vec::new());
        assert_eq!(manager.create_replied(1, None, SENDER, now), Vec::new());
        assert_idle(&manager);
    }
}
