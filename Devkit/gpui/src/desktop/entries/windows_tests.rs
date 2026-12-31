use super::super::test_folder::TestFolder;
use super::*;
use std::{
    collections::BTreeMap,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};
use windows_registry::Type;

const OWN: &str = "org.telegram.LinkHandler.tg";
const CAPABILITIES: &str = r"Software\org.telegram.LinkHandler\Capabilities";
const PROGRAM: &str = r"C:\Program Files\Telegram\Telegram.exe";
const MOVED: &str = r"D:\Telegram\Telegram.exe";
const OTHER: &str = r#""C:\tdesktop\Telegram.exe"  -- "%1""#;
const OTHER_LINKS: &str = r"Software\TelegramDesktop\Capabilities\UrlAssociations";
const CHOICES: [&str; 2] = [
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\tg\UserChoice",
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\tg\UserChoiceLatest\ProgId",
];
const AUTOSTART: &str = "org.telegram.Autostart";
const RUN: &str = r"Settings\Run";
const APPROVAL: &str = r"Settings\Explorer\StartupApproved\Run";

type Values = BTreeMap<(String, String), String>;

struct Registry {
    path: String,
    root: Key,
}

impl Registry {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = format!(r"Software\Loom-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let root = CURRENT_USER.create(&path).unwrap();
        Self { path, root }
    }

    fn write(&self, key: &str, name: &str, value: &str) {
        assert!(set(&self.root, &entry(key, name, value)));
    }

    fn clear(&self) {
        for key in self.root.keys().unwrap().collect::<Vec<_>>() {
            self.root.remove_tree(key).unwrap();
        }
    }

    fn restore(&self, values: &Values) {
        self.clear();
        values.iter().for_each(|((key, name), value)| self.write(key, name, value));
    }

    fn values(&self) -> Values {
        fn read(key: &Key, path: &str, all: &mut Values) {
            for (name, value) in key.values().unwrap() {
                all.insert((path.into(), name), value.try_into().unwrap());
            }
            for name in key.keys().unwrap() {
                let inner = if path.is_empty() { name.clone() } else { format!(r"{path}\{name}") };
                read(&key.open(&name).unwrap(), &inner, all);
            }
        }
        let mut all = Values::new();
        read(&self.root, "", &mut all);
        all
    }

    fn register_while(&self, program: &str, mut allowed: impl FnMut(&Entry) -> bool) -> bool {
        let links = Links { scheme: "tg", own: OWN, title: "Telegram" };
        register(&self.root, program, links, |entry| allowed(entry) && set(&self.root, entry))
    }

    fn register(&self, program: &str) -> Vec<String> {
        let mut written = Vec::new();
        let changed = self.register_while(program, |entry| {
            written.push(entry.key.clone());
            true
        });
        assert_eq!(changed, !written.is_empty());
        written
    }

    fn command(&self, class: &str) -> Option<String> {
        text(&self.root, &command_key(class), "")
    }

    fn install_other(&self) {
        for class in ["tdesktop.tg", "tg"] {
            self.write(&format!(r"{CLASSES}\{class}\DefaultIcon"), "", r#""C:\tdesktop\Telegram.exe,1""#);
            self.write(&command_key(class), "", OTHER);
        }
        self.write(OTHER_LINKS, "tg", "tdesktop.tg");
        self.write(PROGRAMS, "Telegram Desktop", r"SOFTWARE\TelegramDesktop\Capabilities");
    }

    fn autostart(&self, program: &str, on: Option<bool>) -> bool {
        autostart(&self.root, "Settings", program, AUTOSTART, on)
    }

    fn mark(&self, mark: u8) {
        let bytes = [mark, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        self.root.create(APPROVAL).unwrap().set_bytes(AUTOSTART, Type::Bytes, &bytes).unwrap();
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        _ = CURRENT_USER.remove_tree(&self.path);
    }
}

fn command(program: &str) -> Option<String> {
    Some(format!("\"{program}\" -- \"%1\""))
}

#[test]
fn the_first_registration_writes_the_handler_and_lists_the_program() {
    let registry = Registry::new();
    registry.register(PROGRAM);
    let associations = format!(r"{CAPABILITIES}\UrlAssociations");
    let mut expected = vec![
        (CAPABILITIES.to_string(), "ApplicationName", "Telegram".to_string()),
        (CAPABILITIES.to_string(), "ApplicationDescription", "Telegram".to_string()),
        (associations, "tg", OWN.to_string()),
        (PROGRAMS.to_string(), "Telegram", CAPABILITIES.to_string()),
        (r"Software\Classes\tg".to_string(), "URL Protocol", String::new()),
    ];
    for class in ["tg", OWN] {
        expected.push((format!(r"Software\Classes\{class}"), "", "URL:Telegram Link".to_string()));
        expected.push((format!(r"Software\Classes\{class}\DefaultIcon"), "", format!("{PROGRAM},0")));
        expected.push((format!(r"Software\Classes\{class}\shell\open\command"), "", command(PROGRAM).unwrap()));
    }
    let expected: Values = expected.into_iter().map(|(key, name, value)| ((key, name.to_string()), value)).collect();
    assert_eq!(registry.values(), expected);
}

#[test]
fn a_later_registration_writes_only_what_changed() {
    let registry = Registry::new();
    registry.register(PROGRAM);
    assert!(registry.register(PROGRAM).is_empty());
    let mut written = registry.register(MOVED);
    let mut expected: Vec<String> = ["tg", OWN]
        .iter()
        .flat_map(|class| [format!(r"{CLASSES}\{class}\DefaultIcon"), command_key(class)])
        .collect();
    written.sort();
    expected.sort();
    assert_eq!(written, expected);
    assert_eq!([registry.command("tg"), registry.command(OWN)], [command(MOVED), command(MOVED)]);
}

#[test]
fn the_link_of_another_program_stays_and_ours_is_listed() {
    let registry = Registry::new();
    registry.install_other();
    let before = registry.values();
    registry.register(MOVED);
    let after = registry.values();
    assert!(before.iter().all(|(place, value)| after.get(place) == Some(value)));
    assert_eq!(registry.command("tg").as_deref(), Some(OTHER));
    assert_eq!(registry.command(OWN), command(MOVED));
    assert_eq!(text(&registry.root, &format!(r"{CAPABILITIES}\UrlAssociations"), "tg").as_deref(), Some(OWN));
    assert_eq!(text(&registry.root, PROGRAMS, "Telegram").as_deref(), Some(CAPABILITIES));
}

#[test]
fn another_program_that_takes_the_link_later_keeps_it() {
    let registry = Registry::new();
    registry.register(PROGRAM);
    registry.install_other();
    assert!(registry.register(PROGRAM).is_empty());
    registry.register(MOVED);
    assert_eq!(registry.command("tg").as_deref(), Some(OTHER));
    assert_eq!(registry.command(OWN), command(MOVED));
}

#[test]
fn a_choice_of_the_person_is_left_alone() {
    let registry = Registry::new();
    for (choice, chosen) in CHOICES.into_iter().flat_map(|choice| [(choice, "tdesktop.tg"), (choice, "")]) {
        registry.clear();
        registry.write(choice, "ProgId", chosen);
        registry.install_other();
        registry.register(PROGRAM);
        assert_eq!(registry.command("tg").as_deref(), Some(OTHER));
        assert_eq!(text(&registry.root, choice, "ProgId").as_deref(), Some(chosen));
        assert_eq!(registry.command(OWN), command(PROGRAM));
    }
}

#[test]
fn a_moved_program_is_updated_after_a_choice() {
    let registry = Registry::new();
    registry.register(PROGRAM);
    registry.write(CHOICES[0], "ProgId", "tg");
    registry.register(MOVED);
    assert_eq!(registry.command("tg"), command(MOVED));
}

#[test]
fn a_missing_handler_is_written_again() {
    let registry = Registry::new();
    registry.register(PROGRAM);
    let complete = registry.values();
    for class in ["tg", OWN] {
        registry.root.remove_tree(format!(r"{CLASSES}\{class}")).unwrap();
        registry.register(PROGRAM);
        assert_eq!(registry.values(), complete, "{class}");
    }
}

#[test]
fn the_command_keeps_every_character_of_the_path() {
    let registry = Registry::new();
    for (path, program) in [
        (r"C:\Program Files (x86)\it's & Co, Ltd\Telegram.exe", r"C:\Program Files (x86)\it's & Co, Ltd\Telegram.exe"),
        (r"C:\50% off\%1 %TEMP% %%\Telegram.exe", r"C:\50% off\%1 %TEMP% %%\Telegram.exe"),
        ("C:\\Телеграм\\e\u{301}.exe", "C:\\Телеграм\\e\u{301}.exe"),
        (r"\\server\share\Telegram.exe", r"\\server\share\Telegram.exe"),
        (r"\\?\C:\Telegram\a.exe", r"C:\Telegram\a.exe"),
        (r"\\?\UNC\server\share\a.exe", r"\\server\share\a.exe"),
        ("C:/a b/\u{301}c.exe", "C:\\a b\\\u{301}c.exe"),
    ] {
        registry.register(path);
        assert_eq!(registry.command("tg"), command(program));
        let icon = text(&registry.root, r"Software\Classes\tg\DefaultIcon", "");
        assert_eq!(icon, Some(format!("{program},0")));
    }
}

#[test]
fn nothing_is_written_without_a_whole_path() {
    let registry = Registry::new();
    for path in [
        "",
        "Telegram.exe",
        r"..\Telegram.exe",
        "C:Telegram.exe",
        r"\Telegram.exe",
        "C:\\a\"b\\Telegram.exe",
        "C:\\a\"\u{301}\\Telegram.exe",
        "C:\\a\nb\\Telegram.exe",
    ] {
        assert!(registry.register(path).is_empty(), "{path}");
        assert!(!registry.autostart(path, Some(true)), "{path}");
    }
    assert!(registry.values().is_empty());
}

#[test]
fn an_interrupted_registration_is_completed_by_the_next_one() {
    let registry = Registry::new();
    registry.install_other();
    let other = registry.values();
    let count = registry.register(PROGRAM).len();
    let first = registry.values();
    registry.register(MOVED);
    let second = registry.values();
    let interrupted = |program: &str, limit: usize| {
        let mut left = limit;
        let changed = registry.register_while(program, |_| {
            let allowed = left > 0;
            left = left.saturating_sub(1);
            allowed
        });
        assert_eq!(changed, limit > 0);
    };
    for limit in 0..count {
        registry.restore(&other);
        interrupted(PROGRAM, limit);
        assert_eq!(registry.command("tg").as_deref(), Some(OTHER));
        registry.register(PROGRAM);
        assert_eq!(registry.values(), first, "{limit}");
    }
    for limit in 0..2 {
        registry.restore(&first);
        interrupted(MOVED, limit);
        registry.register(MOVED);
        assert_eq!(registry.values(), second, "{limit}");
    }
    registry.clear();
    registry.register(PROGRAM);
    let (alone, count) = (registry.values(), registry.register(MOVED).len());
    let moved = registry.values();
    for limit in 0..count {
        registry.restore(&alone);
        interrupted(MOVED, limit);
        registry.register(MOVED);
        assert_eq!(registry.values(), moved, "{limit}");
    }
}

#[test]
fn the_link_is_not_taken_when_the_handler_cannot_be_written() {
    let registry = Registry::new();
    let refused = format!(r"{CLASSES}\{OWN}");
    registry.register_while(PROGRAM, |entry| entry.key != refused);
    assert_eq!(registry.command("tg"), None);
}

#[test]
fn a_value_is_read_as_it_was_written() {
    let registry = Registry::new();
    let long = "a".repeat(5_000);
    let command = r#""C:\Телеграм 1\App.exe" -- "%1""#;
    assert_eq!(text(&registry.root, "shell", ""), None);
    for (name, value) in [("", command), ("URL Protocol", ""), ("long", &long)] {
        registry.write("shell", name, value);
        assert_eq!(text(&registry.root, "shell", name).as_deref(), Some(value));
    }
    assert_eq!(text(&registry.root, "shell", "other"), None);
    registry.root.set_expand_string("", r"%TEMP%\a.exe").unwrap();
    assert_eq!(registry.root.get_string("").unwrap(), r"%TEMP%\a.exe");
    assert!(!processes::is_packaged());
}

struct Person {
    folder: TestFolder,
    marker: String,
}

impl Person {
    fn new() -> Self {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path("SendTo")).unwrap();
        let marker = folder.path("marker");
        Self { folder, marker }
    }

    fn share_in(&self, folder: &str, program: &str) {
        let title = "Send the files to Telegram";
        let entry = Share { file: "Telegram.lnk", title, option: "--share", marker: &self.marker, icon: None };
        share(Path::new(&self.folder.path(folder)), program, entry);
    }

    fn share(&self, program: &str) {
        self.share_in("SendTo", program);
    }

    fn shortcut(&self) -> Option<Vec<u8>> {
        fs::read(self.folder.path("SendTo/Telegram.lnk")).ok()
    }

    fn marked(&self) -> Option<String> {
        fs::read_to_string(&self.marker).ok()
    }
}

#[test]
fn windows_starts_the_program_with_the_option_and_the_file() {
    let person = Person::new();
    person.folder.write("Телеграм & 100% #1/Telegram.cmd", "@echo %1 %2>\"%~dp0got\"");
    person.folder.write("marker", "");
    fs::write(person.folder.path("SendTo/Telegram.lnk"), wide("--share")).unwrap();
    person.share(&person.folder.path("Телеграм & 100% #1/Telegram.cmd"));
    let shortcut = person.folder.path("SendTo/Telegram.lnk");
    let script = format!("Start-Process -Wait -WindowStyle Hidden '{shortcut}' picture.png");
    let shell = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    assert!(Command::new(shell).args(["-NoProfile", "-NonInteractive", "-Command", &script]).status().unwrap().success());
    let got = fs::read_to_string(person.folder.path("Телеграм & 100% #1/got")).unwrap();
    assert_eq!(got, "--share picture.png\r\n");
}

#[test]
fn without_a_folder_or_a_path_nothing_is_shared_and_it_is_tried_again() {
    let person = Person::new();
    person.share_in("missing", PROGRAM);
    person.share("Telegram.exe");
    person.share(&format!(r"C:\{}\Telegram.exe", "a".repeat(256)));
    assert_eq!((person.shortcut(), person.marked()), (None, None));
    person.share(PROGRAM);
    assert!(person.shortcut().is_some_and(|data| contains(&data, PROGRAM)));
    assert_eq!(person.marked().as_deref(), Some(PROGRAM));
    let left = fs::read_dir(person.folder.path("SendTo")).unwrap().count();
    assert_eq!(left, 1);
}

#[test]
fn the_shared_entry_follows_a_moved_program_and_stays_deleted() {
    let person = Person::new();
    person.folder.write("old/Telegram.exe", "");
    let old = person.folder.path("old/Telegram.exe").replace('/', r"\");
    person.share(&old);
    let first = person.shortcut();
    person.share(MOVED);
    assert_eq!(person.shortcut(), first);
    fs::remove_file(&old).unwrap();
    person.share(MOVED);
    assert!(person.shortcut().is_some_and(|data| contains(&data, MOVED) && !contains(&data, &old)));
    assert_eq!(person.marked().as_deref(), Some(MOVED));
    fs::remove_file(person.folder.path("SendTo/Telegram.lnk")).unwrap();
    person.share(MOVED);
    assert_eq!(person.shortcut(), None);
}

#[test]
fn a_foreign_shared_entry_stays() {
    let person = Person::new();
    fs::write(person.folder.path("SendTo/Telegram.lnk"), "foreign").unwrap();
    person.share(PROGRAM);
    person.share(MOVED);
    assert_eq!(person.shortcut().as_deref(), Some(b"foreign".as_slice()));
}

#[test]
fn autostart_follows_the_switch_and_the_task_manager() {
    let registry = Registry::new();
    assert!(!registry.autostart(PROGRAM, None));
    assert!(registry.values().is_empty());
    assert!(registry.autostart(&PROGRAM.replace('\\', "/"), Some(true)));
    assert_eq!(text(&registry.root, RUN, AUTOSTART), Some(format!("\"{PROGRAM}\"")));
    assert!(!registry.autostart(MOVED, None));
    for (mark, on) in [(2, true), (3, false), (6, true), (7, false)] {
        registry.mark(mark);
        assert_eq!(registry.autostart(PROGRAM, None), on, "{mark}");
    }
    assert!(registry.autostart(PROGRAM, Some(true)));
    for (command, on) in [
        (format!("\"{}\" --hidden", PROGRAM.to_uppercase()), true),
        (format!("\"{PROGRAM}.old\""), false),
        (PROGRAM.to_string(), false),
    ] {
        registry.write(RUN, AUTOSTART, &command);
        assert_eq!(registry.autostart(PROGRAM, None), on, "{command}");
    }
    registry.write(RUN, "Telegram Desktop", "A");
    registry.mark(2);
    assert!(!registry.autostart(PROGRAM, Some(false)));
    let left: Vec<_> = registry.values().into_iter().collect();
    assert_eq!(left, [((RUN.to_string(), "Telegram Desktop".to_string()), "A".to_string())]);
}

#[test]
fn a_command_longer_than_260_characters_does_not_start() {
    let registry = Registry::new();
    let longest = format!(r"C:\{}", "a".repeat(255));
    assert!(registry.autostart(&longest, Some(true)));
    assert!(!registry.autostart(&format!("{longest}a"), Some(true)));
}
