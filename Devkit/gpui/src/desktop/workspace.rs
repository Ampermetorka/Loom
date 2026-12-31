use super::{clipboard::file_path, pasteboard::windows::file_address};
use loom_win32_shell::valid_item_path;
use safer_ffi::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};
use winsafe::{CoInitializeEx, SHELLEXECUTEINFO, ShellExecuteEx, co};

pub(super) const PATIENCE: Duration = Duration::from_secs(1);

pub(super) fn lines(paths: &str) -> Vec<String> {
    paths.split('\n').filter(|path| !path.is_empty()).map(str::to_owned).collect()
}

pub(super) fn worker(work: impl FnOnce() + Send + 'static) -> bool {
    let run = || {
        let _apartment = CoInitializeEx(co::COINIT::APARTMENTTHREADED | co::COINIT::DISABLE_OLE1DDE);
        work();
    };
    thread::Builder::new().name("loom-shell".into()).spawn(run).is_ok()
}

fn opens(open: impl FnOnce() -> bool + Send + 'static) -> bool {
    let (send, opened) = mpsc::channel();
    worker(move || _ = send.send(open())) && opened.recv_timeout(PATIENCE).unwrap_or_else(|error| error == RecvTimeoutError::Timeout)
}

pub(super) fn workspace_path(address: &str) -> Option<String> {
    if let Some(rest) = address.get(5..).and_then(|rest| rest.strip_prefix("//")) {
        let host = rest.split('/').next()?.to_ascii_lowercase();
        if host.contains(['@', ':']) || host.contains("%40") || host.contains("%3a") {
            return None;
        }
    }
    let mut path = file_path(address.as_bytes())?;
    while path.len() > 3 && path.ends_with('\\') {
        path.pop();
    }
    Some(path)
}

fn local_path(item: &str, address: bool) -> Option<String> {
    let path = if address { workspace_path(item)? } else { workspace_path(&file_address(item)?)? };
    (!path.starts_with(r"\\") && valid_item_path(&path)).then_some(path)
}

fn parent(path: &str) -> &str {
    let (folder, _) = path.rsplit_once('\\').unwrap_or_default();
    if let Some(server) = folder.strip_prefix(r"\\") {
        if !server.contains('\\') {
            return path;
        }
    } else if folder.len() == 2 {
        return &path[..3];
    }
    folder
}

fn folders(addresses: &str) -> Vec<(String, Vec<String>)> {
    let mut groups = Vec::<(String, Vec<String>)>::new();
    let mut places = HashMap::new();
    let mut seen = HashSet::new();
    for path in addresses.split('\n').filter_map(workspace_path) {
        if seen.insert(path.to_lowercase()) {
            let folder = parent(&path);
            let index = places.entry(folder.to_lowercase()).or_insert_with(|| {
                groups.push((folder.to_owned(), Vec::new()));
                groups.len() - 1
            });
            groups[*index].1.push(path);
        }
    }
    groups
}

fn reveal(folder: &str, files: &[String], select: impl FnOnce(&str, &[String]) -> bool, open: impl FnOnce(&str)) {
    if !select(folder, files) {
        open(folder);
    }
}

fn open_folder(folder: &str) -> bool {
    Path::new(folder).is_dir() && loom_win32_shell::open(folder).is_ok()
}

fn open_file(item: &str, address: bool) -> bool {
    let Some(path) = local_path(item, address) else { return false };
    opens(move || loom_win32_shell::open(&path).is_ok())
}

fn recycle(paths: &[String]) -> (Vec<String>, bool) {
    let mut seen = HashMap::new();
    let moved: Vec<_> = paths.iter().filter_map(|path| seen.entry(path).or_insert_with(|| loom_win32_shell::recycle(path).ok()).clone()).collect();
    let all = moved.len() == paths.len();
    (moved, all)
}

#[ffi_export]
pub fn loom_workspace_reveal(addresses: char_p::Ref<'_>) -> bool {
    folders(addresses.to_str()).into_iter().fold(true, |started, (folder, files)| {
        worker(move || reveal(&folder, &files, loom_win32_shell::reveal, |folder| { open_folder(folder); })) && started
    })
}

#[ffi_export]
pub fn loom_workspace_open(item: char_p::Ref<'_>, address: bool) -> bool {
    open_file(item.to_str(), address)
}

#[ffi_export]
pub fn loom_workspace_visit(link: char_p::Ref<'_>, program: char_p::Ref<'_>) -> bool {
    let (link, program) = (link.to_str().to_owned(), program.to_str().to_owned());
    let waits = program.is_empty();
    let open = move || {
        let mask = co::SEE_MASK::FLAG_NO_UI | co::SEE_MASK::NOASYNC;
        let class = Some(program.as_str()).filter(|program| !program.is_empty());
        ShellExecuteEx(&SHELLEXECUTEINFO { mask, file: &link, class, show: co::SW::SHOWNORMAL, ..Default::default() }).is_ok()
    };
    if waits { opens(open) } else { worker(move || _ = open()) }
}

#[ffi_export]
pub fn loom_workspace_program(scheme: char_p::Ref<'_>, found: extern "C" fn(char_p::Raw)) {
    if let Some(program) = loom_win32_shell::program(scheme.to_str()).and_then(|program| char_p::Box::try_from(program).ok()) {
        found(program.as_ref().into());
    }
}

fn recycle_paths(addresses: &str) -> Option<Vec<String>> {
    addresses.split('\n').map(|address| {
        let path = workspace_path(address)?;
        (parent(&path) != path && valid_item_path(&path)).then_some(path)
    }).collect()
}

const EMPTY: &std::ffi::CStr = c"";

fn recycled(reply: impl FnOnce(u32, char_p::Ref<'_>), (moved, all): (Vec<String>, bool)) {
    let addresses: Option<Vec<_>> = moved.iter().map(|path| file_address(path)).collect();
    if let Some(text) = addresses.filter(|_| all).and_then(|list| char_p::Box::try_from(list.join("\n")).ok()) {
        reply(1, text.as_ref());
    } else {
        reply(2, char_p::Ref::from(EMPTY));
    }
}

#[ffi_export]
pub fn loom_workspace_recycle(id: u32, addresses: char_p::Ref<'_>, event: extern "C" fn(u32, u32, char_p::Raw)) {
    let reply = move |kind, text: char_p::Ref<'_>| event(id, kind, text.into());
    let Some(paths) = recycle_paths(addresses.to_str()) else { return reply(3, char_p::Ref::from(EMPTY)) };
    if !worker(move || recycled(reply, recycle(&paths))) {
        reply(2, char_p::Ref::from(EMPTY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, os::windows::fs::OpenOptionsExt, process, sync::Mutex};

    fn file(name: &str) -> String {
        let path = env::temp_dir().join(format!("loom-{}-{name}", process::id()));
        fs::write(&path, name).unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn moved(files: Vec<String>) -> (Vec<String>, bool) {
        let (send, moved) = mpsc::channel();
        assert!(worker(move || send.send(recycle(&files)).unwrap()));
        moved.recv().unwrap()
    }

    fn purge(path: &str) {
        fs::remove_file(path).unwrap();
        let (folder, name) = path.rsplit_once('\\').unwrap();
        fs::remove_file(format!(r"{folder}\{}", name.replacen("$R", "$I", 1))).unwrap();
    }

    #[test]
    fn only_local_paths_reach_the_file_opener() {
        assert_eq!(local_path(r"C:\two words", false).as_deref(), Some(r"C:\two words"));
        assert_eq!(local_path(r"\\?\C:\file", false).as_deref(), Some(r"C:\file"));
        assert_eq!(local_path(r"\\?\C:\", false).as_deref(), Some(r"C:\"));
        assert_eq!(local_path("file://localhost/C:/two%20words/", true).as_deref(), Some(r"C:\two words"));
        for bad in [
            r"\\server\share\file", r"\\.\pipe\name", r"\\?\UNC\server\share\item", r"C:\bad.\item", r"C:\bad ", "relative",
            "file:///C:/Windows/win.ini",
        ] {
            assert_eq!(local_path(bad, false), None, "{bad}");
        }
        for bad in ["file://server/share/file", "file:////./pipe/file", "file:///C:/bad.", "file:///C:/bad%20/", r"C:\file"] {
            assert_eq!(local_path(bad, true), None, "{bad}");
        }
    }

    #[test]
    fn files_are_shown_together_by_folder_and_a_folder_opens_when_they_cannot() {
        let groups = folders(&[
            "file:///C:/Docs/a", "file:///D:/top", "file:///c:/docs/b", "file:///C:/DOCS/A",
            "https://example.org", "file://server/share/dir/", "file://server/share/", "file:///E:/",
        ].join("\n"));
        assert_eq!(groups, [
            (r"C:\Docs".into(), vec![r"C:\Docs\a".into(), r"c:\docs\b".into()]),
            (r"D:\".into(), vec![r"D:\top".into()]),
            (r"\\server\share".into(), vec![r"\\server\share\dir".into(), r"\\server\share".into()]),
            (r"E:\".into(), vec![r"E:\".into()]),
        ]);
        let mut opened = Vec::new();
        for (folder, files) in &groups {
            reveal(folder, files, |shown, selected| {
                assert_eq!((shown, selected), (folder.as_str(), files.as_slice()));
                folder == r"D:\"
            }, |folder| opened.push(folder.to_owned()));
        }
        assert_eq!(opened, [r"C:\Docs", r"\\server\share", r"E:\"]);
    }

    #[test]
    fn folders_keep_distinct_unicode_spellings() {
        assert_eq!(folders("file:///C:/é/a\nfile:///C:/e%CC%81/a\nfile:///C:/é/%CC%81a"), [
            ("C:\\é".into(), vec!["C:\\é\\a".into(), "C:\\é\\\u{301}a".into()]),
            ("C:\\e\u{301}".into(), vec!["C:\\e\u{301}\\a".into()]),
        ]);
    }

    #[test]
    fn recycle_validates_every_address_and_distinguishes_combining_marks_from_roots() {
        for invalid in [
            "", "file:///C:/", "file:///D:////", "file://server/share", "file://server/%CC%81share/",
            "https://example.org", "file://user@localhost/C:/x", "file://server:8080/share/x",
            "file://a%40server/share/x", "file://server%3A80/share/x", "file:///C:/bad.", "file:///C:/bad%20",
        ] {
            assert_eq!(recycle_paths(invalid), None, "{invalid}");
            assert_eq!(recycle_paths(&format!("file:///C:/first\n{invalid}")), None, "{invalid}");
        }
        assert_eq!(recycle_paths("file:///C:/%CC%81\nfile://server/%CC%81share/%CC%81file/").unwrap(),
            ["C:\\\u{301}", "\\\\server\\\u{301}share\\\u{301}file"]);
    }

    #[test]
    fn invalid_recycle_batch_answers_before_starting_a_worker() {
        static ANSWERS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
        extern "C" fn record(id: u32, kind: u32, _: char_p::Raw) {
            ANSWERS.lock().unwrap().push((id, kind));
        }
        let first = file("first.txt");
        let batch = format!("{}\nhttps://example.org", file_address(&first).unwrap());
        let batch = char_p::Box::try_from(batch).unwrap();
        loom_workspace_recycle(42, batch.as_ref(), record);
        fs::remove_file(first).unwrap();
        assert_eq!(*ANSWERS.lock().unwrap(), [(42, 3)]);
    }

    #[test]
    fn recycling_answers_once_and_never_sends_a_partial_move() {
        let mut answers = Vec::new();
        let mut record = |kind, text: char_p::Ref<'_>| answers.push((kind, text.to_string()));
        recycled(&mut record, (vec![r"C:\bin\two words".into(), "\\\\server\\\u{301}share\\a#".into()], true));
        recycled(&mut record, (vec![r"C:\bin\one".into()], false));
        recycled(&mut record, (vec!["bad\0path".into()], true));
        recycled(&mut record, (Vec::new(), false));
        assert_eq!(answers, [
            (1, "file:///C:/bin/two%20words\nfile:////server/%CC%81share/a%23".into()),
            (2, "".into()), (2, "".into()), (2, "".into()),
        ]);
    }

    #[test]
    fn recycled_files_leave_their_folder_and_keep_their_contents() {
        let files = [file("one #1.txt"), file("два.txt")];
        let (moved, all) = moved([files.clone(), files.clone()].concat());
        assert!(all);
        assert_eq!(moved[..2], moved[2..]);
        for (from, to) in files.iter().zip(&moved) {
            assert!(!Path::new(from).exists());
            assert!(to.to_uppercase().contains(r"\$RECYCLE.BIN\") && from.ends_with(&fs::read_to_string(to).unwrap()));
            purge(to);
        }
    }

    #[test]
    fn a_file_that_cannot_move_is_reported_and_the_others_still_move() {
        let (busy, free) = (file("busy.txt"), file("free.txt"));
        let open = fs::OpenOptions::new().read(true).share_mode(0).open(&busy).unwrap();
        let (moved, all) = moved(vec![format!("{busy}.missing"), busy.clone(), free.clone()]);
        drop(open);
        assert!(!all);
        assert_eq!(moved.len(), 1);
        assert!(Path::new(&busy).exists() && !Path::new(&free).exists());
        fs::remove_file(busy).unwrap();
        purge(&moved[0]);
    }

    #[test]
    fn a_name_with_a_trailing_dot_does_not_recycle_its_neighbour() {
        let plain = file("dotted");
        let dotted = format!("{plain}.");
        fs::write(format!(r"\\?\{dotted}"), "dot").unwrap();
        assert_eq!(moved(vec![dotted.clone()]), (vec![], false));
        assert!(Path::new(&plain).exists());
        fs::remove_file(format!(r"\\?\{dotted}")).unwrap();
        fs::remove_file(plain).unwrap();
    }

    #[test]
    fn a_file_on_a_network_share_stays() {
        let local = file("shared.txt");
        let shared = format!(r"\\localhost\{}", local.replacen(':', "$", 1));
        if Path::new(&shared).exists() {
            assert_eq!(moved(vec![shared]), (vec![], false));
        }
        fs::remove_file(local).unwrap();
    }

    #[test]
    fn a_file_is_not_opened_as_a_folder() {
        let plain = file("plain.txt");
        let (send, shown) = mpsc::channel();
        let folder = plain.clone();
        assert!(worker(move || send.send(open_folder(&folder)).unwrap()));
        assert!(!shown.recv().unwrap());
        fs::remove_file(plain).unwrap();
    }

    #[test]
    fn missing_files_do_not_open() {
        assert!(!open_file(r"C:\loom-missing\file.txt", false));
    }

    #[test]
    fn web_links_have_a_program_and_unknown_schemes_have_none() {
        assert!(loom_win32_shell::program("https").is_some_and(|program| !program.is_empty() && program != "https"));
        assert_eq!(loom_win32_shell::program("loom-unknown"), None);
    }

    #[test]
    fn both_spellings_of_a_file_are_shown_in_its_exact_folder() {
        let addresses = ["file:///C:/docs/%C3%A9.txt", "file:///C:/docs/e%CC%81.txt", "file:///C:/%CC%81a.txt", "file://server/%CC%81share/%EF%B8%8Fc.txt"];
        assert_eq!(folders(&addresses.join("\n")), [
            (r"C:\docs".into(), vec!["C:\\docs\\\u{e9}.txt".into(), "C:\\docs\\e\u{301}.txt".into()]),
            (r"C:\".into(), vec!["C:\\\u{301}a.txt".into()]),
            ("\\\\server\\\u{301}share".into(), vec!["\\\\server\\\u{301}share\\\u{fe0f}c.txt".into()]),
        ]);
    }

    #[test]
    fn a_file_on_a_share_is_shown_but_not_opened() {
        for address in ["file://localhost/share/folder/file.txt", "file:////localhost/share/folder/file.txt"] {
            assert_eq!(local_path(address, true), None, "{address}");
            assert_eq!(folders(address), [(r"\\localhost\share\folder".into(), vec![r"\\localhost\share\folder\file.txt".into()])]);
        }
        for path in [r"\\?\UNC\fileserver\share\doc.pdf", r"\\?\uNc\server\share\"] {
            assert_eq!(local_path(path, false), None, "{path}");
        }
    }

    #[test]
    fn a_refused_address_is_neither_opened_nor_shown() {
        for address in [
            "relative", "https:/missing", "file:///etc/passwd", "file:///C:/a%2fb.txt", "file:///C:/a%5cb.txt", "file:///C:/a.txt?x=1", "file:///C:/a.txt#frag",
            "file://user@localhost/C:/test.txt", "file://server:8080/share/doc.txt",
        ] {
            assert_eq!(local_path(address, true), None, "{address}");
            assert!(folders(address).is_empty(), "{address}");
        }
        for path in ["", r"relative\a.txt", "C:rel.txt", "C:/slash.txt", r"\\.\PhysicalDrive0", r"\\?\Volume{123}\a", "C:\\a\0b.txt"] {
            assert_eq!(local_path(path, false), None, "{path:?}");
        }
    }

    #[test]
    fn the_address_of_a_recycled_file_keeps_its_spelling() {
        let mut answers = Vec::new();
        let moved = vec![r"C:\$Recycle.Bin\S-1\$R123.txt".into(), "C:\\bin\\\u{301}a.txt".into()];
        recycled(|kind, text| answers.push((kind, text.to_string())), (moved, true));
        assert_eq!(answers, [(1, "file:///C:/$Recycle.Bin/S-1/$R123.txt\nfile:///C:/bin/%CC%81a.txt".into())]);
    }
}
