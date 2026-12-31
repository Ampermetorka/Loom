use super::{super::portal, ACCESS, Camera, FAILED, LoomCameraFrame, REMOVED, layout, nodes, v4l};
use safer_ffi::prelude::*;
use std::{cell::Cell, io::ErrorKind, path::Path, time::Instant};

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

    fn stream(self, root: &Path, device: &str, remote: bool, shared: impl FnOnce(Camera) -> u32, direct: impl FnOnce(Camera) -> u32) -> u32 {
        if !self.active() {
            return 0;
        }
        match nodes::number(root, device).map(|node| Camera { node, ..self }) {
            None => REMOVED,
            Some(camera) if remote => shared(camera),
            Some(camera) => direct(camera),
        }
    }
}

fn run_direct(camera: Camera) -> u32 {
    v4l::run(camera).map_or_else(|error| cause(error.kind()), |()| 0)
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
    device: char_p::Ref<'_>,
    frame: extern "C" fn(u32, LoomCameraFrame, c_slice::Raw<u8>),
    finish: extern "C" fn(u32, u32),
) {
    let camera = Camera {
        id,
        node: 0,
        frame,
        finish,
        epoch: Instant::now(),
    };
    let device = device.to_str().to_owned();
    let remote = cfg!(feature = "pipewire-camera") && portal::served();
    if !camera.start(move || camera.stream(Path::new("/"), &device, remote, run_portal, run_direct)) {
        camera.end(FAILED);
    }
}

#[cfg(feature = "pipewire-camera")]
fn run_portal(camera: Camera) -> u32 {
    let Some(remote) = portal::camera_remote() else {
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
    use crate::desktop::test_folder::TestFolder;
    use std::{cell::RefCell, fs, sync::mpsc, thread};

    const DEVICE: &str = "sys/devices/pci0000:00/0000:00:14.0/usb1/camera";

    fn opened(camera: Camera, root: &TestFolder, device: &str, remote: bool, answer: u32) -> (u32, Vec<(&'static str, u32)>) {
        let opened = RefCell::new(Vec::new());
        let open = |way| {
            let opened = &opened;
            move |camera: Camera| {
                opened.borrow_mut().push((way, camera.node));
                answer
            }
        };
        let failure = camera.stream(Path::new(&root.path("")), device, remote, open("shared"), open("direct"));
        (failure, opened.into_inner())
    }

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

    #[test]
    fn with_the_portal_the_chosen_node_is_shared_and_a_refusal_is_never_tried_directly() {
        let (root, camera) = (TestFolder::new(), Camera { id: 1_001, node: 0, frame, finish, epoch: Instant::now() });
        nodes::tests::add(&root, 2, "Webcam", DEVICE, 0, None);
        assert_eq!(opened(camera, &root, DEVICE, true, ACCESS), (0, vec![]));
        wanted().insert(camera.id);
        assert_eq!(opened(camera, &root, DEVICE, true, ACCESS), (ACCESS, vec![("shared", 2)]));
        assert_eq!(opened(camera, &root, DEVICE, true, 0), (0, vec![("shared", 2)]));
        assert_eq!(opened(camera, &root, "missing", true, 0), (REMOVED, vec![]));
        loom_camera_stop(camera.id);
    }

    #[test]
    fn without_the_portal_the_node_is_found_at_each_start_and_a_path_is_never_a_camera() {
        let (root, camera) = (TestFolder::new(), Camera { id: 1_002, node: 0, frame, finish, epoch: Instant::now() });
        nodes::tests::add(&root, 3, "Camera", DEVICE, 1, None);
        nodes::tests::add(&root, 8, "Camera", DEVICE, 0, None);
        fs::remove_file(root.path("sys/class/video4linux/video8")).unwrap();
        wanted().insert(camera.id);
        assert_eq!(opened(camera, &root, DEVICE, false, 0), (REMOVED, vec![]));
        nodes::tests::add(&root, 10, "Camera", DEVICE, 0, None);
        assert_eq!(opened(camera, &root, DEVICE, false, 0), (0, vec![("direct", 10)]));
        assert_eq!(opened(camera, &root, "/dev/video10", false, 0), (REMOVED, vec![]));
        loom_camera_stop(camera.id);
    }

    #[test]
    fn a_camera_is_opened_on_its_node_by_the_start_and_closed_by_the_stop() {
        let (root, camera) = (TestFolder::new(), Camera { id: 1_003, node: 0, frame, finish, epoch: Instant::now() });
        nodes::tests::add(&root, 4, "Webcam", DEVICE, 0, None);
        let folder = root.path("");
        let (open, opening) = mpsc::channel();
        let (close, closing) = mpsc::channel();
        let shown = move |camera: Camera| {
            open.send(camera.node).unwrap();
            while camera.active() {
                thread::yield_now();
            }
            close.send(()).unwrap();
            0
        };
        assert!(camera.start(move || camera.stream(Path::new(&folder), DEVICE, false, |_| FAILED, shown)));
        assert_eq!(opening.recv().unwrap(), 4);
        assert!(closing.try_recv().is_err());
        loom_camera_stop(camera.id);
        assert!(closing.recv().is_ok());
    }
}
