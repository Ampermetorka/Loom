use super::{ACCESS, Camera, FAILED, LoomCameraFrame, REMOVED, layout, v4l};
use safer_ffi::prelude::*;
use std::{cell::Cell, io::ErrorKind, time::Instant};

thread_local! {
    static PLANES: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

impl Camera {
    pub(super) fn present(
        self,
        layout: layout::Layout,
        pixels: &[layout::Plane<'_>],
        rotation: u32,
        bt601: bool,
        full: bool,
    ) -> bool {
        if !self.active() {
            return false;
        }
        let time = self.epoch.elapsed().as_nanos();
        let Ok(time) = i64::try_from(time) else { return false };
        let Some(planes) = layout.pack(pixels, PLANES.take()) else {
            return false;
        };
        let frame = LoomCameraFrame {
            width: layout.width as u32,
            height: layout.height as u32,
            turn: rotation / 90,
            bt601,
            full,
            time,
        };
        self.send(frame, &planes);
        PLANES.set(planes);
        true
    }

    fn stream(self, direct: bool) -> u32 {
        if !self.active() {
            0
        } else if direct {
            v4l::run(self).map_or_else(|error| cause(error.kind()), |()| 0)
        } else {
            run_portal(self)
        }
    }
}

fn cause(error: ErrorKind) -> u32 {
    match error {
        ErrorKind::PermissionDenied => ACCESS,
        ErrorKind::NotFound | ErrorKind::NotConnected => REMOVED,
        _ => FAILED,
    }
}

#[ffi_export]
pub fn loom_camera_start(
    id: u32,
    node: u32,
    direct: bool,
    frame: extern "C" fn(u32, LoomCameraFrame, c_slice::Raw<u8>),
    finish: extern "C" fn(u32, u32),
) {
    let camera = Camera {
        id,
        node,
        frame,
        finish,
        epoch: Instant::now(),
    };
    if !camera.start(move || camera.stream(direct)) {
        camera.end(FAILED);
    }
}

#[ffi_export]
pub fn loom_camera_pipewire() -> bool {
    cfg!(feature = "pipewire-camera")
}

#[cfg(feature = "pipewire-camera")]
fn run_portal(camera: Camera) -> u32 {
    let Some(remote) = super::super::portal::camera_remote() else {
        return ACCESS;
    };
    super::remote::stream(camera, remote).unwrap_or(FAILED)
}

#[cfg(not(feature = "pipewire-camera"))]
fn run_portal(_: Camera) -> u32 {
    FAILED
}

#[cfg(test)]
mod tests {
    use super::super::{loom_camera_stop, wanted};
    use super::{layout::*, *};
    use std::cell::RefCell;

    type Seen = (u32, u32, u32, bool, bool, usize);

    thread_local! {
        static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn frame(_: u32, frame: LoomCameraFrame, planes: c_slice::Raw<u8>) {
        let LoomCameraFrame { width, height, turn, bt601, full, .. } = frame;
        SEEN.with_borrow_mut(|seen| seen.push((width, height, turn, bt601, full, planes.len)));
    }

    extern "C" fn finish(_: u32, _: u32) {}

    #[test]
    fn a_frame_is_packed_and_sent_only_while_its_stream_is_wanted() {
        let camera = Camera { id: 1_000, node: 0, frame, finish, epoch: Instant::now() };
        let show = |side: usize, rotation: u32, full: bool| {
            let bytes: Vec<u8> = (1..).take(side * side / 2 * 3).collect();
            let layout = Layout { width: side, height: side, packing: Packing::I420 };
            let shown = camera.present(layout, &[Plane { bytes: &bytes, pitch: side }], rotation, !full, full);
            (shown, shown && PLANES.take() == bytes, SEEN.take())
        };
        wanted().insert(camera.id);
        assert_eq!(show(4, 0, false), (true, true, vec![(4, 4, 0, true, false, 24)]));
        assert_eq!(show(2, 270, true), (true, true, vec![(2, 2, 3, false, true, 6)]));
        assert_eq!(show(8, 90, false), (true, true, vec![(8, 8, 1, true, false, 96)]));
        assert!(!camera.present(Layout { width: 3, height: 4, packing: Packing::Nv12 }, &[Plane::default()], 0, true, false));
        loom_camera_stop(camera.id);
        assert_eq!(show(4, 0, false), (false, false, vec![]));
    }

    #[test]
    fn a_failure_keeps_its_cause() {
        assert_eq!(cause(ErrorKind::PermissionDenied), ACCESS);
        assert_eq!([ErrorKind::NotFound, ErrorKind::NotConnected].map(cause), [REMOVED; 2]);
        assert_eq!([ErrorKind::TimedOut, ErrorKind::InvalidData].map(cause), [FAILED; 2]);
    }
}
