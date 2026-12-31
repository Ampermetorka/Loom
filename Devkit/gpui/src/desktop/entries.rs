use super::desktop_program::LoomDesktopProgram;
use safer_ffi::prelude::*;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=";
const DEFAULTS: &str = "[Default Applications]";
const ADDED: &str = "[Added Associations]";
const REMOVED: &str = "[Removed Associations]";

#[derive(Clone, Copy)]
struct Desktop<'a> {
    home: &'a str,
    variables: &'a dyn Fn(&str) -> Option<String>,
    flatpak_info: &'a Path,
}

#[derive(Clone, Copy)]
struct Links<'a> {
    scheme: &'a str,
    own: &'a str,
    installed: &'a str,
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

#[derive(Clone, Copy)]
struct Autostart<'a> {
    file: &'a str,
    title: &'a str,
    on: Option<bool>,
}

impl Desktop<'_> {
    fn directory(&self, variable: &str, fallback: &str) -> String {
        (self.variables)(variable)
            .filter(|path| path.starts_with('/'))
            .unwrap_or_else(|| format!("{}{fallback}", self.home))
    }

    fn config(&self) -> String {
        self.directory("XDG_CONFIG_HOME", "/.config")
    }

    fn data(&self) -> String {
        self.directory("XDG_DATA_HOME", "/.local/share")
    }

    fn data_directories(&self) -> Vec<String> {
        let system = (self.variables)("XDG_DATA_DIRS").filter(|path| !path.is_empty());
        let system = system.as_deref().unwrap_or("/usr/local/share:/usr/share");
        [self.data()].into_iter().chain(system.split(':').filter(|path| !path.is_empty()).map(String::from)).collect()
    }

    fn sandboxed(&self) -> bool {
        (self.variables)("SNAP").is_some_and(|snap| !snap.is_empty()) || self.flatpak_info.exists()
    }

    fn register(&self, executable: &str, links: Links) {
        if self.sandboxed() {
            return;
        }
        let kind = format!("x-scheme-handler/{}", links.scheme);
        let path = format!("{}/mimeapps.list", self.config());
        let exists = fs::symlink_metadata(&path).is_ok();
        if exists && !writable(&path) {
            return;
        }
        let Ok(contents) = (if exists { fs::read(&path) } else { Ok(Vec::new()) }) else {
            return;
        };
        let mut list = Associations::new(&contents);
        let installed = self.entry(links.installed).filter(|lines| runs(lines, executable)).map(|_| links.installed);
        let id = installed.unwrap_or(links.own);
        let defaults = list.applications(&kind, DEFAULTS);
        let added = list.applications(&kind, ADDED);
        let ours = |name: &str| installed == Some(name) || name == links.own;
        let allowed = match defaults.iter().find(|name| ours(name) || self.entry(name).is_some()) {
            Some(chosen) => ours(chosen),
            None => added.iter().any(|name| ours(name)) || !self.opened(&kind, &ours),
        };
        if !allowed || list.applications(&kind, REMOVED).iter().any(|name| name == id) {
            return;
        }
        let entry_path = format!("{}/applications/{id}", self.data());
        let previous = if installed.is_none() { fs::read(&entry_path).ok() } else { None };
        let mut changed = false;
        if installed.is_none() {
            let Some(entry) = handler_entry(executable, links.title, &kind) else {
                return;
            };
            changed = previous.as_ref() != Some(&entry);
            if changed && !replace(&entry_path, &entry) {
                return;
            }
        }
        let registered = added.iter().any(|name| name == id);
        if !defaults.is_empty() && registered {
            return;
        }
        let first = [id].into_iter().chain(defaults.iter().map(String::as_str).filter(|name| *name != id));
        list.set(&first.collect::<Vec<_>>(), &kind, DEFAULTS);
        if !registered {
            let all = added.iter().map(String::as_str).chain([id]);
            list.set(&all.collect::<Vec<_>>(), &kind, ADDED);
        }
        if !replace(&path, &list.bytes()) && changed {
            match previous {
                Some(previous) => _ = replace(&entry_path, &previous),
                None => _ = fs::remove_file(&entry_path),
            }
        }
    }

    fn entry(&self, id: &str) -> Option<Vec<String>> {
        for folder in self.data_directories() {
            let Ok(data) = fs::read(format!("{folder}/applications/{id}")) else {
                continue;
            };
            let lines = lines(&data);
            if values(&lines, "Hidden").any(|value| value == "true") {
                return None;
            }
            if values(&lines, "TryExec").all(|program| self.found(&unescaped(program))) {
                return Some(lines);
            }
        }
        None
    }

    fn found(&self, program: &str) -> bool {
        let runs = |path: &Path| path.is_file() && rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok();
        if program.is_empty() || program.starts_with('/') {
            return program.is_empty() || runs(Path::new(program));
        }
        (self.variables)("PATH").is_none_or(|path| path.split(':').any(|folder| runs(&Path::new(folder).join(program))))
    }

    fn opened(&self, kind: &str, ours: &dyn Fn(&str) -> bool) -> bool {
        let names = self
            .data_directories()
            .into_iter()
            .filter_map(|folder| fs::read_dir(format!("{folder}/applications")).ok());
        names.flatten().flatten().any(|found| {
            let Ok(id) = found.file_name().into_string() else {
                return false;
            };
            id.ends_with(".desktop")
                && !ours(&id)
                && self.entry(&id).is_some_and(|lines| {
                    values(&lines, "MimeType").any(|types| types.split(';').any(|name| name == kind))
                })
        })
    }

    fn share(&self, executable: &str, share: Share) {
        let identity = |program: &str| {
            share_command(program)
                .map(|(command, path)| format!("\nTryExec={path}\nExec={command} {} %F\n", share.option))
        };
        let Some(command) = identity(executable).filter(|_| !self.sandboxed()) else {
            return;
        };
        let folder = format!("{}/applications", self.data());
        let path = format!("{folder}/{}", share.file);
        let former = fs::read_to_string(share.marker).ok();
        let ours = fs::read(&path).is_ok_and(|found| {
            let names = [Some(executable), former.as_deref()].into_iter().flatten().filter_map(identity);
            contains(&found, share.option) && names.into_iter().any(|name| contains(&found, &name))
        });
        let new = former.is_none() && !Path::new(&path).exists();
        let lost = ours && !former.as_ref().is_some_and(|program| Path::new(program).exists());
        if new || lost {
            let picture = share.icon.and_then(escaped_path).map(|icon| format!("Icon={icon}\n")).unwrap_or_default();
            let entry = format!("{ENTRY}{}{command}{picture}Terminal=false\nStartupWMClass=telegram\n", share.title);
            if create_folders(Path::new(&folder)).is_err()
                || write_atomically(Path::new(&path), entry.as_bytes()).is_err()
            {
                return;
            }
        }
        if former.is_none() || lost {
            _ = fs::write(share.marker, executable);
        }
    }

    fn autostart(&self, executable: &str, autostart: Autostart) -> bool {
        let path = format!("{}/autostart/{}", self.config(), autostart.file);
        let program = command(executable, true);
        match (autostart.on, &program) {
            (None, _) => {}
            (Some(true), Some((command, program))) => {
                let entry = format!("{ENTRY}{}\nTryExec={program}\nExec={command}\nTerminal=false\n", autostart.title);
                replace(&path, entry.as_bytes());
            }
            _ => _ = fs::remove_file(&path),
        }
        let Some((_, program)) = program else {
            return false;
        };
        let Ok(data) = fs::read(&path) else {
            return false;
        };
        let lines = lines(&data);
        let has = |key: &str, wanted: &str| values(&lines, key).any(|value| value == wanted);
        has("TryExec", spaces_trimmed(&program)) && !has("Hidden", "true") && !has("X-GNOME-Autostart-enabled", "false")
    }
}

struct Associations(Vec<Vec<u8>>);

struct Found {
    applications: Vec<String>,
    entries: Vec<usize>,
    end: Option<usize>,
}

impl Associations {
    fn new(data: &[u8]) -> Self {
        Self(data.split(|byte| *byte == b'\n').map(<[u8]>::to_vec).collect())
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.join(&b'\n')
    }

    fn applications(&self, kind: &str, group: &str) -> Vec<String> {
        self.find(kind, group).applications
    }

    fn set(&mut self, applications: &[&str], kind: &str, group: &str) {
        let found = self.find(kind, group);
        let line = format!("{kind}={};", applications.join(";")).into_bytes();
        for &index in found.entries.iter().rev() {
            self.0.remove(index);
        }
        if let Some(index) = found.entries.first().copied().or(found.end) {
            return self.0.insert(index, line);
        }
        if self.0.last().is_some_and(Vec::is_empty) {
            self.0.pop();
        }
        if !self.0.is_empty() {
            self.0.push(Vec::new());
        }
        self.0.extend([group.as_bytes().to_vec(), line, Vec::new()]);
    }

    fn find(&self, kind: &str, group: &str) -> Found {
        let mut found = Found { applications: Vec::new(), entries: Vec::new(), end: None };
        let mut inside = false;
        for (index, line) in self.0.iter().enumerate() {
            let text = String::from_utf8_lossy(line);
            let text = text.trim_matches(space);
            if text.starts_with('[') {
                inside = text == group;
                if inside {
                    found.end = Some(index + 1);
                }
            } else if let Some((key, value)) = text.split_once('=').filter(|_| inside) {
                found.end = Some(index + 1);
                if spaces_trimmed(key) == kind {
                    found.entries.push(index);
                    found.applications.extend(
                        value.split(';').filter(|name| !name.is_empty()).map(|name| spaces_trimmed(name).to_string()),
                    );
                }
            }
        }
        found
    }
}

fn newline(character: char) -> bool {
    matches!(character, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn space(character: char) -> bool {
    character.is_whitespace() || character == '\u{200b}'
}

fn spaces_trimmed(text: &str) -> &str {
    text.trim_matches(|character| space(character) && !newline(character))
}

fn lines(data: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(data).split(newline).filter(|line| !line.is_empty()).map(String::from).collect()
}

fn values<'a>(lines: &'a [String], wanted: &'a str) -> impl Iterator<Item = &'a str> {
    let mut inside = true;
    lines.iter().filter_map(move |line| {
        let line = line.trim_matches(space);
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        }
        let (key, value) = line.split_once('=')?;
        (inside && spaces_trimmed(key) == wanted).then(|| spaces_trimmed(value))
    })
}

fn unescaped(text: &str) -> String {
    let mut characters = text.chars();
    let mut out = String::with_capacity(text.len());
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        out.push(match characters.next() {
            Some('s') => ' ',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('r') => '\r',
            other => other.unwrap_or('\\'),
        });
    }
    out
}

fn contains(data: &[u8], text: &str) -> bool {
    !text.is_empty() && data.windows(text.len()).any(|window| window == text.as_bytes())
}

fn runs(lines: &[String], executable: &str) -> bool {
    let argument = argument(executable);
    let quoted = format!("\"{argument}\"");
    let commands = [
        argument.clone(),
        quoted.clone(),
        format!("env {argument}"),
        format!("env {quoted}"),
        format!("/bin/sh {quoted}"),
    ];
    values(lines, "Exec").any(|line| {
        commands.iter().any(|command| {
            line.strip_prefix(command.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    })
}

fn escaped_path(text: &str) -> Option<String> {
    let clean =
        text.starts_with('/') && !text.chars().any(|character| (character as u32) < 32 || character == '\u{7f}');
    clean.then(|| text.replace('\\', r"\\"))
}

fn argument(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => out.push_str("%%"),
            '\\' => out.push_str(r"\\\\"),
            '"' => out.push_str(r#"\\""#),
            '`' => out.push_str(r"\\`"),
            '$' => out.push_str(r"\\$"),
            '\t' => out.push_str(r"\\t"),
            _ => out.push(character),
        }
    }
    out
}

fn command(text: &str, always_quoted: bool) -> Option<(String, String)> {
    let path = escaped_path(text).filter(|_| !text.contains('='))?;
    let argument = argument(text);
    let prefix = if text.contains('%') { "env " } else { "" };
    let quoted = always_quoted || text.contains(|character| " \"'\\><~|&;$*?#()`".contains(character));
    let command = if quoted { format!("{prefix}\"{argument}\"") } else { format!("{prefix}{argument}") };
    Some((command, path))
}

fn share_command(text: &str) -> Option<(String, String)> {
    if !text.contains('=') {
        return command(text, true);
    }
    let script = argument(r#"exec "$0" "$@""#);
    escaped_path(text).map(|path| (format!("/bin/sh -c \"{script}\" \"{}\"", argument(text)), path))
}

fn handler_entry(executable: &str, title: &str, kind: &str) -> Option<Vec<u8>> {
    let (command, path) = command(executable, false)?;
    Some(format!("{ENTRY}{title}\nExec={command} %u\nTryExec={path}\nNoDisplay=true\nMimeType={kind};\n").into_bytes())
}

fn writable(path: &str) -> bool {
    rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_ok()
}

fn create_folders(folder: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

fn write_atomically(path: &Path, data: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let former = fs::metadata(path).ok().map(|metadata| metadata.permissions().mode() & 0o7777);
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let beside = folder.join(format!(".entry-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o666).open(&beside)?;
    let written = file
        .write_all(data)
        .and_then(|()| former.map_or(Ok(()), |mode| file.set_permissions(fs::Permissions::from_mode(mode))))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&beside, path));
    if written.is_err() {
        _ = fs::remove_file(&beside);
    }
    written
}

fn replace(path: &str, data: &[u8]) -> bool {
    let file = fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    file.parent().is_some_and(|folder| create_folders(folder).is_ok()) && write_atomically(&file, data).is_ok()
}

fn on_this_desktop<T>(home: char_p::Ref<'_>, run: impl FnOnce(Desktop) -> T) -> T {
    let variables = |name: &str| std::env::var(name).ok();
    run(Desktop { home: home.to_str(), variables: &variables, flatpak_info: Path::new("/.flatpak-info") })
}

#[ffi_export]
pub fn loom_desktop_register<'a>(program: &'a LoomDesktopProgram<'a>) {
    let executable = program.executable.to_str();
    on_this_desktop(program.home, |desktop| {
        desktop.register(
            executable,
            Links {
                scheme: program.scheme.to_str(),
                own: program.handler_file.to_str(),
                installed: program.installed_file.to_str(),
                title: program.handler_title.to_str(),
            },
        );
        desktop.share(
            executable,
            Share {
                file: program.share_file.to_str(),
                title: program.share_title.to_str(),
                option: program.share_option.to_str(),
                marker: program.share_marker.to_str(),
                icon: program.share_icon.map(|icon| icon.to_str()),
            },
        );
    });
}

#[ffi_export]
pub fn loom_desktop_autostart(
    executable: char_p::Ref<'_>,
    home: char_p::Ref<'_>,
    file: char_p::Ref<'_>,
    title: char_p::Ref<'_>,
    on: Option<&'_ bool>,
) -> bool {
    on_this_desktop(home, |desktop| {
        let autostart = Autostart { file: file.to_str(), title: title.to_str(), on: on.copied() };
        desktop.autostart(executable.to_str(), autostart)
    })
}

#[cfg(test)]
mod tests;
