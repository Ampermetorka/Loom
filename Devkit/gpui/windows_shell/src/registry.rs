use std::{sync::Arc, thread::Builder};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_EVENT, WAIT_OBJECT_0},
        System::{
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY,
                REG_NOTIFY_CHANGE_LAST_SET, RegNotifyChangeKeyValue, RegOpenKeyExW,
            },
            Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
        },
    },
    core::{HSTRING, Owned, Result},
};

struct Key {
    key: Owned<HKEY>,
    changes: Owned<HANDLE>,
}

unsafe impl Send for Key {}

struct Stop(Owned<HANDLE>);

unsafe impl Send for Stop {}
unsafe impl Sync for Stop {}

pub struct RegistryWatch(Arc<Stop>);

impl RegistryWatch {
    pub fn new(path: &str, changed: impl FnMut() + Send + 'static) -> Result<Self> {
        Self::follow(HKEY_CURRENT_USER, path, changed)
    }

    pub fn of_machine(path: &str, changed: impl FnMut() + Send + 'static) -> Result<Self> {
        Self::follow(HKEY_LOCAL_MACHINE, path, changed)
    }

    fn follow(
        root: HKEY,
        path: &str,
        mut changed: impl FnMut() + Send + 'static,
    ) -> Result<Self> {
        let mut key = HKEY::default();
        let (watched, stop) = unsafe {
            RegOpenKeyExW(
                root,
                &HSTRING::from(path),
                None,
                KEY_NOTIFY,
                &mut key,
            )
            .ok()?;
            let key = Owned::new(key);
            let changes = Owned::new(CreateEventW(None, false, false, None)?);
            let stop = Owned::new(CreateEventW(None, true, false, None)?);
            (Key { key, changes }, Arc::new(Stop(stop)))
        };
        let stopped = stop.clone();
        let watch = move || {
            let watched = watched;
            let armed = || unsafe {
                RegNotifyChangeKeyValue(
                    *watched.key,
                    true,
                    REG_NOTIFY_CHANGE_LAST_SET,
                    Some(*watched.changes),
                    true,
                )
            };
            while armed().is_ok() {
                changed();
                let events = [*stopped.0, *watched.changes];
                if unsafe { WaitForMultipleObjects(&events, false, INFINITE) }
                    != WAIT_EVENT(WAIT_OBJECT_0.0 + 1)
                {
                    break;
                }
            }
        };
        Builder::new().name("loom-registry".into()).spawn(watch)?;
        Ok(Self(stop))
    }
}

impl Drop for RegistryWatch {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(*self.0.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process,
        sync::mpsc::{self, Receiver},
        time::Duration,
    };
    use windows::{
        Win32::System::Registry::{REG_SZ, RegDeleteTreeW, RegSetKeyValueW},
        core::w,
    };

    const LONG: Duration = Duration::from_secs(10);
    const SHORT: Duration = Duration::from_millis(300);

    fn write(path: &str, value: &str) {
        let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let size = (units.len() * 2) as u32;
        let written = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                w!("Value"),
                REG_SZ.0,
                Some(units.as_ptr().cast()),
                size,
            )
        };
        assert!(written.is_ok());
    }

    fn watch(path: &str) -> (Result<RegistryWatch>, Receiver<()>) {
        let (send, notices) = mpsc::channel();
        (RegistryWatch::new(path, move || _ = send.send(())), notices)
    }

    #[test]
    fn a_key_and_the_keys_inside_are_followed_until_the_watch_ends() {
        let path = format!(r"Software\LoomRegistryWatch-{}", process::id());
        write(&path, "first");
        let (watching, notices) = watch(&path);
        assert!(watching.is_ok() && notices.recv_timeout(LONG).is_ok());
        for (place, value) in [(path.clone(), "second"), (format!(r"{path}\Inside"), "third")] {
            write(&place, value);
            assert!(notices.recv_timeout(LONG).is_ok());
        }
        while notices.recv_timeout(SHORT).is_ok() {}
        drop(watching);
        write(&path, "fourth");
        assert!(notices.recv_timeout(LONG).is_err());
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&path)) };
    }

    #[test]
    fn a_missing_key_is_not_followed() {
        assert!(watch(r"Software\LoomRegistryWatch-missing").0.is_err());
    }
}
