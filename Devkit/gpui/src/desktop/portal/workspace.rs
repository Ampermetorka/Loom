use super::{MANAGER, URI_LIMIT, handler, open, portal};
use crate::desktop::activation;
use safer_ffi::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, PoisonError, mpsc},
    thread,
};
use zbus::zvariant::Fd;

const SETTINGS_NOTIFICATIONS: u32 = 0;
const SETTINGS_MICROPHONE: u32 = 1;
const SETTINGS_CAMERA: u32 = 2;

struct DesktopSettings {
    name: &'static str,
    start: &'static str,
    notifications: &'static [&'static str],
    microphone: &'static [&'static str],
    camera: &'static [&'static str],
}

const DESKTOPS: &[DesktopSettings] = &[
    DesktopSettings {
        name: "GNOME",
        start: "gnome-control-center",
        notifications: &["gnome-control-center notifications"],
        microphone: &["gnome-control-center microphone", "gnome-control-center sound"],
        camera: &["gnome-control-center camera", "gnome-control-center privacy camera"],
    },
    DesktopSettings {
        name: "Budgie",
        start: "budgie-control-center",
        notifications: &["budgie-control-center notifications"],
        microphone: &["budgie-control-center sound"],
        camera: &[],
    },
    DesktopSettings {
        name: "KDE",
        start: "systemsettings",
        notifications: &["systemsettings kcm_notifications", "systemsettings5 kcm_notifications"],
        microphone: &["systemsettings kcm_pulseaudio", "systemsettings5 kcm_pulseaudio"],
        camera: &["systemsettings kcm_app-permissions"],
    },
    DesktopSettings {
        name: "X-Cinnamon",
        start: "cinnamon-settings",
        notifications: &["cinnamon-settings notifications"],
        microphone: &["cinnamon-settings sound"],
        camera: &[],
    },
    DesktopSettings {
        name: "MATE",
        start: "mate-control-center",
        notifications: &["mate-notification-properties"],
        microphone: &["mate-volume-control"],
        camera: &[],
    },
    DesktopSettings {
        name: "XFCE",
        start: "xfce4-settings-manager",
        notifications: &["xfce4-notifyd-config"],
        microphone: &["pavucontrol"],
        camera: &[],
    },
    DesktopSettings {
        name: "LXQt",
        start: "lxqt-config",
        notifications: &["lxqt-config-notificationd"],
        microphone: &["pavucontrol-qt"],
        camera: &[],
    },
    DesktopSettings {
        name: "COSMIC",
        start: "cosmic-settings",
        notifications: &[],
        microphone: &["cosmic-settings sound"],
        camera: &[],
    },
];

#[derive(Debug, PartialEq, Eq)]
struct RevealGroup {
    folder: String,
    items: Vec<String>,
}

static REVEAL_WORKER: Mutex<Option<mpsc::Sender<Vec<RevealGroup>>>> = Mutex::new(None);

fn valid_external_uri(uri: &str) -> bool {
    if uri.is_empty()
        || uri.len() > URI_LIMIT
        || uri.bytes().any(|byte| byte < 32 || byte == 127)
        || uri.chars().any(|character| character.is_control() || character.is_whitespace())
        || uri.contains("%00")
    {
        return false;
    }
    let Some((scheme, rest)) = uri.split_once(':') else {
        return false;
    };
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        let Some(after) = rest.strip_prefix("//") else {
            return false;
        };
        let authority = after.split(['/', '?', '#']).next().unwrap_or("");
        let hostport = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
        if let Some(bracketed) = hostport.strip_prefix('[') {
            let Some((inside, tail)) = bracketed.split_once(']') else {
                return false;
            };
            !inside.is_empty() && (tail.is_empty() || tail.starts_with(':'))
        } else {
            let host = hostport.split_once(':').map_or(hostport, |(host, _)| host);
            !host.is_empty()
        }
    } else if scheme.eq_ignore_ascii_case("mailto") || scheme.eq_ignore_ascii_case("tel") {
        let path = match rest.strip_prefix("//") {
            Some(after) => after
                .find('/')
                .map_or("", |index| &after[index..])
                .split(['?', '#'])
                .next()
                .unwrap_or(""),
            None => rest.split(['?', '#']).next().unwrap_or(""),
        };
        !path.is_empty()
    } else {
        false
    }
}

fn valid_local_path(path: &str, allow_directory: bool) -> bool {
    if path.is_empty() || !path.starts_with('/') || path.as_bytes().contains(&0) {
        return false;
    }
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    metadata.is_file() || (allow_directory && metadata.is_dir())
}

fn open_target_with(target: &str, open_uri: impl FnOnce(&str) -> bool, open_file: impl FnOnce(&str) -> bool) -> bool {
    if target.is_empty() {
        return false;
    }
    if target.starts_with('/') {
        valid_local_path(target, true) && open_file(target)
    } else {
        valid_external_uri(target) && open_uri(target)
    }
}

fn open_uri_bus(uri: &str) -> bool {
    open("OpenURI", uri, handler::link(uri))
}

fn open_file_bus(path: &str) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    open("OpenFile", Fd::from(&file), handler::file(Path::new(path), false))
}

fn open_directory_bus(path: &str) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    open("OpenDirectory", Fd::from(&file), handler::file(Path::new(path), true))
}

fn show_items_bus(uris: &[String]) -> bool {
    let Some(connection) = portal(|p| p.connection.clone()) else {
        return false;
    };
    let token = activation::token().unwrap_or_default();
    connection
        .call_method(Some(MANAGER), "/org/freedesktop/FileManager1", Some(MANAGER), "ShowItems", &(uris, token))
        .is_ok()
}

fn file_uri(path: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut uri = String::with_capacity(7 + path.len());
    uri.push_str("file://");
    for byte in path.bytes() {
        let allowed = matches!(
            byte,
            b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'.'
                | b'_'
                | b'~'
                | b'!'
                | b'$'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b';'
                | b'='
                | b':'
                | b'@'
                | b'/'
        );
        if allowed {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[usize::from(byte >> 4)]));
            uri.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    uri
}

fn parent_folder(path: &str) -> String {
    Path::new(path)
        .parent()
        .unwrap_or_else(|| Path::new("/"))
        .to_string_lossy()
        .into_owned()
}

fn group_reveal_items<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<RevealGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut items: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: HashMap<String, HashSet<String>> = HashMap::new();
    for path in paths {
        if !valid_local_path(path, true) {
            continue;
        }
        let folder = parent_folder(path);
        if !items.contains_key(&folder) {
            order.push(folder.clone());
        }
        if seen.entry(folder.clone()).or_default().insert(path.to_owned()) {
            items.entry(folder).or_default().push(path.to_owned());
        }
    }
    order
        .into_iter()
        .filter_map(|folder| items.remove(&folder).map(|items| RevealGroup { folder, items }))
        .collect()
}

fn run_reveal_groups(groups: &[RevealGroup], show: impl FnOnce(&[String]) -> bool, mut open_dir: impl FnMut(&str)) {
    if groups.is_empty() {
        return;
    }
    let uris: Vec<String> = groups.iter().flat_map(|group| group.items.iter()).map(|path| file_uri(path)).collect();
    if show(&uris) {
        return;
    }
    for group in groups {
        if let Some(first) = group.items.first() {
            open_dir(first);
        }
    }
}

fn reveal_worker() -> Option<mpsc::Sender<Vec<RevealGroup>>> {
    let mut guard = REVEAL_WORKER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(sender) = guard.as_ref() {
        return Some(sender.clone());
    }
    let (sender, receiver) = mpsc::channel::<Vec<RevealGroup>>();
    thread::Builder::new()
        .name("loom-file-viewer".into())
        .spawn(move || {
            while let Ok(groups) = receiver.recv() {
                run_reveal_groups(&groups, show_items_bus, |path| {
                    open_directory_bus(path);
                });
            }
        })
        .ok()?;
    *guard = Some(sender.clone());
    Some(sender)
}

fn env_folders(value: Option<&str>, usual: &str) -> Vec<PathBuf> {
    let written = value.filter(|text| !text.is_empty()).unwrap_or(usual);
    written.split(':').filter(|entry| entry.starts_with('/')).map(PathBuf::from).collect()
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn find_program(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    folders.iter().map(|folder| folder.join(name)).find(|candidate| is_executable_file(candidate))
}

fn has_panel(command: &[&str], panel_dirs: &[PathBuf]) -> bool {
    if command.len() <= 1 {
        return true;
    }
    let Some((prefix, _)) = command[0].split_once("-control-center") else {
        return true;
    };
    let panel = format!("{prefix}-{}-panel.desktop", command[1]);
    panel_dirs.iter().any(|dir| dir.join(&panel).exists())
}

fn open_settings_with_env(page: u32, desktop_env: Option<&str>, path_env: Option<&str>, data_dirs_env: Option<&str>) -> bool {
    if !matches!(page, SETTINGS_NOTIFICATIONS | SETTINGS_MICROPHONE | SETTINGS_CAMERA) {
        return false;
    }
    let current: Vec<&DesktopSettings> = desktop_env
        .unwrap_or_default()
        .split(':')
        .filter_map(|name| DESKTOPS.iter().find(|desktop| desktop.name == name))
        .collect();
    if current.is_empty() {
        return false;
    }
    let programs = env_folders(path_env, "/usr/local/bin:/usr/bin:/bin");
    let panel_dirs: Vec<PathBuf> = env_folders(data_dirs_env, "/usr/local/share:/usr/share")
        .into_iter()
        .map(|dir| dir.join("applications"))
        .collect();
    let page_commands = current.iter().flat_map(|desktop| match page {
        SETTINGS_NOTIFICATIONS => desktop.notifications.iter().copied(),
        SETTINGS_MICROPHONE => desktop.microphone.iter().copied(),
        SETTINGS_CAMERA => desktop.camera.iter().copied(),
        _ => [].iter().copied(),
    });
    let start_commands = current.iter().map(|desktop| desktop.start);
    for line in page_commands.chain(start_commands) {
        let parts: Vec<&str> = line.split(' ').collect();
        let Some((program, args)) = parts.split_first() else {
            continue;
        };
        if !has_panel(&parts, &panel_dirs) {
            continue;
        }
        let Some(path) = find_program(program, &programs) else {
            continue;
        };
        let mut process = Command::new(&path);
        process.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if handler::open_with(process, |task| thread::Builder::new().name("loom-settings".into()).spawn(task).map(|_| ())) {
            return true;
        }
    }
    false
}

#[ffi_export]
pub fn loom_portal_open(target: char_p::Ref<'_>) -> bool {
    open_target_with(target.to_str(), open_uri_bus, open_file_bus)
}

#[ffi_export]
pub fn loom_portal_reveal(paths: char_p::Ref<'_>) {
    let groups = group_reveal_items(paths.to_str().split('\n'));
    if groups.is_empty() {
        return;
    }
    if let Some(worker) = reveal_worker() {
        let _ = worker.send(groups);
    }
}

#[ffi_export]
pub fn loom_portal_open_settings(page: u32) -> bool {
    let desktop = env::var("XDG_CURRENT_DESKTOP").ok();
    let path = env::var("PATH").ok();
    let data_dirs = env::var("XDG_DATA_DIRS").ok();
    open_settings_with_env(page, desktop.as_deref(), path.as_deref(), data_dirs.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::test_folder::TestFolder;
    use std::{
        os::unix::fs::symlink,
        sync::Arc,
        time::{Duration, Instant},
    };

    fn settings_fixture() -> (TestFolder, PathBuf, PathBuf) {
        let folder = TestFolder::new();
        let programs = PathBuf::from(folder.path("bin"));
        let panels = PathBuf::from(folder.path("share/applications"));
        fs::create_dir_all(&programs).unwrap();
        fs::create_dir_all(&panels).unwrap();
        let record = PathBuf::from(folder.path("started"));
        (folder, programs, record)
    }

    fn install_settings(folder: &TestFolder, programs: &Path, record: &Path, names: &[&str], panels: &[&str]) {
        for name in names {
            let program = programs.join(name);
            let script = format!(
                "#!/bin/sh\necho \"{name}\" \"$@\" >\"{}.new\" && mv \"{}.new\" \"{}\"\n",
                record.display(),
                record.display(),
                record.display()
            );
            fs::write(&program, script).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        }
        for panel in panels {
            folder.write(&format!("share/applications/{panel}-panel.desktop"), "");
        }
    }

    fn started(folder: &TestFolder, programs: &Path, record: &Path, desktop: Option<&str>, page: u32, path_override: Option<&str>) -> Option<String> {
        let _ = fs::remove_file(record);
        let default_path = format!("{}:{}:{}", folder.path("none"), folder.path("broken"), programs.display());
        let data_dirs = format!("{}:{}", folder.path("none"), folder.path("share"));
        let path_env = path_override.unwrap_or(&default_path);
        if !open_settings_with_env(page, desktop, Some(path_env), Some(&data_dirs)) {
            return None;
        }
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            if let Ok(text) = fs::read_to_string(record) {
                return Some(text.trim_end_matches(['\r', '\n']).to_owned());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Some("nothing".into())
    }

    #[test]
    fn open_routes_links_and_files_and_reports_failure() {
        let folder = TestFolder::new();
        folder.write("Отчёт #1%.txt", "ok");
        let file_str = folder.path("Отчёт #1%.txt");
        let link = "https://example.org/a%20b?q=1#c";

        let mut links = Vec::new();
        let mut files = Vec::new();
        assert!(open_target_with(link, |uri| { links.push(uri.to_owned()); true }, |_| false));
        assert!(open_target_with(&file_str, |_| false, |path| { files.push(path.to_owned()); true }));
        assert_eq!(links, [link]);
        assert_eq!(files, [file_str.as_str()]);

        assert!(!open_target_with(link, |_| false, |_| true));
        assert!(!open_target_with(&file_str, |_| true, |_| false));
    }

    #[test]
    fn supported_schemes_preserve_their_payload() {
        let links = ["http://example.org", "mailto:me@example.org?subject=A%20B", "tel:+123", "HTTP://example.org/path", "https://[::1]:8080/a"];
        let mut recorded = Vec::new();
        for link in links {
            assert!(
                open_target_with(link, |uri| { recorded.push(uri.to_owned()); true }, |_| false),
                "{link}"
            );
        }
        assert_eq!(recorded, links);
    }

    #[test]
    fn invalid_inputs_never_reach_the_bus() {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path("")).unwrap();
        let missing = folder.path("missing.txt");
        let broken = folder.path("broken");
        symlink(&missing, &broken).unwrap();

        let long = format!("https://example.org/{}", "a".repeat(URI_LIMIT));
        let invalid = [
            "",
            missing.as_str(),
            broken.as_str(),
            "relative",
            "-photo.jpg",
            "javascript:alert(1)",
            "https:/missing",
            "https://",
            "https://:80/a",
            "https://user@/a",
            "mailto:",
            "mailto:?subject=hi",
            "mailto://host",
            "tel:",
            "file://remote/etc",
            "file:///etc/passwd",
            "file:///etc%00x",
            "https://example.org/a b",
            "https://example.org/a\nb",
            "https://example.org/%00",
            "/dev/null",
            &long,
        ];
        let mut uri_calls = 0usize;
        let mut file_calls = 0usize;
        for target in invalid {
            assert!(!open_target_with(target, |_| { uri_calls += 1; true }, |_| { file_calls += 1; true }), "{target}");
        }
        let groups = group_reveal_items(invalid);
        let mut show_calls = 0usize;
        let mut fallback_calls = 0usize;
        run_reveal_groups(&groups, |_| { show_calls += 1; true }, |_| { fallback_calls += 1; });
        assert_eq!((uri_calls, file_calls, show_calls, fallback_calls), (0, 0, 0, 0));
    }

    #[test]
    fn symlinks_to_regular_files_and_directories_are_accepted() {
        let folder = TestFolder::new();
        folder.write("doc.txt", "hi");
        let file = folder.path("doc.txt");
        let dir = folder.path("sub");
        fs::create_dir(&dir).unwrap();
        let file_link = folder.path("link-file");
        let dir_link = folder.path("link-dir");
        symlink(&file, &file_link).unwrap();
        symlink(&dir, &dir_link).unwrap();

        assert!(valid_local_path(&file, true));
        assert!(valid_local_path(&dir, true));
        assert!(valid_local_path(&file_link, true));
        assert!(valid_local_path(&dir_link, true));
        assert!(!valid_local_path(&dir, false));
        assert!(!valid_local_path(&dir_link, false));
    }

    #[test]
    fn reveal_batches_encoded_uris_and_falls_back_once_per_folder() {
        let folder = TestFolder::new();
        folder.write("Отчёт #1%.txt", "1");
        folder.write("Отчёт #1%.txt.bak", "2");
        folder.write("sub/note.txt", "3");
        let first_str = folder.path("Отчёт #1%.txt");
        let second_str = folder.path("Отчёт #1%.txt.bak");
        let third_str = folder.path("sub/note.txt");

        let groups = group_reveal_items([first_str.as_str(), second_str.as_str(), first_str.as_str()]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].items, [first_str.as_str(), second_str.as_str()]);

        let mut shown = Vec::new();
        let mut fallback = Vec::new();
        run_reveal_groups(&groups, |uris| { shown = uris.to_vec(); true }, |path| fallback.push(path.to_owned()));
        assert_eq!(shown, [file_uri(&first_str), file_uri(&second_str)]);
        assert!(shown[0].contains("%D0%9E%D1%82%D1%87%D1%91%D1%82%20%231%25.txt"));
        assert!(fallback.is_empty());

        run_reveal_groups(&groups, |_| false, |path| fallback.push(path.to_owned()));
        assert_eq!(fallback, [first_str.as_str()]);

        let interleaved = group_reveal_items([first_str.as_str(), third_str.as_str(), second_str.as_str(), third_str.as_str()]);
        assert_eq!(interleaved.len(), 2);
        assert_eq!(interleaved[0].items, [first_str.as_str(), second_str.as_str()]);
        assert_eq!(interleaved[1].items, [third_str.as_str()]);
        let mut multi_fallback = Vec::new();
        run_reveal_groups(&interleaved, |_| false, |path| multi_fallback.push(path.to_owned()));
        assert_eq!(multi_fallback, [first_str.as_str(), third_str.as_str()]);
    }

    #[test]
    fn reveal_returns_before_the_file_manager_answers() {
        let folder = TestFolder::new();
        folder.write("async.txt", "ok");
        let file_str = folder.path("async.txt");
        let groups = group_reveal_items([file_str.as_str()]);

        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel::<bool>();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let handle = thread::spawn(move || {
            run_reveal_groups(
                &groups,
                move |_| {
                    let returned_first = release_rx.lock().unwrap().recv_timeout(Duration::from_secs(2)).is_ok();
                    let _ = done_tx.send(returned_first);
                    true
                },
                |_| {},
            );
        });
        release_tx.send(()).unwrap();
        assert!(done_rx.recv_timeout(Duration::from_secs(3)).unwrap());
        handle.join().unwrap();
    }

    #[test]
    fn each_desktop_opens_its_own_program_at_the_page() {
        let (folder, programs, record) = settings_fixture();
        install_settings(
            &folder,
            &programs,
            &record,
            &[
                "gnome-control-center",
                "budgie-control-center",
                "systemsettings",
                "cinnamon-settings",
                "mate-notification-properties",
                "mate-volume-control",
                "xfce4-notifyd-config",
                "pavucontrol",
                "lxqt-config-notificationd",
                "pavucontrol-qt",
                "cosmic-settings",
            ],
            &["gnome-notifications", "gnome-sound", "gnome-privacy", "budgie-notifications", "budgie-sound"],
        );
        let expected = [
            ("GNOME", "gnome-control-center notifications", "gnome-control-center sound"),
            ("Budgie", "budgie-control-center notifications", "budgie-control-center sound"),
            ("KDE", "systemsettings kcm_notifications", "systemsettings kcm_pulseaudio"),
            ("X-Cinnamon", "cinnamon-settings notifications", "cinnamon-settings sound"),
            ("MATE", "mate-notification-properties", "mate-volume-control"),
            ("XFCE", "xfce4-notifyd-config", "pavucontrol"),
            ("LXQt", "lxqt-config-notificationd", "pavucontrol-qt"),
            ("COSMIC", "cosmic-settings", "cosmic-settings sound"),
        ];
        for (desktop, notifications, microphone) in expected {
            assert_eq!(
                started(&folder, &programs, &record, Some(desktop), SETTINGS_NOTIFICATIONS, None).as_deref(),
                Some(notifications),
                "{desktop} notifications"
            );
            assert_eq!(
                started(&folder, &programs, &record, Some(desktop), SETTINGS_MICROPHONE, None).as_deref(),
                Some(microphone),
                "{desktop} microphone"
            );
        }
        assert_eq!(
            started(&folder, &programs, &record, Some("KDE"), SETTINGS_CAMERA, None).as_deref(),
            Some("systemsettings kcm_app-permissions")
        );
    }

    #[test]
    fn the_camera_page_moved_in_newer_gnome() {
        let (folder, programs, record) = settings_fixture();
        install_settings(&folder, &programs, &record, &["gnome-control-center"], &["gnome-camera", "gnome-microphone", "gnome-sound"]);
        folder.write("broken/gnome-control-center", "");
        assert_eq!(
            started(&folder, &programs, &record, Some("ubuntu:GNOME"), SETTINGS_CAMERA, None).as_deref(),
            Some("gnome-control-center camera")
        );
        assert_eq!(
            started(&folder, &programs, &record, Some("ubuntu:GNOME"), SETTINGS_MICROPHONE, None).as_deref(),
            Some("gnome-control-center microphone")
        );
        fs::remove_file(folder.path("share/applications/gnome-camera-panel.desktop")).unwrap();
        install_settings(&folder, &programs, &record, &[], &["gnome-privacy"]);
        assert_eq!(
            started(&folder, &programs, &record, Some("ubuntu:GNOME"), SETTINGS_CAMERA, None).as_deref(),
            Some("gnome-control-center privacy camera")
        );
    }

    #[test]
    fn without_the_page_the_settings_open_at_their_start() {
        let (folder, programs, record) = settings_fixture();
        install_settings(&folder, &programs, &record, &["gnome-control-center", "xfce4-settings-manager"], &[]);
        assert_eq!(
            started(&folder, &programs, &record, Some("GNOME"), SETTINGS_NOTIFICATIONS, None).as_deref(),
            Some("gnome-control-center")
        );
        assert_eq!(
            started(&folder, &programs, &record, Some("XFCE"), SETTINGS_CAMERA, None).as_deref(),
            Some("xfce4-settings-manager")
        );
        assert_eq!(
            started(&folder, &programs, &record, Some("Budgie:GNOME"), SETTINGS_CAMERA, None).as_deref(),
            Some("gnome-control-center")
        );
    }

    #[test]
    fn nothing_starts_where_nothing_fits() {
        let (folder, programs, record) = settings_fixture();
        assert_eq!(started(&folder, &programs, &record, Some("GNOME"), SETTINGS_NOTIFICATIONS, None), None);
        install_settings(&folder, &programs, &record, &["gnome-control-center"], &["gnome-notifications"]);
        for desktop in [None, Some(""), Some("sway"), Some("gnome")] {
            assert_eq!(started(&folder, &programs, &record, desktop, SETTINGS_NOTIFICATIONS, None), None, "{desktop:?}");
        }
        for page in [3, 4, 5, 6, 7, 99] {
            assert_eq!(started(&folder, &programs, &record, Some("GNOME"), page, None), None, "{page}");
        }
        let cwd = env::current_dir().unwrap();
        let depth = cwd.components().count().saturating_sub(1);
        let relative = format!("{}{}", "../".repeat(depth), programs.to_str().unwrap().trim_start_matches('/'));
        assert!(Path::new(&relative).exists());
        assert_eq!(started(&folder, &programs, &record, Some("GNOME"), SETTINGS_NOTIFICATIONS, Some(&relative)), None);
        fs::set_permissions(programs.join("gnome-control-center"), fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(started(&folder, &programs, &record, Some("GNOME"), SETTINGS_NOTIFICATIONS, None), None);
    }
}
