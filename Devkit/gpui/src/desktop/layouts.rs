use super::audio::lock;
use gpui::App;
use safer_ffi::prelude::*;
use std::{cell::Cell, sync::Mutex};

#[derive(Clone, Debug, PartialEq)]
struct Languages {
    layout: u64,
    all: Vec<String>,
    selected: Option<String>,
}

static LANGUAGES: Mutex<Languages> = Mutex::new(Languages { layout: 0, all: Vec::new(), selected: None });

thread_local! {
    static CHANGED: Cell<Option<extern "C" fn()>> = const { Cell::new(None) };
}

fn language(layout: u64, tag: &str) -> Option<String> {
    let code = tag.split(['-', '_']).next()?.to_ascii_lowercase();
    let is_known = matches!(code.len(), 2 | 3) && code.bytes().all(|letter| letter.is_ascii_lowercase()) && !["und", "mul", "mis", "zxx"].contains(&code.as_str());
    (layout != 0 && is_known).then_some(code)
}

fn languages(installed: &[(u64, String)], (layout, tag): (u64, String)) -> Languages {
    let selected = language(layout, &tag);
    let found = installed.iter().map(|(other, tag)| if *other == layout { selected.clone() } else { language(*other, tag) });
    let mut all = Vec::new();
    for language in found.chain([selected.clone()]).flatten() {
        if !all.contains(&language) {
            all.push(language);
        }
    }
    Languages { layout, all, selected }
}

fn refresh() -> bool {
    let now = languages(&loom_win32_shell::layouts(), loom_win32_shell::active_layout());
    let mut known = lock(&LANGUAGES);
    let changed = *known != now;
    *known = now;
    changed
}

pub fn watch(cx: &mut App) {
    cx.on_keyboard_layout_change(|_| {
        if refresh() && let Some(changed) = CHANGED.get() {
            changed();
        }
    })
    .detach();
}

#[ffi_export]
pub fn loom_keyboard_observe(changed: extern "C" fn()) {
    CHANGED.set(Some(changed));
    refresh();
}

#[ffi_export]
pub fn loom_keyboard_languages(found: extern "C" fn(char_p::Raw, bool)) {
    let Languages { all, selected, .. } = lock(&LANGUAGES).clone();
    for language in all {
        let is_selected = selected.as_ref() == Some(&language);
        if let Ok(language) = char_p::Box::try_from(language) {
            found(language.as_ref().into(), is_selected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: u64 = 0x0409_0409;
    const UK: u64 = 0x0809_0809;
    const RU: u64 = 0x0419_0419;
    const PASSING: u64 = 0x2000;

    fn found(installed: &[(u64, &str)], active: (u64, &str)) -> (String, Option<String>) {
        let installed: Vec<_> = installed.iter().map(|(layout, tag)| (*layout, (*tag).to_owned())).collect();
        let languages = languages(&installed, (active.0, active.1.to_owned()));
        (languages.all.join(","), languages.selected)
    }

    #[test]
    fn a_tag_names_a_language_or_nothing() {
        for (tag, code) in [("en-US", "en"), ("sr-Latn-RS", "sr"), ("it_IT", "it"), ("CHR-Cher-US", "chr"), ("de", "de")] {
            assert_eq!(language(US, tag).as_deref(), Some(code), "{tag}");
            assert_eq!(language(0, tag), None, "{tag}");
        }
        for tag in ["", "und", "zxx-US", "root", "x-custom", "f1-FR", "фр-FR"] {
            assert_eq!(language(US, tag), None, "{tag}");
        }
    }

    #[test]
    fn each_language_is_listed_once_and_the_active_layout_may_come_first() {
        let (us, uk, ru) = ((US, "en-US"), (UK, "en-GB"), (RU, "ru-RU"));
        assert_eq!(found(&[us, uk], uk), ("en".into(), Some("en".into())));
        assert_eq!(found(&[us, uk], ru), ("en,ru".into(), Some("ru".into())));
        assert_eq!(found(&[ru, uk], ru), ("ru,en".into(), Some("ru".into())));
        assert_eq!(found(&[], (0, "")), (String::new(), None));
    }

    #[test]
    fn the_active_layout_names_a_handle_that_was_used_before() {
        let installed = [(US, "en-US"), (PASSING, "fr-FR")];
        assert_eq!(found(&installed, (PASSING, "it-IT")), ("en,it".into(), Some("it".into())));
        assert_eq!(found(&installed, (PASSING, "")), ("en".into(), None));
    }

    #[test]
    fn another_layout_of_the_same_language_is_a_change() {
        let active = |layout, tag: &str| languages(&[(US, "en-US".into()), (UK, "en-GB".into())], (layout, tag.to_owned()));
        assert_eq!(active(US, "en-US"), active(US, "en-US"));
        assert_ne!(active(US, "en-US"), active(UK, "en-GB"));
    }

    #[test]
    fn the_system_names_a_language_and_a_second_look_changes_nothing() {
        refresh();
        assert!(!refresh());
        let known = lock(&LANGUAGES).clone();
        assert!(known.selected.is_some_and(|selected| known.all.contains(&selected)));
    }
}
