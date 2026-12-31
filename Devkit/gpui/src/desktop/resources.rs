use super::audio::lock;
use loom_win32_shell::resources::MemoryWatch;
use safer_ffi::prelude::*;
use std::sync::Mutex;
use winsafe::GlobalMemoryStatusEx;

const CALM: u32 = 0;
const WARNING: u32 = 1;
const CRITICAL: u32 = 2;

static MEMORY: Mutex<Option<MemoryWatch>> = Mutex::new(None);

fn level(low: bool, available: u64, limit: u64) -> Option<u32> {
    let known = low || (limit > 0 && available <= limit);
    known.then_some(if available < limit / 20 {
        CRITICAL
    } else if low || available < limit / 10 {
        WARNING
    } else {
        CALM
    })
}

#[ffi_export]
pub fn loom_memory_observe(changed: extern "C" fn(u32)) {
    let read = move |low| {
        let status = GlobalMemoryStatusEx().ok();
        if let Some(level) = status.and_then(|status| level(low, status.ullAvailPageFile, status.ullTotalPageFile)) {
            changed(level);
        }
    };
    *lock(&MEMORY) = MemoryWatch::new(true, read).ok();
}

#[ffi_export]
pub fn loom_memory_stop() {
    *lock(&MEMORY) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            atomic::{AtomicU32, Ordering::SeqCst},
            mpsc::{RecvTimeoutError, channel},
        },
        thread::sleep,
        time::Duration,
    };

    #[test]
    fn little_memory_has_a_level_and_an_impossible_limit_is_ignored() {
        for (low, available, limit, expected) in [
            (false, 1000, 1000, Some(CALM)),
            (false, 100, 1000, Some(CALM)),
            (false, 99, 1000, Some(WARNING)),
            (false, 50, 1000, Some(WARNING)),
            (false, 49, 1000, Some(CRITICAL)),
            (false, 0, 1000, Some(CRITICAL)),
            (true, 1000, 1000, Some(WARNING)),
            (true, 10, 1000, Some(CRITICAL)),
            (true, 0, 0, Some(WARNING)),
            (false, 0, 0, None),
            (false, 11, 10, None),
            (false, u64::MAX / 11, u64::MAX, Some(WARNING)),
            (false, u64::MAX, u64::MAX, Some(CALM)),
        ] {
            assert_eq!(level(low, available, limit), expected, "{low} {available} {limit}");
        }
    }

    #[test]
    fn the_memory_of_windows_is_read_at_once_and_not_after_the_watch_stops() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        extern "C" fn read(level: u32) {
            assert!(level <= CRITICAL);
            CALLS.fetch_add(1, SeqCst);
        }
        loom_memory_observe(read);
        sleep(Duration::from_secs(1));
        assert_eq!(CALLS.load(SeqCst), 1);
        loom_memory_stop();
        assert!(lock(&MEMORY).is_none());
    }

    #[test]
    fn a_lasting_level_is_read_once_in_a_pause_and_a_stopped_watch_ends_its_thread() {
        let (tell, told) = channel();
        let watch = MemoryWatch::new(false, move |reached| tell.send(reached).unwrap()).unwrap();
        assert!(told.recv_timeout(Duration::from_secs(5)).unwrap());
        assert_eq!(told.recv_timeout(Duration::from_millis(300)), Err(RecvTimeoutError::Timeout));
        drop(watch);
        assert_eq!(told.recv_timeout(Duration::from_secs(5)), Err(RecvTimeoutError::Disconnected));
    }
}
