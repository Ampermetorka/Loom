use std::{collections::BTreeSet, fs, path::Path};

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

pub(super) fn list(root: &Path) -> Vec<(u32, String, String)> {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let folder = root.join("sys/class/video4linux");
    let entries = fs::read_dir(&folder).into_iter().flatten().flatten();
    let mut numbers: Vec<u32> = entries.filter_map(|entry| entry.file_name().to_str()?.strip_prefix("video")?.parse().ok()).collect();
    numbers.sort_unstable();
    let mut known = BTreeSet::new();
    let camera = |number: u32| {
        let node = folder.join(format!("video{number}"));
        let written = line(node.join("name")).filter(|_| captures(&root, &node))?;
        let place = fs::canonicalize(&node).unwrap_or(node);
        let path = place.strip_prefix(&root).unwrap_or(&place).to_string_lossy();
        let device = if path.starts_with("sys/devices/virtual/") { &*path } else { path.split("/video4linux/").next()? };
        let parts: Vec<&str> = written.split(": ").collect();
        let name = if parts.len() == 2 && parts[0].starts_with(parts[1]) { parts[0] } else { &written };
        let name = if name.is_empty() { format!("video{number}") } else { name.to_owned() };
        known.insert(device.to_owned()).then(|| (number, device.to_owned(), name))
    };
    numbers.into_iter().filter_map(camera).collect()
}

pub(super) fn number(root: &Path, device: &str) -> Option<u32> {
    list(root).into_iter().find(|camera| camera.1 == device).map(|camera| camera.0)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use std::os::unix::fs::symlink;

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
