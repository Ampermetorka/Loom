use windows::{
    Win32::{
        Globalization::{U_ZERO_ERROR, ucal_getTimeZoneIDForWindowsID},
        System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation},
    },
    core::PCSTR,
};

const STANDARD: u32 = 1;
const DAYLIGHT: u32 = 2;

#[derive(Debug, PartialEq)]
pub struct Zone {
    pub name: Option<String>,
    pub minutes: i32,
    pub ignores_daylight: bool,
}

fn name(key: &[u16]) -> Option<String> {
    let length = key.iter().position(|unit| *unit == 0).unwrap_or(key.len());
    let mut units = [0; 128];
    let mut status = U_ZERO_ERROR;
    let count = unsafe {
        ucal_getTimeZoneIDForWindowsID(
            key.as_ptr(),
            length as i32,
            PCSTR::null(),
            units.as_mut_ptr(),
            units.len() as i32,
            &mut status,
        )
    };
    let count = usize::try_from(count).ok().filter(|count| *count > 0)?;
    (status == U_ZERO_ERROR).then(|| String::from_utf16_lossy(&units[..count]))
}

pub fn zone() -> Option<Zone> {
    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    let season = match unsafe { GetDynamicTimeZoneInformation(&mut zone) } {
        0 => 0,
        STANDARD => zone.StandardBias,
        DAYLIGHT => zone.DaylightBias,
        _ => return None,
    };
    Some(Zone {
        name: name(&zone.TimeZoneKeyName),
        minutes: -(zone.Bias + season),
        ignores_daylight: zone.DynamicDaylightTimeDisabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_windows_become_known_names() {
        let cases = [
            ("W. Europe Standard Time", Some("Europe/Berlin")),
            ("Eastern Standard Time", Some("America/New_York")),
            ("Russian Standard Time", Some("Europe/Moscow")),
            ("UTC", Some("Etc/UTC")),
            ("RTZ 2 (зима)", None),
            ("", None),
        ];
        for (key, found) in cases {
            let units: Vec<u16> = key.encode_utf16().chain([0, 65]).collect();
            assert_eq!(name(&units).as_deref(), found, "{key}");
        }
    }

    #[test]
    fn this_computer_has_a_zone() {
        let zone = zone().unwrap();
        assert!(zone.name.is_some() && zone.minutes.abs() <= 14 * 60);
    }
}
