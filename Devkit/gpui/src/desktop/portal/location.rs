use safer_ffi::prelude::*;
use std::{collections::HashMap, ops::RangeBounds};
use zbus::{
    message::Message,
    zvariant::{ObjectPath, Value},
};

pub const INTERFACE: &str = "org.freedesktop.portal.Location";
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
}
