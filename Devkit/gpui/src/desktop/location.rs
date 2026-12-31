use super::audio::lock;
use safer_ffi::prelude::*;
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::{
    Devices::Geolocation::{GeolocationAccessStatus, Geolocator, Geoposition},
    Foundation::{IReference, PropertyValue, TimeSpan},
    Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus,
    Win32::Foundation::E_ACCESSDENIED,
    core::{Interface, Result},
};
use windows_future::IAsyncOperation;

type Located = extern "C" fn(u32, LoomPlace);

const TIMEOUT: Duration = Duration::from_secs(30);
const MAXIMUM_AGE: Duration = Duration::from_secs(60);
const TICKS_PER_SECOND: f64 = 10_000_000.;
const FROM_1601_TO_1970: f64 = 11_644_473_600.;

static SEARCHES: LazyLock<Mutex<HashMap<u32, Sender<Answer>>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Failure {
    Denied = 1,
    Restricted = 3,
    Unavailable = 4,
}

enum Answer {
    Access(GeolocationAccessStatus),
    Place(Result<LoomPlace>),
    Cancelled,
}

/// What Windows doesn't know is NaN. `failure` is zero when there is a place.
#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LoomPlace {
    failure: u32,
    latitude: f64,
    longitude: f64,
    accuracy: f64,
    altitude: f64,
    altitude_accuracy: f64,
    heading: f64,
    speed: f64,
    time: f64,
}

impl LoomPlace {
    fn failed(failure: Failure) -> Self {
        let unknown = f64::NAN;
        Self {
            failure: failure as u32,
            latitude: unknown,
            longitude: unknown,
            accuracy: unknown,
            altitude: unknown,
            altitude_accuracy: unknown,
            heading: unknown,
            speed: unknown,
            time: unknown,
        }
    }

    fn read(position: &Geoposition) -> Result<Self> {
        let place = position.Coordinate()?;
        let point = place.Point()?.Position()?;
        let altitude_accuracy = known(place.AltitudeAccuracy());
        Ok(Self {
            failure: 0,
            latitude: point.Latitude,
            longitude: point.Longitude,
            accuracy: place.Accuracy()?,
            altitude: altitude(point.Altitude, altitude_accuracy),
            altitude_accuracy,
            heading: known(place.Heading()),
            speed: known(place.Speed()),
            time: measured(place.Timestamp()?.UniversalTime, now()),
        })
    }
}

fn known(value: Result<IReference<f64>>) -> f64 {
    value.and_then(|value| value.Value()).unwrap_or(f64::NAN)
}

fn altitude(value: f64, accuracy: f64) -> f64 {
    if accuracy.is_finite() && accuracy >= 0. { value } else { f64::NAN }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

fn measured(ticks: i64, received: f64) -> f64 {
    if ticks > 0 { (ticks as f64 / TICKS_PER_SECOND - FROM_1601_TO_1970).min(received) } else { received }
}

fn refusal(access: Result<AppCapabilityAccessStatus>) -> Failure {
    if access.is_ok_and(|access| access == AppCapabilityAccessStatus::DeniedBySystem) { Failure::Restricted } else { Failure::Denied }
}

fn refused() -> Failure {
    refusal(super::capabilities::capability("location").and_then(|it| it.CheckAccess()))
}

fn span(time: Duration) -> TimeSpan {
    TimeSpan { Duration: (time.as_secs_f64() * TICKS_PER_SECOND) as i64 }
}

fn search(meters: u32, answers: Sender<Answer>) -> Result<IAsyncOperation<Geoposition>> {
    let locator = Geolocator::new()?;
    locator.SetDesiredAccuracyInMeters(&PropertyValue::CreateUInt32(meters)?.cast::<IReference<u32>>()?)?;
    let operation = locator.GetGeopositionAsyncWithAgeAndTimeout(span(MAXIMUM_AGE), span(TIMEOUT))?;
    operation.when(move |position| _ = answers.send(Answer::Place(position.and_then(|position| LoomPlace::read(&position)))))?;
    Ok(operation)
}

fn outcome<S>(
    answers: &Receiver<Answer>,
    patience: Duration,
    start: impl FnOnce() -> Result<S>,
    refused: impl FnOnce() -> Failure,
    stop: impl FnOnce(S),
) -> Option<LoomPlace> {
    match answers.recv() {
        Ok(Answer::Access(GeolocationAccessStatus::Allowed)) => {}
        Ok(Answer::Access(GeolocationAccessStatus::Denied)) => return Some(LoomPlace::failed(refused())),
        Ok(Answer::Cancelled) | Err(_) => return None,
        Ok(_) => return Some(LoomPlace::failed(Failure::Unavailable)),
    }
    let (answer, started) = match start() {
        Ok(started) => (answers.recv_timeout(patience), Some(started)),
        Err(error) => (Ok(Answer::Place(Err(error))), None),
    };
    if let Some(started) = started {
        stop(started);
    }
    match answer {
        Ok(Answer::Place(Ok(place))) => Some(place),
        Ok(Answer::Place(Err(error))) if error.code() == E_ACCESSDENIED => Some(LoomPlace::failed(refused())),
        Ok(Answer::Cancelled) => None,
        _ => Some(LoomPlace::failed(Failure::Unavailable)),
    }
}

fn finish(id: u32, place: Option<LoomPlace>, reply: Located) {
    let waiting = lock(&SEARCHES).remove(&id).is_some();
    if let Some(place) = place.filter(|_| waiting) {
        reply(id, place);
    }
}

#[ffi_export]
pub fn loom_location_find(id: u32, meters: u32, reply: Located) {
    let (send, answers) = mpsc::channel();
    lock(&SEARCHES).insert(id, send.clone());
    let access = send.clone();
    let asked = Geolocator::RequestAccessAsync()
        .and_then(|answer| answer.when(move |status| _ = access.send(Answer::Access(status.unwrap_or_default()))));
    if asked.is_err() {
        let _ = send.send(Answer::Access(GeolocationAccessStatus::Unspecified));
    }
    let find = move || {
        let place = outcome(&answers, TIMEOUT, || search(meters, send), refused, |operation| _ = operation.Cancel());
        finish(id, place, reply);
    };
    if thread::Builder::new().name("loom-location".into()).spawn(find).is_err() {
        finish(id, Some(LoomPlace::failed(Failure::Unavailable)), reply);
    }
}

#[ffi_export]
pub fn loom_location_cancel(id: u32) {
    let search = lock(&SEARCHES).remove(&id);
    if let Some(search) = search {
        let _ = search.send(Answer::Cancelled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use windows::core::{Error, HRESULT};

    const SOON: Duration = Duration::from_millis(20);
    const ALLOWED: Answer = Answer::Access(GeolocationAccessStatus::Allowed);

    fn place() -> LoomPlace {
        LoomPlace { failure: 0, latitude: 50.45, longitude: 30.52, accuracy: 25., altitude: 120., altitude_accuracy: 8., heading: 90., speed: 1.5, time: 1000.5 }
    }

    fn error(code: u32) -> Error {
        HRESULT::from_win32(code).into()
    }

    fn run(given: Vec<Answer>, start: Result<()>) -> (Option<u32>, usize, usize) {
        let (send, answers) = mpsc::channel();
        for answer in given {
            send.send(answer).unwrap();
        }
        let (started, stopped) = (Cell::new(0), Cell::new(0));
        let begin = || {
            started.set(started.get() + 1);
            start
        };
        let place = outcome(&answers, SOON, begin, || Failure::Restricted, |()| stopped.set(stopped.get() + 1));
        (place.map(|place| place.failure), started.get(), stopped.get())
    }

    #[test]
    fn an_allowed_search_returns_one_place_and_stops() {
        assert_eq!(run(vec![ALLOWED, Answer::Place(Ok(place())), Answer::Place(Ok(place()))], Ok(())), (Some(0), 1, 1));
    }

    #[test]
    fn a_search_without_access_never_starts() {
        for (status, failure) in [(GeolocationAccessStatus::Denied, 3), (GeolocationAccessStatus::Unspecified, 4), (GeolocationAccessStatus(7), 4)] {
            assert_eq!(run(vec![Answer::Access(status), Answer::Place(Ok(place()))], Ok(())), (Some(failure), 0, 0));
        }
    }

    #[test]
    fn a_failed_search_tells_a_refusal_from_other_errors() {
        for (code, failure) in [(5, 3), (1460, 4)] {
            assert_eq!(run(vec![ALLOWED, Answer::Place(Err(error(code)))], Ok(())), (Some(failure), 1, 1));
            assert_eq!(run(vec![ALLOWED], Err(error(code))), (Some(failure), 1, 0));
        }
    }

    #[test]
    fn a_place_that_never_comes_ends_with_the_timeout() {
        assert_eq!(run(vec![ALLOWED], Ok(())), (Some(4), 1, 1));
    }

    #[test]
    fn a_cancelled_search_is_silent_at_every_stage() {
        assert_eq!(run(vec![Answer::Cancelled, ALLOWED], Ok(())), (None, 0, 0));
        assert_eq!(run(vec![ALLOWED, Answer::Cancelled, Answer::Place(Ok(place()))], Ok(())), (None, 1, 1));
    }

    #[test]
    fn only_a_policy_of_the_system_is_a_restriction() {
        let refused = [
            Ok(AppCapabilityAccessStatus::DeniedBySystem),
            Ok(AppCapabilityAccessStatus::NotDeclaredByApp),
            Ok(AppCapabilityAccessStatus::DeniedByUser),
            Err(error(5)),
        ];
        assert_eq!(refused.map(refusal), [Failure::Restricted, Failure::Denied, Failure::Denied, Failure::Denied]);
    }

    #[test]
    fn a_place_keeps_only_what_windows_measured() {
        assert_eq!(altitude(120., 8.), 120.);
        assert!([f64::NAN, -1., f64::INFINITY].iter().all(|accuracy| altitude(120., *accuracy).is_nan()));
        assert!(known(Err(error(5))).is_nan());
        assert_eq!(measured(116_444_736_000_000_000 + 10_005_000_000, 5000.), 1000.5);
        assert_eq!([measured(i64::MAX, 5000.), measured(0, 5000.), measured(-1, 5000.)], [5000.; 3]);
        assert_eq!((span(MAXIMUM_AGE).Duration, span(TIMEOUT).Duration), (600_000_000, 300_000_000));
    }

    #[test]
    #[ignore = "asks the location service of this computer"]
    fn a_search_ends_once_and_a_cancelled_one_stays_silent() {
        static ANSWERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        extern "C" fn located(id: u32, _: LoomPlace) {
            lock(&ANSWERS).push(id);
        }
        loom_location_find(1, 3000, located);
        loom_location_find(2, 3000, located);
        loom_location_cancel(2);
        let end = std::time::Instant::now() + TIMEOUT * 4;
        while lock(&ANSWERS).is_empty() && std::time::Instant::now() < end {
            thread::sleep(SOON);
        }
        thread::sleep(Duration::from_secs(1));
        assert_eq!(*lock(&ANSWERS), [1]);
        assert!(lock(&SEARCHES).is_empty());
    }
}
