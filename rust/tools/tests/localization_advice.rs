#![forbid(unsafe_code)]

use loom_tools::check::Environment;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "loom-l10n-advice-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_unknown_key_names_a_near_key_or_the_plural_call() {
    let dir = Folder::new();
    let env = Environment {
        strings: [
            ("Settings.Title".to_owned(), "Settings".to_owned()),
            ("Abcd".to_owned(), "left".to_owned()),
            ("Abce".to_owned(), "right".to_owned()),
            ("Chat.Members_other".to_owned(), "%d members".to_owned()),
            ("Chat.Members_one".to_owned(), "%d member".to_owned()),
            ("Chat.Base".to_owned(), "Base".to_owned()),
            ("Chat.Member".to_owned(), "Member".to_owned()),
            ("Chat.Title".to_owned(), "Title".to_owned()),
            ("Chat.Titles".to_owned(), "Titles".to_owned()),
            ("Menu.Open".to_owned(), "Open".to_owned()),
            ("Only_one".to_owned(), "%d only".to_owned()),
            ("Count_countable".to_owned(), "%d counts".to_owned()),
        ]
        .into_iter()
        .collect(),
        ..Environment::default()
    };
    let file = dir.write(
        "screen.loom",
        r#"VStack {
    Text(l10n("Settings.Titel"))
    Text(l10n("Chat.Memberz"))
    Text(l10n("Chat.Members"))
    Text(l10nPlural("Chat.Base", 2))
    Text(l10n("AbcX"))
    Text(l10n("Missing.Key"))
    Text(l10n("chat.title"))
    Text(l10n("menu.open"))
    Text(l10nPlural("Only", 2))
    Text(l10n("Count"))
}"#,
    );
    let report = env.check(&file).unwrap().json();
    for (line, message) in [
        (2, "unknown localization key Settings.Titel (did you mean Settings.Title?)"),
        (3, "unknown localization key Chat.Memberz (did you mean Chat.Member?)"),
        (4, "unknown localization key Chat.Members (this key only has plural forms; call l10nPlural(\"Chat.Members\", count))"),
        (5, "unknown localization key Chat.Base_other (Chat.Base has no plural form; call l10n(\"Chat.Base\") or add Chat.Base_other)"),
        (6, "unknown localization key AbcX"),
        (7, "unknown localization key Missing.Key"),
        (8, "unknown localization key chat.title (did you mean Chat.Title?)"),
        (9, "unknown localization key menu.open (did you mean Menu.Open?)"),
        (10, "unknown localization key Only_other (Only has no plural form; add Only_other)"),
        (11, "unknown localization key Count"),
    ] {
        assert!(report.contains(&format!("\"line\":{line},")), "{report}");
        let encoded = message.replace('"', "\\\"");
        assert!(report.contains(&format!("\"message\":\"{encoded}\"")), "{message}\n{report}");
    }
}
