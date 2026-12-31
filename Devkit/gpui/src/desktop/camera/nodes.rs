use super::v4l;
use linuxvideo::{BufType, Device};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

static ASKED: Mutex<BTreeMap<(PathBuf, PathBuf), bool>> = Mutex::new(BTreeMap::new());

fn line(file: impl AsRef<Path>) -> Option<String> {
    fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
}

fn captures(root: &Path, node: &Path) -> bool {
    line(node.join("dev"))
        .filter(|device| !device.contains('/'))
        .and_then(|device| fs::read(root.join(format!("run/udev/data/c{device}"))).ok())
        .and_then(|properties| {
            let properties = String::from_utf8_lossy(&properties);
            let capabilities = properties.lines().find_map(|property| property.strip_prefix("E:ID_V4L_CAPABILITIES="))?;
            Some(capabilities.contains(":capture:"))
        })
        .unwrap_or_else(|| line(node.join("index")).as_deref() == Some("0"))
}

fn formats(node: &Path) -> Option<Vec<[u8; 4]>> {
    let device = Device::open(node).ok()?;
    device.formats(BufType::VIDEO_CAPTURE).map(|format| format.ok().map(|format| format.pixel_format().as_fourcc())).collect()
}

fn streams(node: (PathBuf, PathBuf), formats: impl FnOnce() -> Option<Vec<[u8; 4]>>) -> bool {
    if let Some(answer) = ASKED.lock().unwrap_or_else(PoisonError::into_inner).get(&node) {
        return *answer;
    }
    let Some(formats) = formats() else { return true };
    let answer = formats.iter().any(|format| v4l::packing(format).is_some());
    ASKED.lock().unwrap_or_else(PoisonError::into_inner).insert(node, answer);
    answer
}

pub(super) fn list(root: &Path) -> Vec<(u32, String, String)> {
    listed(root, formats)
}

fn listed(root: &Path, formats: impl Fn(&Path) -> Option<Vec<[u8; 4]>>) -> Vec<(u32, String, String)> {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let folder = root.join("sys/class/video4linux");
    let entries = fs::read_dir(&folder).into_iter().flatten().flatten();
    let mut numbers: Vec<u32> = entries.filter_map(|entry| entry.file_name().to_str()?.strip_prefix("video")?.parse().ok()).collect();
    numbers.sort_unstable();
    let (mut known, mut present) = (BTreeSet::new(), BTreeSet::new());
    let camera = |number: u32| {
        let node = folder.join(format!("video{number}"));
        let written = line(node.join("name")).filter(|_| captures(&root, &node))?;
        let place = fs::canonicalize(&node).unwrap_or(node);
        present.insert(place.clone());
        let path = place.strip_prefix(&root).unwrap_or(&place).to_string_lossy();
        let device = if path.starts_with("sys/devices/virtual/") { &*path } else { path.split("/video4linux/").next()? };
        let parts: Vec<&str> = written.split(": ").collect();
        let name = if parts.len() == 2 && parts[0].starts_with(parts[1]) { parts[0] } else { &written };
        let name = if name.is_empty() { format!("video{number}") } else { name.to_owned() };
        let kept = !known.contains(device) && streams((root.clone(), place.clone()), || formats(&root.join(format!("dev/video{number}"))));
        (kept && known.insert(device.to_owned())).then(|| (number, device.to_owned(), name))
    };
    let cameras = numbers.into_iter().filter_map(camera).collect();
    ASKED.lock().unwrap_or_else(PoisonError::into_inner).retain(|(folder, place), _| *folder != root || present.contains(place));
    cameras
}

pub(super) fn number(root: &Path, device: &str) -> Option<u32> {
    list(root).into_iter().find(|camera| camera.1 == device).map(|camera| camera.0)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use std::{
        cell::{Cell, RefCell},
        os::unix::fs::symlink,
    };

    const USB: &str = "sys/devices/pci0000:00/0000:00:14.0/usb1";

    pub(in super::super) fn add(root: &TestFolder, number: u32, name: &str, device: &str, index: u32, capabilities: Option<&str>) {
        let node = format!("{device}/video4linux/video{number}");
        for (file, text) in [("name", name.to_owned()), ("index", index.to_string()), ("dev", format!("81:{number}"))] {
            root.write(&format!("{node}/{file}"), &format!("{text}\n"));
        }
        if let Some(capabilities) = capabilities {
            let properties = format!("S:v4l/by-id/camera\nE:ID_V4L_CAPABILITIES={capabilities}\nE:ID_BUS=usb\n");
            root.write(&format!("run/udev/data/c81:{number}"), &properties);
        }
        fs::create_dir_all(root.path("sys/class/video4linux")).unwrap();
        symlink(format!("../../../{node}"), root.path(&format!("sys/class/video4linux/video{number}"))).unwrap();
    }

    fn cameras(root: &TestFolder) -> Vec<String> {
        list(Path::new(&root.path(""))).into_iter().map(|(_, device, name)| format!("{device} = {name}")).collect()
    }

    #[test]
    fn cameras_of_the_same_model_stay_separate_in_the_order_of_their_nodes() {
        let root = TestFolder::new();
        add(&root, 10, "HD Webcam: HD Webcam", &format!("{USB}/1-3/1-3:1.0"), 0, None);
        add(&root, 2, "HD Webcam: HD Webcam", &format!("{USB}/1-2/1-2:1.0"), 0, None);
        assert_eq!(cameras(&root), [format!("{USB}/1-2/1-2:1.0 = HD Webcam"), format!("{USB}/1-3/1-3:1.0 = HD Webcam")]);
        assert_eq!(number(Path::new(&root.path("")), &format!("{USB}/1-3/1-3:1.0")), Some(10));
    }

    #[test]
    fn a_node_that_only_describes_the_pictures_is_not_a_camera() {
        let root = TestFolder::new();
        add(&root, 0, "Camera", &format!("{USB}/1-2/1-2:1.0"), 1, None);
        assert_eq!(cameras(&root), [""; 0]);
        add(&root, 1, "Camera", &format!("{USB}/1-2/1-2:1.0"), 0, None);
        assert_eq!(cameras(&root), [format!("{USB}/1-2/1-2:1.0 = Camera")]);
    }

    #[test]
    fn what_udev_wrote_about_a_node_decides_if_it_captures_and_a_device_is_listed_once() {
        let root = TestFolder::new();
        add(&root, 0, "Decoder", "sys/devices/platform/codec", 0, Some(":"));
        add(&root, 1, "Sensor", "sys/devices/platform/sensor", 1, Some(":capture:"));
        add(&root, 2, "Sensor", "sys/devices/platform/sensor", 2, Some(":capture:"));
        add(&root, 3, "Screen", "sys/devices/platform/screen", 0, Some(":video_output:"));
        assert_eq!(cameras(&root), ["sys/devices/platform/sensor = Sensor"]);
        assert_eq!(number(Path::new(&root.path("")), "sys/devices/platform/sensor"), Some(1));
    }

    #[test]
    fn virtual_cameras_keep_their_node() {
        let root = TestFolder::new();
        for number in [8, 9] {
            add(&root, number, "OBS: Camera", "sys/devices/virtual", 0, None);
        }
        assert_eq!(cameras(&root), [8, 9].map(|number| format!("sys/devices/virtual/video4linux/video{number} = OBS: Camera")));
    }

    #[test]
    fn a_name_that_says_itself_twice_is_cut_and_a_missing_one_is_the_node() {
        let root = TestFolder::new();
        let written = ["Integrated Camera: Integrated C", "Camera: Infrared", "", "ab: a: c"];
        (0..).zip(written).for_each(|(number, name)| add(&root, number, name, &format!("sys/devices/{number}"), 0, None));
        let names: Vec<String> = list(Path::new(&root.path(""))).into_iter().map(|camera| camera.2).collect();
        assert_eq!(names, ["Integrated Camera", "Camera: Infrared", "video2", "ab: a: c"]);
    }

    #[test]
    fn a_node_whose_formats_can_be_read_and_hold_none_that_is_streamed_is_left_out() {
        let root = TestFolder::new();
        add(&root, 0, "HP 5MP Camera: HP 5MP Camera", &format!("{USB}/3-1/3-1:1.0"), 0, Some(":capture:"));
        add(&root, 2, "HP 5MP Camera: HP IR Camera", &format!("{USB}/3-1/3-1:1.2"), 0, Some(":capture:"));
        add(&root, 4, "Mixed", &format!("{USB}/3-2/3-2:1.0"), 0, Some(":capture:"));
        add(&root, 6, "Silent", &format!("{USB}/3-3/3-3:1.0"), 0, Some(":capture:"));
        let asked = RefCell::new(Vec::new());
        let formats = |node: &Path| {
            let node = node.strip_prefix(root.path("")).unwrap().to_str().unwrap().to_owned();
            let formats: &[&[u8; 4]] = match node.as_str() {
                "dev/video0" => &[b"MJPG", b"YUYV"],
                "dev/video2" => &[b"GREY"],
                "dev/video4" => &[b"GREY", b"NV12"],
                _ => &[],
            };
            asked.borrow_mut().push(node);
            Some(formats.iter().map(|format| **format).collect())
        };
        let names = || listed(Path::new(&root.path("")), formats).into_iter().map(|camera| (camera.0, camera.2)).collect::<Vec<_>>();
        assert_eq!(names(), [(0, "HP 5MP Camera".to_owned()), (4, "Mixed".to_owned())]);
        assert_eq!(names().len(), 2);
        assert_eq!(asked.take(), ["dev/video0", "dev/video2", "dev/video4", "dev/video6"]);
        assert_eq!(number(Path::new(&root.path("")), &format!("{USB}/3-1/3-1:1.2")), None);
        fs::remove_file(root.path("sys/class/video4linux/video2")).unwrap();
        assert_eq!(names().len(), 2);
        add(&root, 2, "HP 5MP Camera: HP IR Camera", &format!("{USB}/3-1/3-1:1.2"), 0, Some(":capture:"));
        assert_eq!(names().len(), 2);
        assert_eq!(asked.take(), ["dev/video2"]);
    }

    #[test]
    fn a_node_that_cannot_be_opened_when_the_list_is_read_stays_in_the_list() {
        let root = TestFolder::new();
        add(&root, 0, "Busy", &format!("{USB}/3-1/3-1:1.0"), 0, Some(":capture:"));
        add(&root, 2, "Busy: IR", &format!("{USB}/3-1/3-1:1.2"), 0, Some(":capture:"));
        let asked = Cell::new(0);
        let closed = |_: &Path| {
            asked.set(asked.get() + 1);
            None
        };
        let names = || listed(Path::new(&root.path("")), closed).into_iter().map(|camera| camera.2).collect::<Vec<_>>();
        assert_eq!([names(), names()], [["Busy", "Busy: IR"], ["Busy", "Busy: IR"]]);
        assert_eq!(asked.get(), 4);
        assert_eq!(number(Path::new(&root.path("")), &format!("{USB}/3-1/3-1:1.2")), Some(2));
        assert_eq!(formats(Path::new(&root.path("dev/video0"))), None);
    }

    #[test]
    fn broken_folders_and_a_missing_root_list_nothing() {
        let root = TestFolder::new();
        assert_eq!(cameras(&root), [""; 0]);
        root.write("sys/class/video4linux/radio0/name", "Radio\n");
        root.write("sys/class/video4linux/videoX/index", "0\n");
        root.write("sys/class/video4linux/video1/index", "0\n");
        root.write("sys/class/video4linux/video2/name", "Camera\n");
        assert_eq!(cameras(&root), [""; 0]);
        assert_eq!(number(Path::new(&root.path("")), "sys/class/video4linux/video2"), None);
    }
}
