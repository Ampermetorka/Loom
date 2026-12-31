use safer_ffi::prelude::*;
#[cfg(target_os = "linux")]
use std::sync::Condvar;
use std::{
    collections::BTreeSet,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
mod layout;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod nodes;
#[cfg(all(target_os = "linux", feature = "pipewire-camera"))]
mod remote;
#[cfg(target_os = "windows")]
mod screen_share;
#[cfg(target_os = "linux")]
mod screen_share_x11;
#[cfg(target_os = "linux")]
mod v4l;
#[cfg(target_os = "windows")]
mod windows;

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LoomCameraFrame {
    width: u32,
    height: u32,
    turn: u32,
    bt601: bool,
    full: bool,
    time: i64,
}

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LoomScreenShare {
    window: u64,
    device: u32,
    width: u32,
    height: u32,
    frames_per_second: f64,
    cursor: bool,
}

#[derive(Clone, Copy)]
struct Camera {
    id: u32,
    #[cfg(target_os = "linux")]
    node: u32,
    frame: extern "C" fn(u32, LoomCameraFrame, c_slice::Raw<u8>),
    finish: extern "C" fn(u32, u32),
    #[cfg(target_os = "linux")]
    epoch: Instant,
}

#[cfg(target_os = "linux")]
pub(super) fn cameras(root: &std::path::Path) -> Vec<(String, String)> {
    nodes::list(root).into_iter().map(|(_, device, name)| (device, name)).collect()
}

const ACCESS: u32 = 1;
const REMOVED: u32 = 2;
const FAILED: u32 = 3;
const WAIT: Duration = Duration::from_millis(100);
const STALL: Duration = Duration::from_secs(5);

static WANTED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
#[cfg(target_os = "linux")]
static STOPPED: Condvar = Condvar::new();

fn wanted() -> MutexGuard<'static, BTreeSet<u32>> {
    WANTED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Camera {
    fn active(&self) -> bool {
        wanted().contains(&self.id)
    }

    fn start(self, work: impl FnOnce() -> u32 + Send + 'static) -> bool {
        wanted().insert(self.id);
        thread::Builder::new().spawn(move || self.end(work())).is_ok()
    }

    fn send(&self, frame: LoomCameraFrame, planes: &[u8]) {
        if self.active() {
            (self.frame)(self.id, frame, c_slice::Ref::from(planes).into());
        }
    }

    #[cfg(target_os = "linux")]
    fn wait_until(&self, next: Instant) {
        let left = next.saturating_duration_since(Instant::now());
        drop(STOPPED.wait_timeout_while(wanted(), left, |wanted| wanted.contains(&self.id)));
    }

    fn end(&self, failure: u32) {
        if wanted().remove(&self.id) && failure != 0 {
            (self.finish)(self.id, failure);
        }
    }
}

#[ffi_export]
pub fn loom_camera_stop(id: u32) {
    wanted().remove(&id);
    #[cfg(target_os = "linux")]
    STOPPED.notify_all();
}

#[ffi_export]
pub fn loom_screen_share_start(
    id: u32,
    share: LoomScreenShare,
    frame: extern "C" fn(u32, LoomCameraFrame, c_slice::Raw<u8>),
    finish: extern "C" fn(u32, u32),
) -> bool {
    let stream = Camera {
        id,
        #[cfg(target_os = "linux")]
        node: 0,
        frame,
        finish,
        #[cfg(target_os = "linux")]
        epoch: Instant::now(),
    };
    stream.start(move || share.run(stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    static SEEN: Mutex<Vec<(u32, &str, u32)>> = Mutex::new(Vec::new());

    extern "C" fn frame(id: u32, frame: LoomCameraFrame, planes: c_slice::Raw<u8>) {
        SEEN.lock().unwrap().push((id, "frame", frame.width * 100 + planes.len as u32));
    }

    extern "C" fn finish(id: u32, failure: u32) {
        loom_camera_stop(id);
        SEEN.lock().unwrap().push((id, "end", failure));
    }

    fn camera(id: u32) -> Camera {
        Camera {
            id,
            #[cfg(target_os = "linux")]
            node: 0,
            frame,
            finish,
            #[cfg(target_os = "linux")]
            epoch: Instant::now(),
        }
    }

    fn run(id: u32, is_stopped: bool, failure: u32) -> Vec<(u32, &'static str, u32)> {
        let camera = camera(id);
        let (resume, waiting) = mpsc::channel();
        let (ended, end) = mpsc::channel::<()>();
        assert!(camera.start(move || {
            let _ended = ended;
            let shown = LoomCameraFrame { width: 2, ..Default::default() };
            camera.send(shown, &[1, 2, 3]);
            waiting.recv().unwrap();
            assert_ne!(camera.active(), is_stopped);
            camera.send(shown, &[1, 2, 3, 4]);
            failure
        }));
        while !SEEN.lock().unwrap().iter().any(|seen| seen.0 == id) {
            thread::yield_now();
        }
        if is_stopped {
            loom_camera_stop(id);
        }
        resume.send(()).unwrap();
        assert!(end.recv().is_err());
        while camera.active() {
            thread::yield_now();
        }
        thread::sleep(WAIT);
        SEEN.lock().unwrap().extract_if(.., |seen| seen.0 == id).collect()
    }

    #[test]
    fn a_stream_sends_its_frames_and_its_failure_until_it_is_stopped() {
        assert_eq!(run(u32::MAX, false, REMOVED), [(u32::MAX, "frame", 203), (u32::MAX, "frame", 204), (u32::MAX, "end", REMOVED)]);
        assert_eq!(run(u32::MAX - 1, true, REMOVED), [(u32::MAX - 1, "frame", 203)]);
        assert_eq!(run(u32::MAX - 2, false, 0), [(u32::MAX - 2, "frame", 203), (u32::MAX - 2, "frame", 204)]);
    }
}
