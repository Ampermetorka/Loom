use super::{desktop_program::LoomDesktopProgram, pasteboard::windows::clean_path, processes};
use safer_ffi::prelude::*;
use std::{env, fs, io, path::Path};
use windows_registry::{CURRENT_USER, Key};

const CLASSES: &str = r"Software\Classes";
const PROGRAMS: &str = r"Software\RegisteredApplications";
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion";
const SEND_TO: &str = r"Microsoft\Windows\SendTo";
const LONGEST: usize = 260;
const SHORTCUT: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
const HAS_NAME: u32 = 1 << 2;
const HAS_FOLDER: u32 = 1 << 4;
const HAS_ARGUMENTS: u32 = 1 << 5;
const HAS_ICON: u32 = 1 << 6;
const IS_UNICODE: u32 = 1 << 7;
const HAS_TARGET: u32 = 1 << 9;
const TARGET_SIZE: u32 = 0x314;
const TARGET_BLOCK: u32 = 0xa000_0001;

#[derive(Clone, Copy)]
struct Links<'a> {
    scheme: &'a str,
    own: &'a str,
    title: &'a str,
}

#[derive(Clone, Copy)]
struct Share<'a> {
    file: &'a str,
    title: &'a str,
    option: &'a str,
    marker: &'a str,
    icon: Option<&'a str>,
}

struct Entry {
    key: String,
    name: String,
    value: String,
}

fn entry(key: &str, name: &str, value: &str) -> Entry {
    Entry { key: key.into(), name: name.into(), value: value.into() }
}

fn text(root: &Key, key: &str, name: &str) -> Option<String> {
    root.open(key).and_then(|key| key.get_string(name)).ok()
}

fn set(root: &Key, entry: &Entry) -> bool {
    root.create(&entry.key).and_then(|key| key.set_string(&entry.name, &entry.value)).is_ok()
}

fn program(executable: &str) -> Option<String> {
    clean_path(&executable.replace('/', r"\")).filter(|program| !program.contains('"'))
}

fn command_key(class: &str) -> String {
    format!(r"{CLASSES}\{class}\shell\open\command")
}

fn description(class: &str, title: &str, program: &str) -> [Entry; 2] {
    let key = format!(r"{CLASSES}\{class}");
    let icon = format!(r"{key}\DefaultIcon");
    [entry(&key, "", &format!("URL:{title} Link")), entry(&icon, "", &format!("{program},0"))]
}

fn link_entries(root: &Key, program: &str, links: Links) -> Vec<Entry> {
    let Links { scheme, own, title } = links;
    let id = own.strip_suffix(scheme).and_then(|id| id.strip_suffix('.')).unwrap_or(own);
    let capabilities = format!(r"Software\{id}\Capabilities");
    let command = format!("\"{program}\" -- \"%1\"");
    let registered = text(root, &command_key(own), "");
    let current = text(root, &command_key(scheme), "");
    let mut entries = vec![
        entry(&capabilities, "ApplicationName", title),
        entry(&capabilities, "ApplicationDescription", title),
        entry(&format!(r"{capabilities}\UrlAssociations"), scheme, own),
        entry(PROGRAMS, title, &capabilities),
    ];
    entries.extend(description(own, title, program));
    if current.is_none() || current == registered {
        entries.push(entry(&format!(r"{CLASSES}\{scheme}"), "URL Protocol", ""));
        entries.extend(description(scheme, title, program));
        entries.push(entry(&command_key(scheme), "", &command));
    }
    entries.push(entry(&command_key(own), "", &command));
    entries
}

fn register(root: &Key, executable: &str, links: Links, mut write: impl FnMut(&Entry) -> bool) -> bool {
    let Some(program) = program(executable) else {
        return false;
    };
    let mut changed = false;
    for entry in link_entries(root, &program, links) {
        if text(root, &entry.key, &entry.name).as_ref() == Some(&entry.value) {
            continue;
        }
        if !write(&entry) {
            break;
        }
        changed = true;
    }
    changed
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn shortcut(program: &str, folder: &str, share: Share) -> Vec<u8> {
    let flags = HAS_NAME | HAS_FOLDER | HAS_ARGUMENTS | HAS_ICON | IS_UNICODE | HAS_TARGET;
    let mut data = 0x4c_u32.to_le_bytes().to_vec();
    data.extend(SHORTCUT);
    data.extend(flags.to_le_bytes());
    data.extend([0; 36]);
    data.extend(1_u32.to_le_bytes());
    data.extend([0; 12]);
    for text in [share.title, folder, share.option, share.icon.unwrap_or(program)] {
        let text = wide(text);
        data.extend(((text.len() / 2) as u16).to_le_bytes());
        data.extend(text);
    }
    data.extend(TARGET_SIZE.to_le_bytes());
    data.extend(TARGET_BLOCK.to_le_bytes());
    let mut narrow: Vec<u8> = program.chars().map(|letter| if letter.is_ascii() { letter as u8 } else { b'?' }).collect();
    narrow.resize(LONGEST, 0);
    let mut target = wide(program);
    target.resize(LONGEST * 2, 0);
    data.extend(narrow);
    data.extend(target);
    data.extend([0; 4]);
    data
}

fn contains(data: &[u8], text: &str) -> bool {
    let text = wide(text);
    !text.is_empty() && data.windows(text.len()).any(|window| window == text)
}

fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let beside = path.with_extension(format!("{}.new", std::process::id()));
    let written = fs::write(&beside, data).and_then(|()| fs::rename(&beside, path));
    if written.is_err() {
        _ = fs::remove_file(&beside);
    }
    written
}

fn share(folder: &Path, executable: &str, share: Share) {
    let program = executable.replace('/', r"\");
    let Some((place, _)) = program.rsplit_once('\\') else {
        return;
    };
    if program.encode_utf16().count() >= LONGEST || !folder.is_dir() {
        return;
    }
    let path = folder.join(share.file);
    let former = fs::read_to_string(share.marker).ok();
    let ours = fs::read(&path).is_ok_and(|found| {
        let names = [Some(program.as_str()), former.as_deref()];
        contains(&found, share.option)
            && (former.as_deref() == Some("") || names.into_iter().flatten().any(|name| contains(&found, name)))
    });
    let new = former.is_none() && !path.exists();
    let lost = ours && !former.as_ref().is_some_and(|program| Path::new(program).exists());
    if (new || lost) && replace(&path, &shortcut(&program, place, share)).is_err() {
        return;
    }
    if former.is_none() || lost {
        _ = fs::write(share.marker, &program);
    }
}

fn autostart(root: &Key, settings: &str, executable: &str, name: &str, on: Option<bool>) -> bool {
    let command = program(executable).map(|program| format!("\"{program}\""));
    let Some(command) = command.filter(|command| command.encode_utf16().count() <= LONGEST) else {
        return false;
    };
    let run = format!(r"{settings}\Run");
    let approval = format!(r"{settings}\Explorer\StartupApproved\Run");
    if let Some(on) = on {
        for key in [&run, &approval] {
            _ = root.options().read().write().open(key).and_then(|key| key.remove_value(name));
        }
        if on {
            set(root, &entry(&run, name, &command));
        }
    }
    let mark = root.open(&approval).and_then(|key| key.get_value(name));
    let is_off = mark.is_ok_and(|mark| mark.first().is_some_and(|mark| mark & 1 == 1));
    !is_off && text(root, &run, name).is_some_and(|text| text.to_lowercase().starts_with(&command.to_lowercase()))
}

#[ffi_export]
pub fn loom_desktop_register<'a>(program: &'a LoomDesktopProgram<'a>) {
    let executable = program.executable.to_str();
    let links = Links {
        scheme: program.scheme.to_str(),
        own: program.handler_file.to_str(),
        title: program.handler_title.to_str(),
    };
    if !processes::is_packaged() && register(CURRENT_USER, executable, links, |entry| set(CURRENT_USER, entry)) {
        loom_win32_shell::associations_changed();
    }
    let data = env::var_os("APPDATA").filter(|data| !data.is_empty() && !program.share_file.to_str().is_empty());
    if let Some(data) = data {
        let entry = Share {
            file: program.share_file.to_str(),
            title: program.share_title.to_str(),
            option: program.share_option.to_str(),
            marker: program.share_marker.to_str(),
            icon: program.share_icon.map(|icon| icon.to_str()),
        };
        share(&Path::new(&data).join(SEND_TO), executable, entry);
    }
}

#[ffi_export]
pub fn loom_desktop_autostart(
    executable: char_p::Ref<'_>,
    _home: char_p::Ref<'_>,
    file: char_p::Ref<'_>,
    _title: char_p::Ref<'_>,
    on: Option<&'_ bool>,
) -> bool {
    autostart(CURRENT_USER, SETTINGS, executable.to_str(), file.to_str(), on.copied())
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
