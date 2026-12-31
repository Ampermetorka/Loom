use std::{
    ffi::c_void,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null_mut, with_exposed_provenance_mut},
    sync::{Arc, OnceLock},
    thread::Builder,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::{
            Memory::{
                CreateMemoryResourceNotification, HighMemoryResourceNotification,
                LowMemoryResourceNotification,
            },
            Power::{
                DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, HPOWERNOTIFY,
                PowerSettingRegisterNotification, PowerSettingUnregisterNotification,
                SYSTEM_POWER_STATUS,
            },
            SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING},
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject},
        },
        UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK,
    },
    core::{GUID, Result},
};

const PAUSE: u32 = 10_000;
const SETTINGS: [GUID; 2] = [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING];

type Changed = extern "C" fn();

static RECIPIENT: OnceLock<usize> = OnceLock::new();
static POWER_CHANGED: OnceLock<Changed> = OnceLock::new();

extern "system" fn power_changed(_: *const c_void, _: u32, _: *const c_void) -> u32 {
    if let Some(changed) = POWER_CHANGED.get() {
        changed();
    }
    0
}

pub struct PowerWatch(Vec<HPOWERNOTIFY>);

impl PowerWatch {
    pub fn new(changed: Changed) -> Self {
        POWER_CHANGED.get_or_init(|| changed);
        let recipient = *RECIPIENT.get_or_init(|| {
            let parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(power_changed),
                Context: null_mut(),
            };
            Box::into_raw(Box::new(parameters)).expose_provenance()
        });
        let recipient = HANDLE(with_exposed_provenance_mut(recipient));
        let register = |setting: &GUID| {
            let mut handle = null_mut();
            let error = unsafe {
                PowerSettingRegisterNotification(
                    setting,
                    DEVICE_NOTIFY_CALLBACK,
                    recipient,
                    &mut handle,
                )
            };
            error.is_ok().then_some(HPOWERNOTIFY(handle as isize))
        };
        Self(SETTINGS.iter().filter_map(register).collect())
    }
}

impl Drop for PowerWatch {
    fn drop(&mut self) {
        for handle in &self.0 {
            let _ = unsafe { PowerSettingUnregisterNotification(*handle) };
        }
    }
}

pub fn battery() -> Option<(u8, u8)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    Some((status.BatteryFlag, status.BatteryLifePercent))
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn memory(low: bool) -> Result<OwnedHandle> {
    let level = if low {
        LowMemoryResourceNotification
    } else {
        HighMemoryResourceNotification
    };
    unsafe {
        Ok(OwnedHandle::from_raw_handle(
            CreateMemoryResourceNotification(level)?.0,
        ))
    }
}

fn reached(level: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(raw(level), 0) == WAIT_OBJECT_0 }
}

pub struct MemoryWatch(Arc<OwnedHandle>);

impl MemoryWatch {
    pub fn new(low: bool, mut read: impl FnMut(bool) + Send + 'static) -> Result<Self> {
        let level = memory(low)?;
        let stop = Arc::new(unsafe {
            OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None)?.0)
        });
        let stopped = stop.clone();
        let watch = move || {
            loop {
                let lasts = reached(&level);
                read(lasts);
                let handles = [raw(&stopped), raw(&level)];
                let awaited = if lasts { &handles[..1] } else { &handles[..] };
                let woken = unsafe { WaitForMultipleObjects(awaited, false, PAUSE) };
                if woken != WAIT_TIMEOUT && woken != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                    break;
                }
            }
        };
        Builder::new().name("loom-memory".into()).spawn(watch)?;
        Ok(Self(stop))
    }
}

impl Drop for MemoryWatch {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(raw(&self.0)) };
    }
}
