use super::audio::lock;
use loom_win32_shell::{proxy, registry::RegistryWatch};
use safer_ffi::prelude::*;
use std::sync::Mutex;

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

static WATCH: Mutex<Option<RegistryWatch>> = Mutex::new(None);

fn owned(text: String) -> char_p::Box {
    char_p::Box::try_from(text).unwrap_or_else(|_| c"".to_owned().into())
}

#[ffi_export]
pub fn loom_proxy_settings(id: u32, found: extern "C" fn(u32, bool, char_p::Raw, char_p::Raw, char_p::Raw)) {
    let settings = proxy::settings();
    let [script, proxy, bypass] = [settings.script, settings.proxy, settings.bypass].map(owned);
    found(id, settings.detects, script.as_ref().into(), proxy.as_ref().into(), bypass.as_ref().into());
}

#[ffi_export]
pub fn loom_proxy_automatic(id: u32, url: char_p::Ref<'_>, detects: bool, script: char_p::Ref<'_>, found: extern "C" fn(u32, char_p::Raw)) {
    if let Some(proxy) = proxy::automatic(url.to_str(), detects, script.to_str()) {
        found(id, owned(proxy).as_ref().into());
    }
}

#[ffi_export]
pub fn loom_proxy_observe(changed: Option<extern "C" fn()>) {
    let watch = changed.and_then(|changed| RegistryWatch::new(SETTINGS, move || changed()).ok());
    let previous = std::mem::replace(&mut *lock(&WATCH), watch);
    drop(previous);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn the_settings_are_told_once_and_the_watch_reports_when_it_starts() {
        static TOLD: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        static NOTICES: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);
        extern "C" fn told(id: u32, _: bool, _: char_p::Raw, _: char_p::Raw, _: char_p::Raw) {
            lock(&TOLD).push(id);
        }
        extern "C" fn changed() {
            if let Some(send) = &*lock(&NOTICES) {
                let _ = send.send(());
            }
        }
        loom_proxy_settings(7, told);
        assert_eq!(*lock(&TOLD), [7]);
        let (send, notices) = mpsc::channel();
        *lock(&NOTICES) = Some(send);
        for _ in 0..2 {
            loom_proxy_observe(Some(changed));
            assert!(notices.recv_timeout(Duration::from_secs(10)).is_ok());
        }
        loom_proxy_observe(None);
        assert!(lock(&WATCH).is_none());
    }
}
