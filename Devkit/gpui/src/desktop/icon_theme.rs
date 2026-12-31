use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

const FALLBACKS: [&str; 3] = ["Adwaita", "breeze", "hicolor"];
const KEPT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Icon {
    pub(super) path: String,
    pub(super) low: i64,
    pub(super) high: i64,
}

#[derive(Default)]
struct Theme {
    folders: Vec<Icon>,
    parents: Vec<String>,
}

pub(super) struct IconTheme {
    themes: Vec<Vec<Icon>>,
    known: Mutex<HashMap<String, (Instant, Vec<Icon>)>>,
}

pub(super) fn icon_folders<'a>(data: impl IntoIterator<Item = &'a str>, home: &str) -> Vec<String> {
    let data = data.into_iter().map(|folder| format!("{folder}/icons"));
    [format!("{home}/.icons")].into_iter().chain(data).chain(["/usr/share/pixmaps".into()]).collect()
}

impl IconTheme {
    pub(super) fn new(name: Option<&str>, folders: &[String]) -> Self {
        let mut themes = Vec::new();
        let mut seen = HashSet::new();
        let mut names: Vec<String> = name.into_iter().chain(FALLBACKS).rev().map(String::from).collect();
        while let Some(name) = names.pop() {
            if seen.len() >= 32 || !seen.insert(name.clone()) {
                continue;
            }
            let Some(theme) = theme(&name, folders) else { continue };
            themes.push(theme.folders);
            names.extend(theme.parents.into_iter().filter(|parent| parent != "hicolor").rev());
        }
        themes.push(folders.iter().map(|path| Icon { path: path.clone(), low: 1, high: 1024 }).collect());
        Self { themes, known: Mutex::default() }
    }

    pub(super) fn icons(&self, name: &str) -> Vec<Icon> {
        self.icons_at(name, Instant::now())
    }

    fn icons_at(&self, name: &str, now: Instant) -> Vec<Icon> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, icons)) = known.get(name).filter(|(searched, _)| now.saturating_duration_since(*searched) < KEPT) {
            return icons.clone();
        }
        let icons = if name.contains('/') { Vec::new() } else { self.find(name) };
        known.insert(name.into(), (now, icons.clone()));
        icons
    }

    fn find(&self, name: &str) -> Vec<Icon> {
        for folders in &self.themes {
            let icons: Vec<Icon> = folders
                .iter()
                .flat_map(|folder| {
                    [".png", ".svg"].into_iter().filter_map(move |suffix| {
                        let path = format!("{}/{name}{suffix}", folder.path);
                        Path::new(&path).exists().then(|| Icon { path, low: folder.low, high: folder.high })
                    })
                })
                .collect();
            if !icons.is_empty() {
                return icons;
            }
        }
        Vec::new()
    }
}

fn theme(name: &str, folders: &[String]) -> Option<Theme> {
    let places: Vec<String> =
        folders.iter().map(|folder| format!("{folder}/{name}")).filter(|place| Path::new(place).exists()).collect();
    let index = places.iter().find_map(|place| fs::read_to_string(format!("{place}/index.theme")).ok())?;
    let sections = sections(&index);
    let list = |key: &str| -> Vec<String> {
        let value = sections.get("Icon Theme").and_then(|section| section.get(key)).copied().unwrap_or_default();
        value.split(',').map(str::trim).filter(|item| !item.is_empty() && !item.contains("..")).map(String::from).collect()
    };
    let mut icons = Vec::new();
    for directory in list("Directories").into_iter().chain(list("ScaledDirectories")) {
        if directory.starts_with("symbolic") {
            continue;
        }
        let Some((low, high)) = sections.get(directory.as_str()).and_then(pixels) else { continue };
        let found = places.iter().map(|place| format!("{place}/{directory}")).filter(|path| Path::new(path).exists());
        icons.extend(found.map(|path| Icon { path, low, high }));
    }
    let parents = list("Inherits").into_iter().filter(|parent| !parent.contains('/')).collect();
    Some(Theme { folders: icons, parents })
}

fn sections(text: &str) -> HashMap<&str, HashMap<&str, &str>> {
    let mut sections: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    let mut section = "";
    let newlines = ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];
    for line in text.split(newlines).map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some(title) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            section = title;
        } else if let Some((key, value)) = line.split_once('=') {
            sections.entry(section).or_default().insert(key.trim(), value.trim());
        }
    }
    sections
}

fn pixels(section: &HashMap<&str, &str>) -> Option<(i64, i64)> {
    let number = |key: &str| section.get(key).and_then(|value| value.parse::<i64>().ok());
    let size = number("Size").filter(|size| (1..=4096).contains(size))?;
    let scale = number("Scale").unwrap_or(1);
    let (low, high) = match section.get("Type").copied() {
        Some("Fixed") => (size, size),
        Some("Scalable") => (number("MinSize").unwrap_or(size), number("MaxSize").unwrap_or(size)),
        _ => {
            let threshold = number("Threshold").unwrap_or(2);
            if !(0..=4096).contains(&threshold) {
                return None;
            }
            ((size - threshold).max(1), size + threshold)
        }
    };
    ((1..=16).contains(&scale) && low > 0 && low <= high && high <= 8192).then(|| (low * scale, high * scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;

    fn theme_of(root: &TestFolder, name: Option<&str>) -> IconTheme {
        IconTheme::new(name, &[root.path("home"), root.path("system")])
    }

    fn found(root: &TestFolder, name: &str, theme: &IconTheme) -> Vec<String> {
        let start = root.path("").len();
        theme.icons(name).iter().map(|icon| format!("{} {}-{}", &icon.path[start..], icon.low, icon.high)).collect()
    }

    #[test]
    fn icon_folders_follow_the_base_directory_rules() {
        assert_eq!(icon_folders(["/data", "/a"], "/home/me"), ["/home/me/.icons", "/data/icons", "/a/icons", "/usr/share/pixmaps"]);
    }

    #[test]
    fn a_kept_answer_is_searched_again_after_five_seconds() {
        let root = TestFolder::new();
        for name in ["Adwaita", "hicolor"] {
            root.write(&format!("system/{name}/index.theme"), "[Icon Theme]\nDirectories=48\n[48]\nSize=48\nType=Fixed\n");
            root.write(&format!("system/{name}/48/other.png"), "");
        }
        let theme = theme_of(&root, None);
        let start = Instant::now();
        let at = |seconds| {
            let icons = theme.icons_at("late", start + Duration::from_secs(seconds));
            icons.iter().map(|icon| icon.path[root.path("").len()..].to_owned()).collect::<Vec<_>>()
        };
        assert!(at(0).is_empty());
        root.write("system/hicolor/48/late.png", "");
        assert!(at(4).is_empty());
        assert_eq!(at(5), ["system/hicolor/48/late.png"]);
        root.write("system/Adwaita/48/late.png", "");
        assert_eq!(at(9), ["system/hicolor/48/late.png"]);
        assert_eq!(at(10), ["system/Adwaita/48/late.png"]);
        fs::remove_file(root.path("system/Adwaita/48/late.png")).unwrap();
        assert_eq!(at(15), ["system/hicolor/48/late.png"]);
    }

    #[test]
    fn icons_come_from_the_theme_then_its_parents_then_the_fallback() {
        let root = TestFolder::new();
        root.write(
            "system/Mine/index.theme",
            "[Icon Theme]\nName=Mine\nInherits=Parent,hicolor\nDirectories=48/mimetypes,scalable/mimetypes,symbolic/mimetypes,broken,../out\n\
             ScaledDirectories=16@2/mimetypes\n\n[48/mimetypes]\nSize=48\nType=Fixed\n[scalable/mimetypes]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n\
             [symbolic/mimetypes]\nSize=16\n[16@2/mimetypes]\nSize=16\nScale=2\n[broken]\nSize=-4\n",
        );
        root.write("system/Parent/index.theme", "[Icon Theme]\nInherits=Mine\nDirectories=32\n[32]\nSize=32\n");
        root.write("system/hicolor/index.theme", "[Icon Theme]\nDirectories=24\n[24]\nSize=24\nThreshold=1\n");
        for path in [
            "system/Mine/48/mimetypes/text-plain.png",
            "home/Mine/scalable/mimetypes/text-plain.svg",
            "system/Mine/16@2/mimetypes/text-plain.png",
            "system/Mine/symbolic/mimetypes/text-plain.svg",
            "system/Mine/broken/text-plain.png",
            "system/Parent/32/text-plain.png",
            "system/Parent/32/image-png.png",
            "system/hicolor/24/image-png.png",
            "system/hicolor/24/unknown.png",
        ] {
            root.write(path, "");
        }
        let mine = theme_of(&root, Some("Mine"));
        assert_eq!(
            found(&root, "text-plain", &mine),
            ["system/Mine/48/mimetypes/text-plain.png 48-48", "home/Mine/scalable/mimetypes/text-plain.svg 8-512", "system/Mine/16@2/mimetypes/text-plain.png 28-36"]
        );
        assert_eq!(found(&root, "image-png", &mine), ["system/Parent/32/image-png.png 30-34"]);
        assert_eq!(found(&root, "unknown", &mine), ["system/hicolor/24/unknown.png 23-25"]);
        assert_eq!(
            found(&root, "unknown", &theme_of(&root, None)),
            found(&root, "unknown", &theme_of(&root, Some("Missing")))
        );
        assert!(found(&root, "../48/mimetypes/text-plain", &mine).is_empty());
    }

    #[test]
    fn unthemed_icons_follow_base_directory_order_after_hicolor() {
        let root = TestFolder::new();
        root.write("system/hicolor/index.theme", "[Icon Theme]\nDirectories=32\n[32]\nSize=32\nType=Fixed\n");
        for path in ["system/hicolor/32/image-png.png", "home/image-png.svg", "home/application-x-example.svg", "system/application-x-example.png"] {
            root.write(path, "");
        }
        let icons = theme_of(&root, None);
        assert_eq!(found(&root, "image-png", &icons), ["system/hicolor/32/image-png.png 32-32"]);
        assert_eq!(found(&root, "application-x-example", &icons), ["home/application-x-example.svg 1-1024", "system/application-x-example.png 1-1024"]);
        assert!(icons.icons("missing").is_empty());
    }
}
