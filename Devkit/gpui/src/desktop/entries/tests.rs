use super::super::test_folder::TestFolder;
use super::*;
use std::os::unix::fs::{MetadataExt, symlink};

const TG: &str = "x-scheme-handler/tg";
const OWN: &str = "org.telegram.LinkHandler.tg.desktop";
const PROGRAM: &str = "/opt/Telegram/telegram";

struct Home {
    folder: TestFolder,
    set: Vec<(&'static str, String)>,
}

impl Home {
    fn new() -> Self {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path("config")).unwrap();
        let set = [("XDG_CONFIG_HOME", "config"), ("XDG_DATA_HOME", "data"), ("XDG_DATA_DIRS", "system")];
        let set = set.map(|(name, at)| (name, folder.path(at))).into();
        Self { folder, set }
    }

    fn path(&self, path: &str) -> String {
        self.folder.path(path)
    }

    fn with<T>(&self, run: impl FnOnce(Desktop) -> T) -> T {
        let variables = |name: &str| self.set.iter().find(|(set, _)| *set == name).map(|(_, value)| value.clone());
        let home = self.path("home");
        let flatpak_info = PathBuf::from(self.path("flatpak-info"));
        run(Desktop { home: &home, variables: &variables, flatpak_info: &flatpak_info })
    }

    fn change(&mut self, name: &'static str, value: Option<&str>) {
        self.set.retain(|(set, _)| *set != name);
        self.set.extend(value.map(|value| (name, value.to_string())));
    }

    fn register_as(&self, executable: &str) {
        let links = Links { scheme: "tg", own: OWN, installed: "telegram.desktop", title: "Telegram" };
        self.with(|desktop| desktop.register(executable, links));
    }

    fn register(&self) {
        self.register_as(PROGRAM);
    }

    fn share_as(&self, executable: &str) {
        let marker = self.path("marker");
        let share = Share { file: "send.desktop", title: "Send", option: "--share", marker: &marker, icon: None };
        self.with(|desktop| desktop.share(executable, share));
    }

    fn autostart(&self, executable: &str, on: Option<bool>) -> bool {
        self.with(|desktop| desktop.autostart(executable, Autostart { file: "start.desktop", title: "Telegram", on }))
    }

    fn write(&self, path: &str, text: &str) {
        self.folder.write(path, text);
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.path(path)).is_ok()
    }

    fn stamp(&self, path: &str) -> (u64, i64, i64) {
        let data = fs::metadata(self.path(path)).unwrap();
        (data.ino(), data.mtime(), data.mtime_nsec())
    }

    fn mode(&self, path: &str) -> u32 {
        fs::metadata(self.path(path)).unwrap().permissions().mode() & 0o777
    }
}

const LIST: &str = "config/mimeapps.list";
const ENTRY_FILE: &str = "data/applications/org.telegram.LinkHandler.tg.desktop";

fn fresh_list() -> String {
    format!("{DEFAULTS}\n{TG}={OWN};\n\n{ADDED}\n{TG}={OWN};\n")
}

fn handler_text(program: &str) -> String {
    format!("{ENTRY}Telegram\nExec={program} %u\nTryExec={program}\nNoDisplay=true\nMimeType={TG};\n")
}

#[test]
fn no_list_gets_both_groups_and_the_entry() {
    let home = Home::new();
    home.register();
    assert_eq!(home.read(LIST), fresh_list());
    assert_eq!(home.read(ENTRY_FILE), handler_text(PROGRAM));
}

#[test]
fn an_empty_list_gets_both_groups() {
    let home = Home::new();
    home.write(LIST, "");
    home.register();
    assert_eq!(home.read(LIST), fresh_list());
}

#[test]
fn a_foreign_handler_that_is_installed_keeps_the_scheme() {
    let home = Home::new();
    home.write("system/applications/other.desktop", "[Desktop Entry]\nExec=other %u\n");
    let chosen = format!("{DEFAULTS}\n{TG}=other.desktop;\n");
    home.write(LIST, &chosen);
    let before = home.stamp(LIST);
    home.register();
    assert_eq!(home.read(LIST), chosen);
    assert_eq!(home.stamp(LIST), before);
    assert!(!home.exists(ENTRY_FILE));
}

#[test]
fn a_default_that_is_hidden_or_gone_does_not_keep_the_scheme() {
    let home = Home::new();
    home.write("system/applications/hidden.desktop", "[Desktop Entry]\nHidden=true\n");
    home.write(LIST, &format!("{DEFAULTS}\n{TG}=hidden.desktop;gone.desktop;\n"));
    home.register();
    let expected = format!("{DEFAULTS}\n{TG}={OWN};hidden.desktop;gone.desktop;\n\n{ADDED}\n{TG}={OWN};\n");
    assert_eq!(home.read(LIST), expected);
}

#[test]
fn a_program_that_names_the_scheme_keeps_it_without_a_default() {
    let home = Home::new();
    home.write(
        "system/applications/other.desktop",
        &format!("[Desktop Entry]\nExec=other %u\nMimeType=text/plain;{TG};\n"),
    );
    home.register();
    assert!(!home.exists(LIST) && !home.exists(ENTRY_FILE));
}

#[test]
fn a_registration_already_there_writes_nothing() {
    let home = Home::new();
    home.register();
    let before = [home.stamp(LIST), home.stamp(ENTRY_FILE)];
    home.register();
    assert_eq!([home.stamp(LIST), home.stamp(ENTRY_FILE)], before);
}

#[test]
fn foreign_lines_keep_every_byte_and_groups_keep_their_order() {
    let home = Home::new();
    let mut list = format!("# mine \u{e9}\r\n\r\n[Other]\nx = y ;\n{ADDED}\r\ntext/plain=vim.desktop\r\n").into_bytes();
    list.extend_from_slice(b"\xff\xfe=\x80\n");
    let added = list.len();
    list.extend_from_slice(format!("{REMOVED}\n{TG}=no.desktop;\n{DEFAULTS}\n  image/png = feh.desktop ").as_bytes());
    fs::write(home.path(LIST), &list).unwrap();
    home.register();
    list.extend_from_slice(format!("\n{TG}={OWN};").as_bytes());
    list.splice(added..added, format!("{TG}={OWN};\n").into_bytes());
    assert_eq!(fs::read(home.path(LIST)).unwrap(), list);
}

#[test]
fn a_list_without_a_last_newline_stays_without_one() {
    let home = Home::new();
    home.write(LIST, &format!("{ADDED}\ntext/plain=a\n{DEFAULTS}\ntext/plain=a"));
    home.register();
    assert_eq!(home.read(LIST), format!("{ADDED}\ntext/plain=a\n{TG}={OWN};\n{DEFAULTS}\ntext/plain=a\n{TG}={OWN};"));
}

#[test]
fn a_group_that_comes_twice_gets_one_line_at_the_first_place() {
    let home = Home::new();
    home.write(LIST, &format!("{DEFAULTS}\n{TG}=a.desktop\n{ADDED}\n{DEFAULTS}\n{TG}=b.desktop;\nk=v\n"));
    home.register();
    let expected = format!("{DEFAULTS}\n{TG}={OWN};a.desktop;b.desktop;\n{ADDED}\n{TG}={OWN};\n{DEFAULTS}\nk=v\n");
    assert_eq!(home.read(LIST), expected);
}

#[test]
fn a_removed_association_is_respected() {
    let home = Home::new();
    let removed = format!("{REMOVED}\n{TG}={OWN};\n");
    home.write(LIST, &removed);
    home.register();
    assert_eq!(home.read(LIST), removed);
    assert!(!home.exists(ENTRY_FILE));
}

#[test]
fn the_entry_of_a_package_is_named_instead_of_a_second_one() {
    let home = Home::new();
    home.write("system/applications/telegram.desktop", &format!("[Desktop Entry]\nExec={PROGRAM} -- %u\n"));
    home.register();
    assert_eq!(home.read(LIST), fresh_list().replace(OWN, "telegram.desktop"));
    assert!(!home.exists(ENTRY_FILE));
}

#[test]
fn a_linked_list_is_written_through_the_link() {
    let home = Home::new();
    home.write("dotfiles/list", "");
    symlink("../dotfiles/list", home.path(LIST)).unwrap();
    home.register();
    assert_eq!(fs::read_link(home.path(LIST)).unwrap(), Path::new("../dotfiles/list"));
    assert_eq!(home.read("dotfiles/list"), fresh_list());
}

#[test]
fn a_link_to_nothing_is_replaced_by_the_entry() {
    let home = Home::new();
    fs::create_dir_all(home.path("config/autostart")).unwrap();
    symlink("../gone", home.path("config/autostart/start.desktop")).unwrap();
    assert!(home.autostart(PROGRAM, Some(true)));
    assert!(fs::read_link(home.path("config/autostart/start.desktop")).is_err() && !home.exists("config/gone"));
}

#[test]
fn a_list_linked_to_nothing_is_left_alone_and_nothing_is_written() {
    let home = Home::new();
    symlink("../dotfiles/list", home.path(LIST)).unwrap();
    home.register();
    assert_eq!(fs::read_link(home.path(LIST)).unwrap(), Path::new("../dotfiles/list"));
    assert!(!home.exists("dotfiles") && !home.exists(ENTRY_FILE));
}

#[test]
fn an_entry_linked_to_nothing_is_replaced_by_the_entry() {
    let home = Home::new();
    fs::create_dir_all(home.path("data/applications")).unwrap();
    for file in [ENTRY_FILE, "data/applications/send.desktop"] {
        symlink("../../gone", home.path(file)).unwrap();
    }
    home.register();
    home.share_as(PROGRAM);
    for file in [ENTRY_FILE, "data/applications/send.desktop"] {
        assert!(fs::read_link(home.path(file)).is_err(), "{file}");
    }
    assert!(!home.exists("gone"));
}

#[test]
fn new_folders_are_closed_to_others_and_a_list_keeps_its_rights() {
    let home = Home::new();
    home.write(LIST, "");
    fs::set_permissions(home.path(LIST), fs::Permissions::from_mode(0o640)).unwrap();
    home.register();
    assert_eq!((home.mode("data"), home.mode("data/applications"), home.mode(LIST)), (0o700, 0o700, 0o640));
}

#[test]
fn a_list_that_cannot_be_written_leaves_no_new_entry() {
    let mut home = Home::new();
    home.write("file", "kept");
    home.change("XDG_CONFIG_HOME", Some(&home.path("file")));
    home.register();
    assert!(!home.exists(ENTRY_FILE));
    assert_eq!(home.read("file"), "kept");
}

#[test]
fn the_earlier_entry_comes_back_when_the_list_cannot_be_written() {
    let mut home = Home::new();
    home.write(ENTRY_FILE, "earlier");
    home.write("file", "kept");
    home.change("XDG_CONFIG_HOME", Some(&home.path("file")));
    home.register();
    assert_eq!(home.read(ENTRY_FILE), "earlier");
}

#[test]
fn a_file_that_cannot_be_replaced_stays_whole_and_leaves_nothing_beside() {
    let home = Home::new();
    home.write("data/applications/full/inside", "kept");
    assert!(write_atomically(Path::new(&home.path("data/applications/full")), b"new").is_err());
    assert_eq!(home.read("data/applications/full/inside"), "kept");
    assert_eq!(fs::read_dir(home.path("data/applications")).unwrap().count(), 1);
}

#[test]
fn snap_writes_nothing() {
    let mut home = Home::new();
    home.change("SNAP", Some("/snap/telegram"));
    home.register();
    home.share_as(PROGRAM);
    assert!(!home.exists(LIST) && !home.exists("data") && !home.exists("marker"));
}

#[test]
fn flatpak_writes_nothing() {
    let home = Home::new();
    home.write("flatpak-info", "");
    home.register();
    home.share_as(PROGRAM);
    assert!(!home.exists(LIST) && !home.exists("data") && !home.exists("marker"));
}

#[test]
fn unset_and_relative_folders_fall_back_to_home() {
    let mut home = Home::new();
    home.change("XDG_CONFIG_HOME", None);
    home.change("XDG_DATA_HOME", Some("relative"));
    home.register();
    assert!(home.exists("home/.config/mimeapps.list"));
    assert!(home.exists("home/.local/share/applications/org.telegram.LinkHandler.tg.desktop"));
    home.autostart(PROGRAM, Some(true));
    assert!(home.exists("home/.config/autostart/start.desktop"));
}

#[test]
fn spaces_quotes_and_percent_in_the_path_are_quoted_for_the_format() {
    let home = Home::new();
    home.register_as(r#"/opt/My "Tele" $gram/100%/a\b"#);
    let entry = home.read(ENTRY_FILE);
    assert!(entry.contains(concat!("\n", r#"Exec=env "/opt/My \\"Tele\\" \\$gram/100%%/a\\\\b" %u"#, "\n")), "{entry}");
    assert!(entry.contains(concat!("\n", r#"TryExec=/opt/My "Tele" $gram/100%/a\\b"#, "\n")), "{entry}");
}

#[test]
fn a_name_the_format_cannot_hold_writes_no_handler() {
    let home = Home::new();
    for program in ["telegram", "/opt/a\nb", "/opt/a=b/telegram"] {
        home.register_as(program);
        assert!(!home.exists(LIST) && !home.exists(ENTRY_FILE), "{program:?}");
    }
}

#[test]
fn a_name_with_an_equals_sign_is_shared_through_the_shell() {
    let home = Home::new();
    home.share_as("/opt/a=b/telegram");
    let entry = home.read("data/applications/send.desktop");
    let command = r#"Exec=/bin/sh -c "exec \\"\\$0\\" \\"\\$@\\"" "/opt/a=b/telegram" --share %F"#;
    assert!(entry.contains(command), "{entry}");
}

#[test]
fn the_share_entry_is_written_once_and_follows_a_moved_program() {
    let home = Home::new();
    home.share_as("/old/telegram");
    let entry = "data/applications/send.desktop";
    assert_eq!(
        home.read(entry),
        "[Desktop Entry]\nType=Application\nName=Send\nTryExec=/old/telegram\nExec=\"/old/telegram\" --share %F\nTerminal=false\nStartupWMClass=telegram\n"
    );
    fs::remove_file(home.path(entry)).unwrap();
    home.share_as("/old/telegram");
    assert!(!home.exists(entry));
    home.write(entry, "[Desktop Entry]\nTryExec=/old/telegram\nExec=\"/old/telegram\" --share %F\n");
    home.share_as("/new/telegram");
    assert!(home.read(entry).contains("\nTryExec=/new/telegram\n"));
    assert_eq!(home.read("marker"), "/new/telegram");
}

#[test]
fn a_foreign_share_entry_stays() {
    let home = Home::new();
    home.write("data/applications/send.desktop", "mine");
    home.share_as(PROGRAM);
    assert_eq!(home.read("data/applications/send.desktop"), "mine");
}

#[test]
fn autostart_on_and_off_twice() {
    let home = Home::new();
    let entry = "config/autostart/start.desktop";
    assert!(!home.autostart(PROGRAM, None));
    home.write("config/autostart/other.desktop", "other");
    for _ in 0..2 {
        assert!(home.autostart(PROGRAM, Some(true)));
        assert_eq!(
            home.read(entry),
            format!("{ENTRY}Telegram\nTryExec={PROGRAM}\nExec=\"{PROGRAM}\"\nTerminal=false\n")
        );
    }
    for _ in 0..2 {
        assert!(!home.autostart(PROGRAM, Some(false)));
        assert!(!home.exists(entry));
    }
    assert_eq!(home.read("config/autostart/other.desktop"), "other");
}

#[test]
fn asking_for_autostart_writes_nothing() {
    let home = Home::new();
    let entry = "config/autostart/start.desktop";
    home.autostart(PROGRAM, None);
    assert!(!home.exists("config/autostart"));
    home.autostart(PROGRAM, Some(true));
    let before = home.stamp(entry);
    assert!(home.autostart(PROGRAM, None));
    assert_eq!(home.stamp(entry), before);
}

#[test]
fn autostart_reads_as_off_when_the_desktop_switched_it_off() {
    let home = Home::new();
    let entry = "config/autostart/start.desktop";
    for line in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
        home.write(entry, &format!("TryExec={PROGRAM}\r\n{line}\r\n"));
        assert!(!home.autostart(PROGRAM, None), "{line}");
    }
    home.write(entry, &format!("TryExec={PROGRAM}\r\n"));
    assert!(home.autostart(PROGRAM, None));
    assert!(!home.autostart("/moved/telegram", None));
}

#[test]
fn a_handler_whose_program_is_gone_does_not_keep_the_scheme() {
    let mut home = Home::new();
    home.write("bin/there", "");
    home.write("bin/with space", "");
    home.write("bin/plain", "");
    for name in ["there", "with space"] {
        fs::set_permissions(home.path(&format!("bin/{name}")), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let bin = home.path("bin");
    home.change("PATH", Some(&format!("/none:{bin}")));
    let cases = [
        (format!("{bin}/there"), true),
        ("there".to_string(), true),
        (format!("{bin}/with\\sspace"), true),
        (String::new(), true),
        (format!("{bin}/gone"), false),
        ("gone".to_string(), false),
        (format!("{bin}/plain"), false),
        (bin.clone(), false),
    ];
    for (program, keeps) in &cases {
        let entry = format!("[Desktop Entry]\nExec=other %u\nTryExec={program}\nMimeType={TG};\n");
        home.write("data/applications/other.desktop", &entry);
        for list in ["", "[Default Applications]\nx-scheme-handler/tg=other.desktop;\n"] {
            home.write(LIST, list);
            home.register();
            assert_eq!(home.read(LIST) == list, *keeps, "{program:?} {list:?}");
        }
    }
}

#[test]
fn an_entry_whose_program_is_gone_gives_way_to_the_next_folder() {
    let text = |more: &str| format!("[Desktop Entry]\nExec=other %u\n{more}\nMimeType={TG};\n");
    let (stale, works, hidden) = (text("TryExec=/none/other"), text("TryExec=/bin/sh"), text("Hidden=true"));
    let cases = [
        ("other.desktop", &stale, "other.desktop", &works, true),
        ("other.desktop", &stale, "other.desktop", &stale, false),
        ("old.desktop", &stale, "other.desktop", &works, true),
        ("other.desktop", &hidden, "other.desktop", &works, false),
        ("other.desktop", &stale, "other.desktop", &hidden, false),
        ("other.desktop", &works, "other.desktop", &stale, true),
    ];
    for (index, (user, first, system, second, keeps)) in cases.into_iter().enumerate() {
        for list in [String::new(), format!("{DEFAULTS}\n{TG}={user};{system};\n")] {
            let home = Home::new();
            home.write(&format!("system/applications/{system}"), second);
            home.write(&format!("data/applications/{user}"), first);
            home.write(LIST, &list);
            home.register();
            assert_eq!(home.read(LIST) == list, keeps, "case {index} {list:?}");
            assert_eq!(!home.exists(ENTRY_FILE), keeps, "case {index} {list:?}");
        }
    }
}

#[test]
fn an_entry_is_read_as_the_format_says() {
    let cases = [
        (format!("[Desktop Entry]\nMimeType = {TG};\n"), true),
        (format!("[Desktop Entry]\n[Desktop Action a]\nHidden=true\n[Desktop Entry]\nMimeType={TG};\n"), true),
        (format!("[Desktop Entry]\nHidden = true\nMimeType={TG};\n"), false),
        (format!("[Desktop Entry]\nName=Other\n[Desktop Action a]\nMimeType={TG};\n"), false),
        (format!("[Desktop Entry]\n# MimeType={TG};\nMimeType[de]={TG};\n"), false),
    ];
    for (entry, keeps) in &cases {
        let home = Home::new();
        home.write("system/applications/other.desktop", entry);
        home.register();
        assert_eq!(!home.exists(LIST), *keeps, "{entry}");
    }
    let home = Home::new();
    for line in ["Hidden = true", "X-GNOME-Autostart-enabled = false"] {
        home.write("config/autostart/start.desktop", &format!("[Desktop Entry]\nTryExec = {PROGRAM}\n{line}\n"));
        assert!(!home.autostart(PROGRAM, None), "{line}");
    }
    let action = format!("[Desktop Entry]\nTryExec = {PROGRAM}\n[Desktop Action a]\nHidden=true\n");
    home.write("config/autostart/start.desktop", &action);
    assert!(home.autostart(PROGRAM, None));
}
